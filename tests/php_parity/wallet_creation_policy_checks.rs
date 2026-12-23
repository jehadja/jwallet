//! Real-SQL creation policy controls; original primary scenarios remain unchanged.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error,
    events::WalletCreatedEvent,
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
    models::{ModelOwner, Wallet},
    records::{AttributeValue as A, Attributes},
    repository::{WalletModelRepository, WalletRepository},
    wallet::{
        WalletService,
        creation::{
            DefaultWalletCreation, WalletCreationContext, WalletCreationPolicy,
            WalletCreationRequest,
        },
    },
};
use std::sync::{Arc, Mutex};
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Observe,
    Fail,
    Modify,
    Reuse,
}
struct State {
    mode: Mutex<Mode>,
    calls: Mutex<Vec<&'static str>>,
    existing: Mutex<Option<Arc<Wallet>>>,
    owner: Mutex<Option<usize>>,
    marker: Error,
}
impl Default for State {
    fn default() -> Self {
        Self {
            mode: Mutex::new(Mode::Observe),
            calls: Mutex::new(vec![]),
            existing: Mutex::new(None),
            owner: Mutex::new(None),
            marker: Error::runtime("actual early named wallet creation policy failure"),
        }
    }
}
impl State {
    fn reset(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
        self.calls.lock().unwrap().clear();
        *self.owner.lock().unwrap() = None;
    }
}
struct Policy(Arc<State>);
#[async_trait::async_trait]
impl WalletCreationPolicy for Policy {
    async fn create(
        &self,
        context: &WalletCreationContext<'_>,
        mut request: WalletCreationRequest<'_>,
    ) -> Result<Arc<Wallet>, Error> {
        self.0.calls.lock().unwrap().push("policy");
        *self.0.owner.lock().unwrap() = Some(request.owner.holder_ref() as *const _ as usize);
        let mode = *self.0.mode.lock().unwrap();
        match mode {
            Mode::Fail => return Err(self.0.marker.clone()),
            Mode::Reuse => return Ok(self.0.existing.lock().unwrap().clone().unwrap()),
            Mode::Modify => {
                request.attributes.retain(|(key, _)| {
                    !matches!(key.as_str(), "name" | "slug" | "decimal_places" | "meta")
                });
                request.attributes.extend(vec![
                    ("name".into(), A::Text("selected policy name".into())),
                    ("slug".into(), A::Text("selected-policy".into())),
                    ("decimal_places".into(), A::Integer(3)),
                    (
                        "meta".into(),
                        A::Json(serde_json::json!({"policy":"actual"})),
                    ),
                ])
            }
            Mode::Observe => {}
        }
        context.default_create(request).await
    }
}
struct Identifiers {
    base: IdentifierFactory,
    state: Arc<State>,
}
impl IdentifierFactoryService for Identifiers {
    fn generate(&self) -> Result<String, Error> {
        self.state.calls.lock().unwrap().push("identifier");
        self.base.generate()
    }
}
struct Repository(Arc<State>);
#[async_trait::async_trait]
impl WalletModelRepository for Repository {
    async fn create(&self, attributes: Attributes) -> Result<Arc<Wallet>, Error> {
        self.0.calls.lock().unwrap().push("repository");
        WalletRepository.create(attributes).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.instance(State::default());
            s.singleton_as(async |app| {
                Ok(Arc::new(Policy(app.resolve::<State>().await?))
                    as Arc<dyn WalletCreationPolicy>)
            });
            s.singleton(async |app| {
                Ok(Identifiers {
                    base: IdentifierFactory::new(
                        app.resolve::<dyn jwallet::clock::ClockService>().await?,
                        app.resolve::<IdentifierSequence>().await?,
                    ),
                    state: app.resolve::<State>().await?,
                })
            });
            s.singleton_as(async |app| {
                Ok(app.resolve::<Identifiers>().await? as Arc<dyn IdentifierFactoryService>)
            });
            s.singleton_as(async |app| {
                Ok(Arc::new(Repository(app.resolve::<State>().await?))
                    as Arc<dyn WalletModelRepository>)
            });
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |_event: laravel::event::Event<WalletCreatedEvent>| {
                laravel::resolve::<State>()
                    .await?
                    .calls
                    .lock()
                    .unwrap()
                    .push("event");
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
fn attributes(name: &str) -> Attributes {
    vec![("name".into(), A::Text(name.into()))]
}
async fn count(table: &str) -> u64 {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(table))
        .count()
        .await
        .unwrap()
}
async fn wallet_count() -> u64 {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    count(&tables.wallet).await
}
async fn money_counts() -> Vec<u64> {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    vec![
        count(&tables.transaction).await,
        count(&tables.transfer).await,
        count(&tables.purchase).await,
    ]
}
#[laravel::test(app=app)]
async fn direct_functional_default_creates_real_named_wallet_before_policy_consumer_is_wired(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Observe);
    let wallet = DefaultWalletCreation
        .create(
            &WalletCreationContext::new(&service),
            WalletCreationRequest {
                owner: &user,
                attributes: attributes("Default readiness"),
            },
        )
        .await
        .unwrap();
    assert_eq!(wallet.name(), "Default readiness");
    assert_eq!(wallet.slug(), "default-readiness");
    assert!(wallet.exists());
    assert_eq!(wallet.holder_key(), user.model_key());
    assert_eq!(
        &*state.calls.lock().unwrap(),
        &["identifier", "repository", "event"]
    );
    assert_eq!(wallet_count().await, 1);
    assert_eq!(money_counts().await, vec![0, 0, 0]);
    let reread = WalletRepository.get_by_uuid(&wallet.uuid()).await.unwrap();
    assert_eq!(reread.key(), wallet.key());
    assert_eq!(reread.name(), "Default readiness");
}
#[laravel::test(app=app)]
async fn selected_creation_failure_precedes_identifier_repository_events_and_writes(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Fail);
    let result = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .create_wallet(&user, attributes("Must not exist"))
        .await;
    let error = match result {
        Err(error) => error,
        Ok(_) => panic!("early configured wallet creation failure ignored"),
    };
    assert!(error.same_instance(&state.marker));
    assert_eq!(&*state.calls.lock().unwrap(), &["policy"]);
    assert_eq!(
        *state.owner.lock().unwrap(),
        Some(user.holder_ref() as *const _ as usize)
    );
    assert_eq!(wallet_count().await, 0);
    assert_eq!(money_counts().await, vec![0, 0, 0]);
}
#[laravel::test(app=app)]
async fn selected_creation_changes_actual_attributes_before_default_sql_and_retains_original_owner(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Modify);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let wallet = service
        .create_wallet(&user, attributes("Original caller"))
        .await
        .unwrap();
    assert_eq!(wallet.name(), "selected policy name");
    assert_eq!(wallet.slug(), "selected-policy");
    assert_eq!(wallet.decimal_places(), 3);
    assert_eq!(wallet.meta(), Some(serde_json::json!({"policy":"actual"})));
    assert_eq!(wallet.holder_key(), user.model_key());
    assert_eq!(
        *state.owner.lock().unwrap(),
        Some(user.holder_ref() as *const _ as usize)
    );
    assert_eq!(
        &*state.calls.lock().unwrap(),
        &["policy", "identifier", "repository", "event"]
    );
    let reread = WalletRepository.get_by_uuid(&wallet.uuid()).await.unwrap();
    assert_eq!(reread.name(), "selected policy name");
    assert_eq!(reread.meta(), wallet.meta());
    assert_eq!(wallet_count().await, 1);
}
#[laravel::test(app=app)]
async fn selected_creation_returns_actual_existing_arc_without_generating_or_inserting(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let existing = DefaultWalletCreation
        .create(
            &WalletCreationContext::new(&service),
            WalletCreationRequest {
                owner: &other,
                attributes: attributes("Existing selected"),
            },
        )
        .await
        .unwrap();
    let before = wallet_count().await;
    let state = laravel::resolve::<State>().await.unwrap();
    *state.existing.lock().unwrap() = Some(existing.clone());
    state.reset(Mode::Reuse);
    let actual = service
        .create_wallet(&user, attributes("Ignored by selected policy"))
        .await
        .unwrap();
    assert!(Arc::ptr_eq(&actual, &existing));
    assert_eq!(&*state.calls.lock().unwrap(), &["policy"]);
    assert_eq!(wallet_count().await, before);
    assert_eq!(money_counts().await, vec![0, 0, 0]);
    let cached = service
        .get_wallet(&user, &existing.slug())
        .await
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&cached, &existing));
    let holder = actual.holder().await.unwrap().unwrap();
    assert_eq!(
        holder.as_any().downcast_ref::<User>().unwrap().key(),
        user.key()
    );
    assert_eq!(actual.holder_key(), other.model_key());
}
#[laravel::test(app=app)]
async fn default_wallet_property_save_and_repository_find_bypass_named_creation_policy(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Fail);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let wallet = service.wallet_for(&user).await.unwrap();
    assert!(!wallet.exists());
    wallet.save().await.unwrap();
    assert!(wallet.exists());
    assert!(!state.calls.lock().unwrap().contains(&"policy"));
    assert_eq!(wallet_count().await, 1);
    let found = service
        .find_by_id(match wallet.key().unwrap() {
            jwallet::state::WalletKey::Integer(id) => id,
            _ => panic!("actual SQL integer key"),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.key(), wallet.key());
    assert!(!state.calls.lock().unwrap().contains(&"policy"));
}

