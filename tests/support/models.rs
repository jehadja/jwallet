//! Distinct configured model fixtures from PHP tests/Infra/PackageModels.
//! Actual typed projections share input state; no wallet persistence is implemented.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use std::sync::Arc;

use jwallet::models::{WalletQueryPort, WalletQueryProvider};
use jwallet::state::WalletKey;

use jwallet::records::{
    AttributeValue, ConfiguredRecordFactories, RecordSeed, TransactionRecord,
    TransactionRecordFactory, TransactionRecordState, TransferRecord, TransferRecordFactory,
    TransferRecordState, WalletRecord, WalletRecordFactory, WalletRecordState,
};

macro_rules! fixture_record {
    ($record:ident,$state:ident,$contract:ident,$factory:ident,$factory_contract:ident) => {
        pub struct $record {
            state: Arc<$state>,
        }
        impl $record {
            pub fn from_state(state: Arc<$state>) -> Self {
                Self { state }
            }
        }
        impl Default for $record {
            fn default() -> Self {
                Self::from_state(Arc::new($state::from_seed(RecordSeed::empty())))
            }
        }
        impl $contract for $record {
            fn state(&self) -> &Arc<$state> {
                &self.state
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
        }
        pub struct $factory;
        impl $factory_contract for $factory {
            fn route(&self) -> jwallet::records::RecordRoute {
                jwallet::records::RecordRoute::default()
                    .with_model_identity(jwallet::records::ModelIdentity::of::<$record>())
            }
            fn make(&self, state: Arc<$state>) -> Result<Arc<dyn $contract>, jwallet::Error> {
                Ok(Arc::new($record::from_state(state)))
            }
        }
    };
}
fixture_record!(
    TestWallet,
    WalletRecordState,
    WalletRecord,
    TestWalletFactory,
    WalletRecordFactory
);
fixture_record!(
    TestTransaction,
    TransactionRecordState,
    TransactionRecord,
    TestTransactionFactory,
    TransactionRecordFactory
);
fixture_record!(
    TestTransfer,
    TransferRecordState,
    TransferRecord,
    TestTransferFactory,
    TransferRecordFactory
);

fixture_record!(
    MyWallet,
    WalletRecordState,
    WalletRecord,
    MyWalletFactory,
    WalletRecordFactory
);
impl MyWallet {
    pub fn hello_world(&self) -> String {
        "hello world".to_owned()
    }
}

impl TestTransaction {
    pub fn raw_bank_method(&self) -> Option<AttributeValue> {
        self.state.attribute("bank_method")
    }
    /// Checked convenience for the original string/null fixture cases only.
    pub fn bank_method(&self) -> Option<String> {
        match self.state.attribute("bank_method") {
            None | Some(AttributeValue::Null) => None,
            Some(AttributeValue::Text(value)) => Some(value),
            _ => panic!("source bank_method fixture expects nullable string"),
        }
    }
}

pub struct TestFixtureProvider;

impl ServiceProvider for TestFixtureProvider {
    fn config(&self, config: &mut laravel::config::Config, _env: &laravel::config::Env) {
        config.set(jwallet::config::WalletTables {
            prefix: "tests".into(),
            wallet: "wallet".into(),
            transaction: "transaction".into(),
            transfer: "transfer".into(),
            purchase: "purchase".into(),
        });
    }
    async fn boot(&self, _app: &laravel::container::Container) -> laravel::Result<()> {
        jwallet::create_tables().await?;
        super::native_fixtures::ensure_users_table().await?;
        super::items::ensure_items_table().await?;
        super::managers::ensure_managers_table().await?;
        Ok(())
    }
    fn register(&self, app: &mut Registrar) {
        // The pinned PHP TestCase configures wallet.purchase.table as "purchase".
        app.instance(jwallet::config::WalletPurchaseConfig::new(Some(
            "purchase".into(),
        )));
        app.singleton(async |_| Ok(super::fixture_inputs::FixtureInputRegistry::default()));
        // Lazy like the PHP container: reverse-rate construction must not run at host boot.
        app.bind_as(async |container| {
            let math = container
                .resolve::<dyn jwallet::math::MathOperations>()
                .await?;
            Ok(Arc::new(super::exchange::MyExchange::new(math)?)
                as Arc<dyn jwallet::exchange::ExchangeConverter>)
        });

        app.singleton_as(async |_app| {
            Ok(Arc::new(TestWalletFactory) as Arc<dyn WalletRecordFactory>)
        });
        app.singleton_as(async |_app| {
            Ok(Arc::new(TestTransactionFactory) as Arc<dyn TransactionRecordFactory>)
        });
        app.singleton_as(async |_app| {
            Ok(Arc::new(TestTransferFactory) as Arc<dyn TransferRecordFactory>)
        });
        app.singleton(async |_app| {
            Ok(ConfiguredRecordFactories::new(
                Arc::new(TestWalletFactory),
                Arc::new(TestTransactionFactory),
                Arc::new(TestTransferFactory),
            ))
        });
        app.singleton_as(async |_app| {
            Ok(Arc::new(super::payables::NativePayableResolver)
                as Arc<dyn jwallet::models::PayableModelResolver>)
        });
        app.bind(async |_app| Ok(TestTransaction::default()));
        app.bind(async |_app| Ok(TestTransfer::default()));
        app.bind(async |_app| Ok(TestWallet::default()));
    }
}

#[derive(Default)]
struct UpdateFailingQuery;

#[async_trait::async_trait]
impl WalletQueryPort for UpdateFailingQuery {
    fn where_key(self: Arc<Self>, _key: Option<WalletKey>) -> Arc<dyn WalletQueryPort> {
        self
    }

    async fn update(&self, _values: jwallet::Metadata) -> Result<u64, jwallet::Error> {
        Err(jwallet::Error::pdo(""))
    }
}

/// The original explicit query/model double; it supplies no database-money behavior.
#[allow(
    dead_code,
    reason = "Retain the source mock's declared but unused balance/key fixtures"
)]
pub struct UpdateFailingWallet {
    pub inner: jwallet::models::Wallet,
    pub balance_stub: String,
    pub key_stub: WalletKey,
    query: Arc<UpdateFailingQuery>,
}

impl UpdateFailingWallet {
    pub fn new() -> Self {
        Self {
            inner: jwallet::models::Wallet::default(),
            balance_stub: "125".to_owned(),
            key_stub: WalletKey::Integer(1),
            query: Arc::new(UpdateFailingQuery),
        }
    }
}

impl WalletQueryProvider for UpdateFailingWallet {
    fn new_query(&self) -> Arc<dyn WalletQueryPort> {
        self.query.clone()
    }
}
