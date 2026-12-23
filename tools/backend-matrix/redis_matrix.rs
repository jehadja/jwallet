//! Owned Redis integration controls; custom harness keeps worker roles out of test counts.
use jwallet::{
    config::{WalletLockConfig, WalletStorageConfig},
    lock::LockService,
    storage::StorageService,
};
use laravel::{
    config::{cache::RedisStore, redis::ConnectionConfig},
    time::ToSpan,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
fn redis_binary() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("JWALLET_REDIS_SERVER") {
        return Ok(PathBuf::from(path).canonicalize()?);
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for directory in std::env::split_paths(&path).filter(|dir| dir.is_absolute()) {
        let candidate = directory.join("redis-server");
        if candidate.is_file() {
            return Ok(candidate.canonicalize()?);
        }
    }
    Err(fail(
        "Install redis-server or set JWALLET_REDIS_SERVER to its executable path",
    ))
}
const STORE: &str = "wallet_matrix_redis";
static NEXT: AtomicU64 = AtomicU64::new(0);

fn fail(message: impl Into<String>) -> Box<dyn Error + Send + Sync> {
    io::Error::other(message.into()).into()
}
fn exclusive_directory() -> Result<PathBuf> {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/backend-matrix/evidence");
    fs::create_dir_all(&parent)?;
    for _ in 0..128 {
        let name = format!(
            "redis-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = parent.join(name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(fail("no exclusive owned Redis output namespace"))
}
fn json_file(path: &Path, value: &Value) -> Result<()> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    serde_json::to_writer_pretty(file, value)?;
    Ok(())
}
fn digest_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
fn runtime_identity() -> Result<Value> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/backend-matrix/redis_matrix.rs");
    let compiled = Sha256::digest(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tools/backend-matrix/redis_matrix.rs"
    )));
    let compiled: String = compiled.iter().map(|byte| format!("{byte:02x}")).collect();
    let current = digest_file(&source)?;
    if current != compiled {
        return Err(fail("Redis test source changed since compilation"));
    }
    let binary = std::env::current_exe()?;
    let redis = redis_binary()?;
    Ok(
        json!({"source":source,"source_sha256":current,"compiled_source_sha256":compiled,
              "binary":binary,"binary_sha256":digest_file(&binary)?,
              "redis_binary":redis,"redis_binary_sha256":digest_file(&redis)?}),
    )
}
fn terminate(child: &mut Child) {
    if child.try_wait().ok().flatten().is_none() {
        let _ = Command::new("/bin/kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            if child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
    }
    let _ = child.wait();
}
/// std::Child does not terminate its process on drop. Install ownership at
/// spawn, before pipe extraction or thread creation can fail or unwind.
struct OwnedChild(Child);
impl std::ops::Deref for OwnedChild {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}
impl std::ops::DerefMut for OwnedChild {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        terminate(&mut self.0);
    }
}
fn read_exact_before(
    stream: &mut TcpStream,
    mut output: &mut [u8],
    deadline: Instant,
) -> Result<()> {
    while !output.is_empty() {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| fail("Redis INFO response deadline"))?;
        stream.set_read_timeout(Some(remaining.min(Duration::from_millis(100))))?;
        match stream.read(output) {
            Ok(0) => return Err(fail("Redis INFO ended before complete bulk response")),
            Ok(count) => output = &mut output[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
fn read_info_bulk(stream: &mut TcpStream, deadline: Instant) -> Result<String> {
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n") {
        if header.len() >= 64 {
            return Err(fail("Redis INFO bulk header too long"));
        }
        let mut byte = [0];
        read_exact_before(stream, &mut byte, deadline)?;
        header.push(byte[0]);
    }
    let header = std::str::from_utf8(&header)?;
    let length = header
        .strip_prefix('$')
        .and_then(|s| s.strip_suffix("\r\n"))
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| fail("Redis INFO is not a positive bulk response"))?
        .parse::<usize>()?;
    if length == 0 || length > 8192 {
        return Err(fail("Redis INFO bulk length outside setup bound"));
    }
    let mut payload = vec![0; length + 2];
    read_exact_before(stream, &mut payload, deadline)?;
    if &payload[length..] != b"\r\n" {
        return Err(fail("Redis INFO bulk terminator differs"));
    }
    payload.truncate(length);
    Ok(String::from_utf8(payload)?)
}
struct Server {
    child: OwnedChild,
    url: String,
    directory: PathBuf,
    port: u16,
}
impl Server {
    fn start() -> Result<Self> {
        let executable = redis_binary()?;
        let directory = exclusive_directory()?;
        let reservation = TcpListener::bind(("127.0.0.1", 0))?;
        let port = reservation.local_addr()?.port();
        let stdout = File::create(directory.join("redis.stdout.log"))?;
        let stderr = File::create(directory.join("redis.stderr.log"))?;
        drop(reservation);
        let child = OwnedChild(
            Command::new(&executable)
                .args([
                    "--bind",
                    "127.0.0.1",
                    "--port",
                    &port.to_string(),
                    "--protected-mode",
                    "yes",
                    "--daemonize",
                    "no",
                    "--save",
                    "",
                    "--appendonly",
                    "no",
                    "--dir",
                ])
                .arg(&directory)
                .stdout(stdout)
                .stderr(stderr)
                .spawn()?,
        );
        let mut server = Self {
            child,
            url: format!("redis://127.0.0.1:{port}"),
            directory,
            port,
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        let actual_info = loop {
            if let Some(status) = server.child.try_wait()? {
                return Err(fail(format!("owned Redis startup failed: {status}")));
            }
            if let Ok(mut stream) = TcpStream::connect_timeout(
                &format!("127.0.0.1:{port}").parse()?,
                Duration::from_millis(100),
            ) {
                stream.set_read_timeout(Some(Duration::from_millis(100)))?;
                stream.set_write_timeout(Some(Duration::from_millis(100)))?;
                stream.write_all(b"*2\r\n$4\r\nINFO\r\n$6\r\nserver\r\n")?;
                if let Ok(info) = read_info_bulk(&mut stream, deadline)
                    && info
                        .lines()
                        .any(|line| line == format!("process_id:{}", server.child.id()))
                {
                    break info;
                }
            }
            if Instant::now() >= deadline {
                return Err(fail("owned Redis PID readiness deadline"));
            }
            thread::sleep(Duration::from_millis(10));
        };
        json_file(
            &server.directory.join("readiness.json"),
            &json!({"actual_info_server":actual_info,"owned_pid":server.child.id()}),
        )?;
        json_file(
            &server.directory.join("server.json"),
            &json!({"pid":server.child.id(),"url":server.url,
            "executable":executable,"persistence":false,"owned":true}),
        )?;
        println!(
            "{}",
            json!({"phase":"owned-server-ready","output":server.directory,"pid":server.child.id()})
        );
        Ok(server)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        terminate(&mut self.child);
        let _ = json_file(
            &self.directory.join("cleanup.json"),
            &json!({
                "owned_server_reaped":self.child.try_wait().ok().flatten().is_some(),
                "only_owned_direct_child_signalled":true
            }),
        );
    }
}
fn record_control(directory: &Path, control: &str) -> Result<()> {
    json_file(
        &directory.join(format!("control-{control}.json")),
        &json!({"control":control,"passed":true}),
    )
}

fn application(
    url: &str,
    prefix: &str,
    value_ttl: Duration,
    lock_ttl: Duration,
) -> laravel::Application {
    let (url, prefix) = (url.to_owned(), prefix.to_owned());
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION".to_owned(), "sqlite".to_owned()),
            ("DATABASE_URL".to_owned(), "sqlite::memory:".to_owned()),
        ])
        .with_config(move |configuration, _| {
            configuration.redis.add_connection(
                "wallet_matrix_values",
                ConnectionConfig::new(&url).database(0),
            );
            configuration.redis.add_connection(
                "wallet_matrix_locks",
                ConnectionConfig::new(&url).database(1),
            );
            configuration.cache.prefix = prefix;
            configuration.cache.add_store(
                STORE,
                RedisStore::new()
                    .connection("wallet_matrix_values")
                    .lock_connection("wallet_matrix_locks"),
            );
            configuration.set(WalletStorageConfig {
                store: STORE.into(),
                ttl: Some(value_ttl),
            });
            configuration.set(WalletLockConfig {
                store: STORE.into(),
                ttl: lock_ttl,
            });
        })
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
        })
        .create()
}
fn frame(role: &str, phase: &str, value: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &json!({"role":role,"phase":phase,"value":value}))?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}
fn instruction(expected: &str) -> Result<()> {
    // A timed-out reader is detached only until this explicit worker process
    // exits nonzero; it never owns subprocesses or a passing parent control.
    let (send, received) = mpsc::sync_channel(1);
    let reader = thread::Builder::new()
        .name("redis-worker-instruction".into())
        .spawn(move || {
            let result = (|| -> Result<String> {
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                Ok(line)
            })();
            let _ = send.send(result);
        })?;
    let line = received.recv_timeout(Duration::from_secs(2))??;
    reader
        .join()
        .map_err(|_| fail("worker instruction reader panicked"))?;
    let value: Value = serde_json::from_str(&line)?;
    if value != json!({"command":expected}) {
        return Err(fail("foreign worker instruction"));
    }
    Ok(())
}