#[laravel::test(app=app)]
async fn direct_named_relation_create_bypasses_creation_service_repository_and_wallet_event(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Fail);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let wallet = service
        .wallets(&user)
        .create(attributes("Direct relation"))
        .await
        .unwrap();
    assert!(wallet.exists());
    assert_eq!(wallet.name(), "Direct relation");
    assert_eq!(wallet.holder_key(), user.model_key());
    assert!(!wallet.uuid().is_empty());
    assert_eq!(wallet.raw_original_balance(), jwallet::NumberInput::from(0));
    let calls = state.calls.lock().unwrap().clone();
    assert!(!calls.contains(&"policy"));
    assert!(!calls.contains(&"repository"));
    assert!(!calls.contains(&"event"));
    assert_eq!(wallet_count().await, 1);
    assert_eq!(money_counts().await, vec![0, 0, 0]);
}

#[laravel::test(app=app)]
async fn direct_relation_uses_model_defaults_and_overrides_conflicting_holder_fields(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    laravel::resolve::<jwallet::config::WalletCreatingConfig>()
        .await
        .unwrap()
        .set_attributes(vec![
            (
                "balance".into(),
                A::Text("123456789012345678901234567890".into()),
            ),
            ("decimal_places".into(), A::Integer(6)),
            ("slug".into(), A::Text("service-only".into())),
        ]);
    let relation = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallets(&user);
    let wallet = relation
        .create(vec![
            ("name".into(), A::Text("From Relation".into())),
            ("holder_id".into(), A::Integer(other.key())),
            ("holder_type".into(), A::Text("other".into())),
        ])
        .await
        .unwrap();
    assert_eq!(wallet.raw_original_balance(), jwallet::NumberInput::from(0));
    assert_eq!(wallet.decimal_places(), 2);
    assert_eq!(wallet.slug(), "from-relation");
    let stored = relation.first().await.unwrap().unwrap();
    assert_eq!(stored.key(), wallet.key());
    assert_eq!(stored.holder_key(), user.model_key());
    assert_eq!(stored.holder_type(), user.holder_ref().kind);
    assert_eq!(
        jwallet::persistence::read_balance(&stored).await.unwrap(),
        "0"
    );
    assert_eq!(money_counts().await, vec![0, 0, 0]);
}

