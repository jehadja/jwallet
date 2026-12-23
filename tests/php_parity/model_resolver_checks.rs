//! Default polymorphic loaders hydrate actual native host records.
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    models::{HolderRef, ModelOwner, PayableModel, PayableModelRegistry, PayableModelResolver},
    records::{self, RecordRoute},
    state::WalletKey,
};
use laravel::{
    db::{self, values},
    model::model,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[model(table = "resolver_people")]
struct PersonRecord {
    pub id: i64,
    pub name: String,
}
#[model(table = "resolver_members")]
struct MemberRecord {
    #[key]
    pub code: String,
    pub title: String,
}
#[model(table = "resolver_people", connection = "directory")]
struct DirectoryPersonRecord {
    pub id: i64,
    pub name: String,
}
struct Person {
    record: PersonRecord,
    holder: HolderRef,
}
impl Person {
    fn from_record(record: PersonRecord) -> Self {
        let holder = HolderRef::new("people", WalletKey::Integer(record.id));
        Self { record, holder }
    }
}
impl ModelOwner for Person {
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}
struct Member {
    record: MemberRecord,
    holder: HolderRef,
}
impl Member {
    fn from_record(record: MemberRecord) -> Self {
        let holder = HolderRef::new("members", WalletKey::Text(record.code.clone()));
        Self { record, holder }
    }
}
impl ModelOwner for Member {
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}
struct DirectoryPerson {
    record: DirectoryPersonRecord,
    holder: HolderRef,
}
impl ModelOwner for DirectoryPerson {
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}
struct DirectoryWalletFactory;
impl records::WalletRecordFactory for DirectoryWalletFactory {
    fn route(&self) -> RecordRoute {
        RecordRoute {
            model_identity: None,
            table: None,
            connection: Some("directory".into()),
        }
    }
    fn make(
        &self,
        state: Arc<records::WalletRecordState>,
    ) -> Result<Arc<dyn records::WalletRecord>, Error> {
        Ok(Arc::new(records::BaseWalletRecord::from_state(state)))
    }
}
struct DirectoryTransactionFactory;
impl records::TransactionRecordFactory for DirectoryTransactionFactory {
    fn route(&self) -> RecordRoute {
        RecordRoute {
            model_identity: None,
            table: None,
            connection: Some("directory".into()),
        }
    }
    fn make(
        &self,
        state: Arc<records::TransactionRecordState>,
    ) -> Result<Arc<dyn records::TransactionRecord>, Error> {
        Ok(Arc::new(records::BaseTransactionRecord::from_state(state)))
    }
}
fn builder() -> laravel::foundation::ApplicationBuilder {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
        })
        .with_config(|config, _| {
            let source = config
                .database
                .connections
                .get(&config.database.default)
                .unwrap()
                .clone();
            config.database.add_connection("directory", source);
        })
        .with_services(|services| {
            services.singleton_as(async |_| {
                Ok(Arc::new(DirectoryWalletFactory) as Arc<dyn records::WalletRecordFactory>)
            });
            services.singleton_as(async |_| {
                Ok(Arc::new(DirectoryTransactionFactory)
                    as Arc<dyn records::TransactionRecordFactory>)
            });
        })
}
fn application() -> laravel::Application {
    builder().create()
}
struct OverrideResolver;
#[async_trait::async_trait]
impl PayableModelResolver for OverrideResolver {
    async fn load(
        &self,
        _kind: &str,
        key: &WalletKey,
    ) -> Result<Option<Arc<dyn PayableModel>>, Error> {
        let WalletKey::Integer(key) = key else {
            return Ok(None);
        };
        Ok(PersonRecord::find(*key)
            .await
            .map_err(Error::from_framework_transport)?
            .map(|record| Arc::new(Person::from_record(record)) as Arc<dyn PayableModel>))
    }
}
fn override_application() -> laravel::Application {
    builder()
        .with_services(|services| {
            services.singleton_as(async |_| {
                Ok(Arc::new(OverrideResolver) as Arc<dyn PayableModelResolver>)
            });
        })
        .create()
}
async fn fixture() -> Arc<PayableModelRegistry> {
    for (name, label) in [
        ("sqlite", "Default Alice"),
        ("directory", "Directory Alice"),
    ] {
        let connection = db::connection(name).unwrap();
        connection
            .schema()
            .create("resolver_people", |table| {
                table.id();
                table.string("name");
            })
            .await
            .unwrap();
        connection
            .table("resolver_people")
            .insert(values! {id:1,name:label})
            .await
            .unwrap();
    }
    db::default_connection()
        .unwrap()
        .schema()
        .create("resolver_members", |table| {
            table.string("code").primary();
            table.string("title");
        })
        .await
        .unwrap();
    for (code, title) in [("007", "Padded"), ("7", "Plain")] {
        db::table("resolver_members")
            .insert(values! {code:code,title:title})
            .await
            .unwrap();
    }
    laravel::resolve::<PayableModelRegistry>()
        .await
        .unwrap()
        .into()
}
fn register_people(registry: &PayableModelRegistry, calls: Arc<AtomicUsize>) {
    registry.register::<Person, _, _>("people", move |key| {
        calls.fetch_add(1, Ordering::SeqCst);
        async move {
            let WalletKey::Integer(key) = key else {
                return Err(Error::runtime("integer person key required"));
            };
            Ok(PersonRecord::find(key)
                .await
                .map_err(Error::from_framework_transport)?
                .map(|record| Arc::new(Person::from_record(record))))
        }
    });
}
#[laravel::test(app=application)]
async fn registered_integer_loader_reads_live_sql_and_keeps_the_concrete_host_model(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    let calls = Arc::new(AtomicUsize::new(0));
    register_people(&registry, calls.clone());
    let resolver: Arc<dyn PayableModelResolver> = laravel::resolve::<dyn PayableModelResolver>()
        .await
        .unwrap()
        .into();
    assert!(Arc::ptr_eq(
        &resolver,
        &(registry.clone() as Arc<dyn PayableModelResolver>)
    ));
    let first = resolver
        .load("people", &WalletKey::Integer(1))
        .await
        .unwrap()
        .expect("registered real row must hydrate");
    assert_eq!(
        first.as_any().downcast_ref::<Person>().unwrap().record.name,
        "Default Alice"
    );
    db::table("resolver_people")
        .filter(db::col("id").eq(1))
        .update(values! {name:"Updated Alice"})
        .await
        .unwrap();
    let second = resolver
        .load("people", &WalletKey::Integer(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        second
            .as_any()
            .downcast_ref::<Person>()
            .unwrap()
            .record
            .name,
        "Updated Alice"
    );
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
#[laravel::test(app=application)]
async fn registered_text_key_remains_exact_and_does_not_alias_an_integer(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    registry.register::<Member, _, _>("members", |key| async move {
        let WalletKey::Text(key) = key else {
            return Err(Error::runtime("text member key required"));
        };
        Ok(MemberRecord::find(key)
            .await
            .map_err(Error::from_framework_transport)?
            .map(|record| Arc::new(Member::from_record(record))))
    });
    let value = registry
        .load("members", &WalletKey::Text("007".into()))
        .await
        .unwrap()
        .expect("exact textual primary key");
    let member = value.as_any().downcast_ref::<Member>().unwrap();
    assert_eq!(member.record.code, "007");
    assert_eq!(member.record.title, "Padded");
    assert!(
        registry
            .load("members", &WalletKey::Integer(7))
            .await
            .is_err()
    );
}
#[laravel::test(app=application)]
async fn registered_missing_row_runs_the_loader_and_returns_none(_app: laravel::Application) {
    let registry = fixture().await;
    let calls = Arc::new(AtomicUsize::new(0));
    register_people(&registry, calls.clone());
    assert!(PersonRecord::find(404).await.unwrap().is_none());
    assert!(
        registry
            .load("people", &WalletKey::Integer(404))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=application)]
async fn unknown_kind_is_a_configuration_error_not_a_missing_record(_app: laravel::Application) {
    let registry = fixture().await;
    let error = registry
        .load("not-registered", &WalletKey::Integer(1))
        .await
        .err()
        .expect("unknown kind must report required host registration");
    assert_eq!(error.kind(), ErrorKind::ModelNotRegistered);
    assert_eq!(error.code(), "0");
    assert_eq!(error.origin(), ErrorOrigin::Infrastructure);
}
#[laravel::test(app=application)]
async fn latest_registration_keeps_the_actual_returned_arc_and_error_identity(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    let calls = Arc::new(AtomicUsize::new(0));
    register_people(&registry, calls);
    let actual = Arc::new(Person::from_record(
        PersonRecord::find(1).await.unwrap().unwrap(),
    ));
    let expected = actual.clone();
    registry.register::<Person, _, _>("people", move |_| {
        let value = actual.clone();
        async move { Ok(Some(value)) }
    });
    let loaded = registry
        .load("people", &WalletKey::Integer(1))
        .await
        .unwrap()
        .expect("replacement loader result");
    assert!(Arc::ptr_eq(&loaded, &(expected as Arc<dyn PayableModel>)));
    let failure = Error::runtime("actual host loader failure");
    let expected = failure.clone();
    registry.register::<Person, _, _>("people", move |_| {
        let failure = failure.clone();
        async move { Err(failure) }
    });
    let error = registry
        .load("people", &WalletKey::Integer(1))
        .await
        .err()
        .expect("loader error is propagated");
    assert!(error.same_instance(&expected));
}
#[laravel::test(app=application)]
async fn inherited_connection_is_scoped_and_explicit_native_model_connection_wins(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    register_people(&registry, Arc::new(AtomicUsize::new(0)));
    let loaded = registry
        .load_on("people", &WalletKey::Integer(1), Some("directory"))
        .await
        .unwrap()
        .expect("parent connection's actual row");
    assert_eq!(
        loaded
            .as_any()
            .downcast_ref::<Person>()
            .unwrap()
            .record
            .name,
        "Directory Alice"
    );
    assert_eq!(db::default_connection().unwrap().name(), "sqlite");
    registry.register::<DirectoryPerson, _, _>("explicit", |key| async move {
        let WalletKey::Integer(key) = key else {
            return Err(Error::runtime("integer key required"));
        };
        Ok(DirectoryPersonRecord::find(key)
            .await
            .map_err(Error::from_framework_transport)?
            .map(|record| {
                let holder = HolderRef::new("explicit", WalletKey::Integer(record.id));
                Arc::new(DirectoryPerson { record, holder })
            }))
    });
    let explicit = registry
        .load_on("explicit", &WalletKey::Integer(1), Some("sqlite"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        explicit
            .as_any()
            .downcast_ref::<DirectoryPerson>()
            .unwrap()
            .record
            .name,
        "Directory Alice"
    );
}
#[laravel::test(app=application)]
async fn actual_wallet_holder_and_transaction_payable_use_the_default_registry(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    register_people(&registry, Arc::new(AtomicUsize::new(0)));
    db::using_connection("directory", jwallet::create_tables())
        .await
        .unwrap();
    db::connection("directory").unwrap().table("wallets").insert(values!{
        id:1,holder_type:"people",holder_id:1,name:"Directory wallet",slug:"default",uuid:"019b0000-0000-7000-8000-000000000001",balance:"0",decimal_places:2
    }).await.unwrap();
    let wallet = jwallet::persistence::find_wallet_by_id(Some(&WalletKey::Integer(1)))
        .await
        .unwrap()
        .unwrap();
    let holder = wallet
        .holder()
        .await
        .unwrap()
        .expect("persisted wallet relation");
    assert_eq!(
        holder
            .as_any()
            .downcast_ref::<Person>()
            .unwrap()
            .record
            .name,
        "Directory Alice"
    );
    assert!(Arc::ptr_eq(
        &holder,
        &wallet.holder().await.unwrap().unwrap()
    ));
    let now = laravel::now();
    let transaction =
        jwallet::persistence::create_transaction(jwallet::transform::TransactionDto {
            uuid: "019b0000-0000-7000-8000-000000000002".into(),
            payable_type: "people".into(),
            payable_id: WalletKey::Integer(1),
            wallet_id: 1,
            transaction_type: jwallet::models::TransactionType::Deposit,
            amount: 3.into(),
            confirmed: true,
            meta: None,
            created_at: now.clone(),
            updated_at: now,
        })
        .await
        .unwrap();
    let payable = transaction
        .payable()
        .await
        .unwrap()
        .expect("persisted transaction relation");
    assert_eq!(
        payable
            .as_any()
            .downcast_ref::<Person>()
            .unwrap()
            .record
            .name,
        "Directory Alice"
    );
}

#[laravel::test(app=override_application)]
async fn explicit_resolver_binding_still_overrides_the_default_registry(
    _app: laravel::Application,
) {
    let registry = fixture().await;
    registry.register::<Person, _, _>("people", |_| async {
        Err(Error::runtime(
            "default registry must not intercept host override",
        ))
    });
    let resolver = laravel::resolve::<dyn PayableModelResolver>()
        .await
        .unwrap();
    let loaded = resolver
        .load("people", &WalletKey::Integer(1))
        .await
        .unwrap()
        .expect("actual host override");
    assert_eq!(
        loaded
            .as_any()
            .downcast_ref::<Person>()
            .unwrap()
            .record
            .name,
        "Default Alice"
    );
}