struct Worker {
    child: OwnedChild,
    input: ChildStdin,
    frames: Receiver<Result<Value>>,
    reader: Option<thread::JoinHandle<()>>,
    role: String,
    stderr: PathBuf,
    stdout: PathBuf,
    protocol: std::sync::Mutex<Vec<Value>>,
}
impl Worker {
    fn start(server: &Server, role: &str, prefix: &str) -> Result<Self> {
        let stdout_path = server.directory.join(format!("{role}.stdout.log"));
        let stdout = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stdout_path)?;
        let stderr_path = server.directory.join(format!("{role}.stderr.log"));
        let stderr = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stderr_path)?;
        let mut child = OwnedChild(
            Command::new(std::env::current_exe()?)
                .args(["--worker", role, "--url", &server.url, "--prefix", prefix])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(stderr)
                .spawn()?,
        );
        let input = child
            .stdin
            .take()
            .ok_or_else(|| fail("missing child input"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| fail("missing child output"))?;
        let (send, frames) = mpsc::channel();
        let reader = thread::Builder::new()
            .name(format!("redis-{}-stdout", role))
            .spawn(move || {
                let mut reader = BufReader::new(output);
                let mut raw = stdout;
                loop {
                    let mut line = Vec::new();
                    match reader.read_until(b'\n', &mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            let parsed = (|| -> Result<Value> {
                                raw.write_all(&line)?;
                                raw.flush()?;
                                Ok(serde_json::from_slice(&line)?)
                            })();
                            let failed = parsed.is_err();
                            if send.send(parsed).is_err() || failed {
                                break;
                            }
                        }
                        Err(error) => {
                            let _ = send.send(Err(error.into()));
                            break;
                        }
                    }
                }
            })?;
        Ok(Self {
            child,
            input,
            frames,
            reader: Some(reader),
            role: role.to_owned(),
            stderr: stderr_path,
            stdout: stdout_path,
            protocol: std::sync::Mutex::new(Vec::new()),
        })
    }
    async fn receive(&self, phase: &str) -> Result<Value> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let value = loop {
            match self.frames.try_recv() {
                Ok(frame) => break frame?,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(fail("worker stream ended before its required frame"));
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if Instant::now() >= deadline {
                        return Err(fail("worker frame deadline"));
                    }
                    laravel::task::sleep(10.milliseconds()).await;
                }
            }
        };
        let fields = value
            .as_object()
            .ok_or_else(|| fail("worker frame is not an object"))?;
        if fields.len() != 3
            || value["role"] != self.role
            || value["phase"] != phase
            || !fields.contains_key("value")
        {
            return Err(fail(format!("foreign worker role/phase: {value}")));
        }
        self.protocol
            .lock()
            .expect("worker protocol mutex")
            .push(json!({"direction":"worker-to-parent","frame":value}));
        Ok(value["value"].clone())
    }
    fn send(&mut self, command: &str) -> Result<()> {
        serde_json::to_writer(&mut self.input, &json!({"command":command}))?;
        writeln!(self.input)?;
        self.input.flush()?;
        self.protocol
            .lock()
            .expect("worker protocol mutex")
            .push(json!({"direction":"parent-to-worker","command":command}));
        Ok(())
    }
    async fn finish(&mut self) -> Result<()> {
        assert_eq!(self.receive("done").await?, json!(true));
        let deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                if !status.success() {
                    return Err(fail(format!("worker {} failed: {status}", self.role)));
                }
                break status;
            }
            if Instant::now() >= deadline {
                return Err(fail("worker exit deadline"));
            }
            laravel::task::sleep(10.milliseconds()).await;
        };
        if let Some(reader) = self.reader.take() {
            reader.join().map_err(|_| fail("worker reader panic"))?;
        }
        if !fs::read(&self.stderr)?.is_empty() {
            return Err(fail("unexpected worker stderr"));
        }
        if self.frames.try_recv().is_ok() {
            return Err(fail("extra worker frame"));
        }
        json_file(
            &self.stderr.with_extension("receipt.json"),
            &json!({"role":self.role,"pid":self.child.id(),
            "exit_code":status.code(),"direct_child_reaped":true,"stdout":self.stdout,"stderr":self.stderr,
            "stdout_sha256":digest_file(&self.stdout)?,"stderr_sha256":digest_file(&self.stderr)?,
            "protocol":*self.protocol.lock().expect("worker protocol mutex")}),
        )?;
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        terminate(&mut self.child);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