fn two_connections() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(|p| {
            p.add(jwallet::JwalletServiceProvider);
            p.add(crate::support::models::TestFixtureProvider);
        })
        .with_config(|config, _| {
            let database = &mut config.database;
            database.add_connection("related", database.connections[&database.default].clone());
        })
        .create()
}

#[laravel::test(app=two_connections)]
async fn direct_relation_writes_and_reads_only_the_holders_connection(_app: laravel::Application) {
    laravel::db::using_connection("related", async {
        jwallet::create_tables().await.unwrap();
    })
    .await;
    let owner = UserFactory::create().await.unwrap();
    owner
        .holder_ref()
        .set_model_connection(Some("related".into()));
    let relation = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallets(&owner);
    let wallet = relation
        .create(attributes("Separate account"))
        .await
        .unwrap();
    assert_eq!(wallet_count().await, 0);
    assert_eq!(relation.count().await.unwrap(), 1);
    assert_eq!(relation.first().await.unwrap().unwrap().key(), wallet.key());
    let rows = relation.get().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].uuid(), wallet.uuid());
    assert_eq!(
        rows[0]
            .record_state()
            .unwrap()
            .configured_connection()
            .as_deref(),
        Some("related")
    );
}

#[laravel::test(app=two_connections)]
async fn inherited_wallet_cannot_deposit_into_a_different_connections_ledger(
    _app: laravel::Application,
) {
    let related_owner = laravel::db::using_connection("related", async {
        jwallet::create_tables().await.unwrap();
        UserFactory::create().await.unwrap()
    })
    .await;
    let owner = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    // An existing wallet with the same numeric key on the default connection
    // ensures a foreign-key check cannot hide an incorrectly routed deposit.
    let local = service
        .wallets(&owner)
        .create(attributes("Local"))
        .await
        .unwrap();
    related_owner
        .holder_ref()
        .set_model_connection(Some("related".into()));
    let remote = service
        .wallets(&related_owner)
        .create(attributes("Related"))
        .await
        .unwrap();
    assert_eq!(local.key(), remote.key());
    assert_ne!(local.uuid(), remote.uuid());
    assert!(remote.holder().await.unwrap().is_some());
    let result = remote.deposit(10, None, true).await;
    let local_rows = money_counts().await;
    let remote_rows = laravel::db::using_connection("related", money_counts()).await;
    assert_eq!(
        (
            result.is_err(),
            jwallet::persistence::read_balance(&local).await.unwrap(),
            jwallet::persistence::read_balance(&remote).await.unwrap(),
            local_rows,
            remote_rows,
        ),
        (true, "0".into(), "0".into(), vec![0, 0, 0], vec![0, 0, 0]),
    );
    assert_eq!(
        result.err().unwrap().kind(),
        jwallet::ErrorKind::ConnectionMismatch
    );
    assert_eq!(local.balance().await.unwrap(), "0");
    assert_eq!(remote.balance().await.unwrap(), "0");
}