async fn worker(role: &str, url: &str, prefix: &str) -> Result<()> {
    if !url.starts_with("redis://127.0.0.1:") {
        return Err(fail("worker requires owned loopback endpoint"));
    }
    let app = application(
        url,
        prefix,
        Duration::from_secs(30),
        Duration::from_secs(10),
    );
    app.boot().await?;
    app.scope(async || -> Result<()> {
        let storage: Arc<StorageService> = laravel::resolve::<StorageService>().await?.into();
        let locks: Arc<LockService> = laravel::resolve::<LockService>().await?.into();
        let cache = laravel::cache::store(STORE)?;
        match role {
            "storage" => {
                assert_eq!(storage.get("preseed").await?, "42");
                storage
                    .multi_sync(vec![
                        ("child-a".into(), 7.into()),
                        ("child-b".into(), "9.6".into()),
                    ])
                    .await?;
                frame(
                    role,
                    "observed",
                    json!({"preseed":"42","written":["7","10"]}),
                )?;
            }
            "contender" => {
                frame(role, "ready", json!(true))?;
                instruction("probe")?;
                let probe = cache.lock("wallet_lock::cross-process", Duration::from_secs(10));
                assert!(!probe.acquire().await?);
                frame(role, "held-probe", json!(false))?;
                instruction("attempt")?;
                frame(role, "attempting", json!(true))?;
                let mut calls = 0;
                locks
                    .block("cross-process", async || {
                        calls += 1;
                        frame(role, "entered", json!(true)).unwrap();
                        Ok(())
                    })
                    .await?;
                assert_eq!(calls, 1);
                frame(role, "calls", json!(calls))?;
            }
            "successor" => {
                frame(role, "ready", json!(true))?;
                instruction("acquire")?;
                let successor = cache.lock("wallet_lock::expiry-owner", Duration::from_secs(10));
                let deadline = Instant::now() + Duration::from_secs(2);
                while !successor.acquire().await? {
                    if Instant::now() >= deadline {
                        return Err(fail("expired lease remained held"));
                    }
                    laravel::task::sleep(10.milliseconds()).await;
                }
                frame(role, "acquired", json!(successor.owner()))?;
                instruction("release")?;
                assert!(successor.release().await?);
            }
            "cancel-contender" => {
                let mut calls = 0;
                locks
                    .block("cancelled", async || {
                        calls += 1;
                        Ok(())
                    })
                    .await?;
                assert_eq!(calls, 1);
                frame(role, "acquired", json!(true))?;
            }
            _ => return Err(fail("unknown worker role")),
        }
        frame(role, "done", json!(true))?;
        Ok(())
    })
    .await
}

async fn parent() -> Result<()> {
    let identity = runtime_identity()?;
    let mut server = Server::start()?;
    json_file(&server.directory.join("identity.json"), &identity)?;
    let prefix = format!("jwallet_redis_{}_", server.child.id());
    let app = application(
        &server.url,
        &prefix,
        Duration::from_secs(30),
        Duration::from_secs(10),
    );
    app.boot().await?;
    let mut completed = Vec::new();
    app.scope(async || -> Result<()> {
        let storage: Arc<StorageService> = laravel::resolve::<StorageService>().await?.into();
        let locks: Arc<LockService> = laravel::resolve::<LockService>().await?.into();
        let cache = laravel::cache::store(STORE)?;
        cache
            .put("wallet_sg::preseed", "41.6", Duration::from_secs(30))
            .await?;
        let mut child = Worker::start(&server, "storage", &prefix)?;
        assert_eq!(
            child.receive("observed").await?,
            json!({"preseed":"42","written":["7","10"]})
        );
        child.finish().await?;
        assert_eq!(
            storage
                .multi_get(&["child-a".into(), "child-b".into()])
                .await?,
            vec![
                ("child-a".into(), "7".into()),
                ("child-b".into(), "10".into())
            ]
        );
        assert!(
            laravel::cache::store("memory")?
                .get::<String>("wallet_sg::child-a")
                .await?
                .is_none()
        );
        record_control(&server.directory, "cross-process-storage")?;
        completed.push("cross-process-storage");

        let mut child = Worker::start(&server, "contender", &prefix)?;
        assert_eq!(child.receive("ready").await?, json!(true));
        locks
            .block("cross-process", async || {
                child.send("probe").unwrap();
                assert_eq!(child.receive("held-probe").await.unwrap(), json!(false));
                child.send("attempt").unwrap();
                assert_eq!(child.receive("attempting").await.unwrap(), json!(true));
                assert!(
                    matches!(
                        child.frames.recv_timeout(Duration::from_millis(100)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ),
                    "independent child entered while parent held backend lease"
                );
                Ok(())
            })
            .await?;
        assert_eq!(child.receive("entered").await?, json!(true));
        assert_eq!(child.receive("calls").await?, json!(1));
        child.finish().await?;
        record_control(&server.directory, "cross-process-lock-exclusion")?;
        completed.push("cross-process-lock-exclusion");

        let mut transaction = laravel::db::begin().await?;
        transaction
            .scope(async |_| {
                locks
                    .block("owner", async || Ok(()))
                    .await
                    .map_err(jwallet::Error::into_framework)
            })
            .await?;
        transaction.commit().await?;
        let wrong = cache.lock("wallet_lock::owner", Duration::from_secs(10));
        assert!(!wrong.release().await?);
        assert!(wrong.is_locked().await?);
        let foreign = locks.clone();
        laravel::task::spawn(async move { foreign.releases(&["owner"]).await }).await??;
        assert!(wrong.is_locked().await?);
        locks.releases(&["owner"]).await?;
        assert!(wrong.acquire().await?);
        assert!(wrong.release().await?);
        let marker = jwallet::Error::runtime("Redis callback marker");
        let actual = locks
            .block("callback-error", async || Err::<(), _>(marker.clone()))
            .await
            .unwrap_err();
        assert!(actual.same_instance(&marker));
        assert!(
            !cache
                .lock("wallet_lock::callback-error", Duration::from_secs(10))
                .is_locked()
                .await?
        );
        record_control(&server.directory, "owner-checked-release")?;
        completed.push("owner-checked-release");

        let entered = Arc::new(tokio::sync::Notify::new());
        let cancellation_started=Instant::now();
        let task = {
            let (locks, entered) = (locks.clone(), entered.clone());
            laravel::task::spawn(async move {
                locks
                    .block("cancelled", async || {
                        entered.notify_one();
                        std::future::pending::<()>().await;
                        Ok(())
                    })
                    .await
            })
        };
        if laravel::task::timeout(1.seconds(),entered.notified()).await.is_err(){
            task.abort();let _=laravel::task::timeout(1.seconds(),task).await;
            return Err(fail("cancellation callback entry deadline"));
        }
        assert!(
            cache
                .lock("wallet_lock::cancelled", Duration::from_secs(10))
                .is_locked()
                .await?
        );
        task.abort();
        let joined=laravel::task::timeout(1.seconds(),task).await.map_err(|_|fail("cancelled task join deadline"))?;
        assert!(joined.unwrap_err().is_cancelled());
        let mut child = Worker::start(&server, "cancel-contender", &prefix)?;
        assert_eq!(child.receive("acquired").await?, json!(true));
        child.finish().await?;
        assert!(cancellation_started.elapsed()<Duration::from_secs(4),"reacquisition must precede original10s lease expiry, including entry/abort/join");
        json_file(&server.directory.join("cancellation-budget.json"),&json!({"whole_elapsed_millis":cancellation_started.elapsed().as_millis(),"maximum_millis":4000,"original_ttl_millis":10000}))?;
        record_control(&server.directory, "cancelled-callback-release")?;
        completed.push("cancelled-callback-release");
        Ok(())
    })
    .await?;

    let short = application(
        &server.url,
        &prefix,
        Duration::from_millis(500),
        Duration::from_millis(500),
    );
    short.boot().await?;
    short
        .scope(async || -> Result<()> {
            let storage: Arc<StorageService> = laravel::resolve::<StorageService>().await?.into();
            let locks: Arc<LockService> = laravel::resolve::<LockService>().await?.into();
            let cache = laravel::cache::store(STORE)?;
            storage.sync("expires", 11).await?;
            assert_eq!(storage.get("expires").await?, "11");
            let deadline = Instant::now() + Duration::from_secs(2);
            while cache.get::<String>("wallet_sg::expires").await?.is_some() {
                if Instant::now() >= deadline {
                    return Err(fail("configured value TTL did not expire"));
                }
                laravel::task::sleep(10.milliseconds()).await;
            }
            let mut child = Worker::start(&server, "successor", &prefix)?;
            assert_eq!(child.receive("ready").await?, json!(true));
            locks
                .block("expiry-owner", async || {
                    assert!(
                        cache
                            .lock("wallet_lock::expiry-owner", Duration::from_secs(10))
                            .is_locked()
                            .await
                            .map_err(jwallet::Error::from_framework_transport)?
                    );
                    child.send("acquire").unwrap();
                    let token = child.receive("acquired").await.unwrap();
                    assert!(token.is_string());
                    Ok(())
                })
                .await?;
            let probe = cache.lock("wallet_lock::expiry-owner", Duration::from_secs(10));
            assert!(probe.is_locked().await?);
            assert!(!probe.acquire().await?);
            child.send("release")?;
            child.finish().await?;
            assert!(probe.acquire().await?);
            assert!(probe.release().await?);
            record_control(&server.directory, "expiry-and-stale-owner-release")?;
            completed.push("expiry-and-stale-owner-release");
            Ok(())
        })
        .await?;
    assert_eq!(
        completed,
        vec![
            "cross-process-storage",
            "cross-process-lock-exclusion",
            "owner-checked-release",
            "cancelled-callback-release",
            "expiry-and-stale-owner-release"
        ]
    );
    terminate(&mut server.child);
    assert!(server.child.try_wait()?.is_some());
    let released_port = TcpListener::bind(("127.0.0.1", server.port))?;
    drop(released_port);
    json_file(
        &server.directory.join("result.json"),
        &json!({"completed":completed,"controls":5,"owned_server_reaped":true,"native_executable":std::env::current_exe()?,"identity":identity,"new_original_or_parity_credit":0}),
    )?;
    println!(
        "{}",
        json!({"controls":5,"passed":5,"output":server.directory,"owned_server_reaped":true})
    );
    Ok(())
}
fn main() {
    let outcome = std::panic::catch_unwind(|| -> Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        if args.is_empty() {
            runtime.block_on(async {
                laravel::task::timeout(30.seconds(), parent())
                    .await
                    .map_err(|_| fail("Redis parent deadline"))?
            })
        } else if args.len() == 6
            && args[0] == "--worker"
            && args[2] == "--url"
            && args[4] == "--prefix"
        {
            runtime.block_on(worker(&args[1], &args[3], &args[5]))
        } else {
            Err(fail("unknown Redis matrix CLI/profile"))
        }
    });
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            eprintln!("Redis matrix failed: {error}");
            std::process::exit(1);
        }
        Err(_) => std::process::exit(1),
    }
}
