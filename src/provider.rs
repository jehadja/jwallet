//! Package registration for the currently authored service contracts.
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::{
    config::WalletConfigure, formatter::FormatterService, json::JsonService, math::MathService,
};

/// Registers the wallet library and its replaceable native service boundaries.
pub struct JwalletServiceProvider;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceLifetime {
    Singleton,
    Transient,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceDescriptor {
    pub rust_type: std::any::TypeId,
    pub lifetime: ServiceLifetime,
}

/// Capability contract for the source's deferred provider and service catalog.
/// The eventual catalog must be derived from actual lazy registration declarations.
pub trait DeferredServiceProvider: ServiceProvider {
    fn provides(&self) -> Vec<ServiceDescriptor>;
}

impl DeferredServiceProvider for JwalletServiceProvider {
    fn provides(&self) -> Vec<ServiceDescriptor> {
        fn descriptor<T: ?Sized + 'static>(lifetime: ServiceLifetime) -> ServiceDescriptor {
            ServiceDescriptor {
                rust_type: std::any::TypeId::of::<T>(),
                lifetime,
            }
        }
        use ServiceLifetime::{Singleton, Transient};
        vec![
            descriptor::<crate::gift::GiftService>(Singleton),
            descriptor::<crate::assistant::DefaultOperationAssistant>(Singleton),
            descriptor::<dyn crate::assistant::OperationAssistant>(Singleton),
            descriptor::<crate::wallet::creation::DefaultWalletCreation>(Singleton),
            descriptor::<dyn crate::wallet::creation::WalletCreationPolicy>(Singleton),
            descriptor::<crate::events::DefaultEventAssembler>(Singleton),
            descriptor::<crate::events::DefaultBufferedEventDispatcher>(Singleton),
            descriptor::<dyn crate::events::BufferedEventDispatcher>(Singleton),
            descriptor::<dyn crate::events::WalletCreatedEventAssembler>(Singleton),
            descriptor::<dyn crate::events::TransactionCreatedEventAssembler>(Singleton),
            descriptor::<dyn crate::events::BalanceUpdatedEventAssembler>(Singleton),
            descriptor::<crate::pricing::DiscountService>(Singleton),
            descriptor::<crate::pricing::TaxService>(Singleton),
            descriptor::<dyn crate::pricing::DiscountPolicy>(Singleton),
            descriptor::<dyn crate::pricing::TaxPolicy>(Singleton),
            descriptor::<crate::translation::LocaleConfig>(Singleton),
            descriptor::<crate::translation::CatalogTranslator>(Singleton),
            descriptor::<dyn crate::translation::Translator>(Singleton),
            descriptor::<crate::transform::DefaultTransferDtoTransformer>(Singleton),
            descriptor::<dyn crate::transform::TransferDtoTransformer>(Singleton),
            descriptor::<crate::transform::DefaultTransactionDtoTransformer>(Singleton),
            descriptor::<dyn crate::transform::TransactionDtoTransformer>(Singleton),
            descriptor::<crate::records::AttributeAssignmentPolicy>(Singleton),
            descriptor::<crate::preparation::DefaultPreparation>(Singleton),
            descriptor::<dyn crate::preparation::WalletPreparation>(Singleton),
            descriptor::<crate::preparation::DefaultConsistency>(Singleton),
            descriptor::<dyn crate::preparation::ConsistencyPolicy>(Singleton),
            descriptor::<crate::payment::PaymentService>(Singleton),
            descriptor::<crate::basket::BasketService>(Singleton),
            descriptor::<dyn crate::basket::AvailabilityPolicy>(Singleton),
            descriptor::<crate::eager::EagerLoaderService>(Singleton),
            descriptor::<dyn crate::eager::EagerLoader>(Singleton),
            descriptor::<crate::purchase::PurchaseQueryHandler>(Singleton),
            descriptor::<crate::purchase::PurchaseService>(Singleton),
            descriptor::<dyn crate::transfer::TransferRepository>(Singleton),
            descriptor::<dyn crate::repository::TransactionRepository>(Singleton),
            descriptor::<dyn crate::transfer::PurchaseRepository>(Singleton),
            descriptor::<crate::transfer::TransferService>(Singleton),
            descriptor::<crate::exchange::ExchangeService>(Singleton),
            descriptor::<dyn crate::exchange::ExchangeConverter>(Singleton),
            descriptor::<crate::repository::WalletRepository>(Singleton),
            descriptor::<dyn crate::repository::WalletBalanceRepository>(Singleton),
            descriptor::<dyn crate::repository::WalletModelRepository>(Singleton),
            descriptor::<dyn crate::projector::WalletBatchProjector>(Singleton),
            descriptor::<crate::config::WalletStorageConfig>(Singleton),
            descriptor::<crate::config::WalletLockConfig>(Singleton),
            descriptor::<dyn crate::clock::ClockService>(Singleton),
            descriptor::<crate::cast::CastService>(Transient),
            descriptor::<dyn crate::cast::WalletCast>(Singleton),
            descriptor::<crate::identifier::IdentifierSequence>(Singleton),
            descriptor::<dyn crate::identifier::IdentifierFactoryService>(Singleton),
            descriptor::<crate::balance_state::StateService>(Singleton),
            descriptor::<dyn crate::balance_state::BalanceState>(Singleton),
            descriptor::<crate::atomic::AtomicService>(Singleton),
            descriptor::<crate::api::TransactionQueryHandler>(Singleton),
            descriptor::<crate::api::TransferQueryHandler>(Singleton),
            descriptor::<MathService>(Transient),
            descriptor::<dyn crate::math::MathOperations>(Singleton),
            descriptor::<FormatterService>(Transient),
            descriptor::<dyn crate::formatter::FormatterOperations>(Singleton),
            descriptor::<JsonService>(Transient),
            descriptor::<dyn crate::json::JsonOperations>(Singleton),
            descriptor::<WalletConfigure>(Singleton),
            descriptor::<dyn crate::records::WalletRecordFactory>(Singleton),
            descriptor::<dyn crate::records::TransactionRecordFactory>(Singleton),
            descriptor::<dyn crate::records::TransferRecordFactory>(Singleton),
            descriptor::<crate::records::ConfiguredRecordFactories>(Singleton),
            descriptor::<crate::database::ConnectionService>(Singleton),
            descriptor::<crate::database::DatabaseService>(Singleton),
            descriptor::<crate::storage::StorageService>(Singleton),
            descriptor::<dyn crate::storage::StorageOperations>(Singleton),
            descriptor::<crate::storage::StorageServiceLockDecorator>(Singleton),
            descriptor::<crate::lock::LockService>(Singleton),
            descriptor::<crate::wallet::WalletService>(Singleton),
            descriptor::<crate::regulator::RegulatorService>(Singleton),
            descriptor::<crate::regulator::scratch::DefaultRegulatorScratch>(Singleton),
            descriptor::<dyn crate::regulator::scratch::RegulatorScratch>(Singleton),
            descriptor::<crate::bookkeeper::BookkeeperService>(Singleton),
            descriptor::<dyn crate::models::PayableModelResolver>(Singleton),
            descriptor::<crate::models::PayableModelRegistry>(Singleton),
            descriptor::<crate::cart::Cart<'static>>(Transient),
            descriptor::<crate::models::Transaction>(Transient),
            descriptor::<crate::models::Transfer>(Transient),
            descriptor::<crate::models::Purchase>(Transient),
            descriptor::<crate::models::Wallet>(Transient),
        ]
    }
}

impl ServiceProvider for JwalletServiceProvider {
    fn config(&self, config: &mut laravel::config::Config, _env: &laravel::config::Env) {
        config.set(crate::config::WalletTables::default());
        config.set(crate::config::WalletDefaults::default());
        config.set(crate::config::WalletStorageConfig::default());
        config.set(crate::config::WalletLockConfig::default());
        config.set(crate::translation::LocaleConfig::default());
    }
    fn register(&self, app: &mut Registrar) {
        if crate::config::migrations_enabled() {
            app.migrations().add(crate::migrations());
        }
        app.instance(
            app.config()
                .section::<crate::config::WalletTables>()
                .clone(),
        );
        app.instance(
            app.config()
                .section::<crate::config::WalletDefaults>()
                .clone(),
        );
        app.instance(
            app.config()
                .section::<crate::config::WalletStorageConfig>()
                .clone(),
        );
        app.instance(
            app.config()
                .section::<crate::config::WalletLockConfig>()
                .clone(),
        );
        app.instance(
            app.config()
                .section::<crate::translation::LocaleConfig>()
                .clone(),
        );
        app.singleton(async |app| {
            Ok(crate::translation::CatalogTranslator::new(
                (*app.resolve::<crate::translation::LocaleConfig>().await?).clone(),
            ))
        });
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::translation::CatalogTranslator>()
                .await? as std::sync::Arc<dyn crate::translation::Translator>)
        });
        app.instance(JwalletServiceProvider);
        app.instance(crate::events::DispatcherService::default());
        app.singleton(async |_| Ok(crate::events::DefaultBufferedEventDispatcher));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::events::DefaultBufferedEventDispatcher>()
                .await?
                as std::sync::Arc<dyn crate::events::BufferedEventDispatcher>)
        });

        app.instance(crate::balance_state::StateService::new());
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::balance_state::StateService>().await?
                as std::sync::Arc<dyn crate::balance_state::BalanceState>)
        });
        app.instance(crate::config::WalletCreatingConfig::default());
        app.singleton(async |_app| Ok(crate::gift::GiftService));
        app.singleton(async |app| {
            Ok(crate::assistant::DefaultOperationAssistant::new(
                app.resolve::<dyn crate::cast::WalletCast>().await?,
                app.resolve::<dyn crate::math::MathOperations>().await?,
            ))
        });
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::assistant::DefaultOperationAssistant>()
                .await? as std::sync::Arc<dyn crate::assistant::OperationAssistant>)
        });

        app.instance(crate::wallet::creation::DefaultWalletCreation);
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::wallet::creation::DefaultWalletCreation>()
                .await?
                as std::sync::Arc<dyn crate::wallet::creation::WalletCreationPolicy>)
        });

        app.singleton(async |app| {
            Ok(crate::events::DefaultEventAssembler::new(
                app.resolve::<dyn crate::clock::ClockService>().await?,
            ))
        });
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::events::DefaultEventAssembler>()
                .await?
                as std::sync::Arc<dyn crate::events::WalletCreatedEventAssembler>)
        });
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::events::DefaultEventAssembler>()
                .await?
                as std::sync::Arc<dyn crate::events::TransactionCreatedEventAssembler>)
        });
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::events::DefaultEventAssembler>()
                .await?
                as std::sync::Arc<dyn crate::events::BalanceUpdatedEventAssembler>)
        });
        app.singleton(async |_app| Ok(crate::pricing::DiscountService));
        app.singleton(async |_app| Ok(crate::pricing::TaxService));
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::pricing::DiscountService>().await?
                as std::sync::Arc<dyn crate::pricing::DiscountPolicy>)
        });
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::pricing::TaxService>().await?
                as std::sync::Arc<dyn crate::pricing::TaxPolicy>)
        });
        app.singleton(async |_| Ok(crate::transform::DefaultTransferDtoTransformer));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::transform::DefaultTransferDtoTransformer>()
                .await?
                as std::sync::Arc<dyn crate::transform::TransferDtoTransformer>)
        });
        app.singleton(async |_app| Ok(crate::transform::DefaultTransactionDtoTransformer));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::transform::DefaultTransactionDtoTransformer>()
                .await?
                as std::sync::Arc<dyn crate::transform::TransactionDtoTransformer>)
        });
        app.singleton(async |_app| Ok(crate::records::AttributeAssignmentPolicy::default()));
        app.singleton(async |_app| Ok(crate::payment::PaymentService));
        app.singleton(async |_| Ok(crate::basket::BasketService));
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::basket::BasketService>().await?
                as std::sync::Arc<dyn crate::basket::AvailabilityPolicy>)
        });
        app.singleton(async |app| {
            Ok(crate::eager::EagerLoaderService::new(
                app.resolve::<dyn crate::cast::WalletCast>().await?,
                app.resolve::<dyn crate::repository::WalletModelRepository>()
                    .await?,
            ))
        });
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::eager::EagerLoaderService>().await?
                as std::sync::Arc<dyn crate::eager::EagerLoader>)
        });
        app.singleton(async |_app| Ok(crate::purchase::PurchaseQueryHandler));
        app.singleton(async |_app| Ok(crate::purchase::PurchaseService));
        app.singleton_as(async |_| {
            Ok(
                std::sync::Arc::new(crate::repository::SqlTransactionRepository)
                    as std::sync::Arc<dyn crate::repository::TransactionRepository>,
            )
        });
        app.singleton_as(async |_| {
            Ok(std::sync::Arc::new(crate::transfer::SqlTransferRepository)
                as std::sync::Arc<dyn crate::transfer::TransferRepository>)
        });
        app.singleton_as(async |_| {
            Ok(std::sync::Arc::new(crate::transfer::SqlPurchaseRepository)
                as std::sync::Arc<dyn crate::transfer::PurchaseRepository>)
        });
        app.singleton(async |app| {
            Ok(crate::transfer::TransferService::new(
                app.resolve::<dyn crate::transfer::TransferRepository>()
                    .await?,
                app.resolve::<dyn crate::transfer::PurchaseRepository>()
                    .await?,
            ))
        });

        app.singleton(async |_| Ok(crate::preparation::DefaultPreparation));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::preparation::DefaultPreparation>()
                .await? as std::sync::Arc<dyn crate::preparation::WalletPreparation>)
        });
        app.singleton(async |_| Ok(crate::preparation::DefaultConsistency));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::preparation::DefaultConsistency>()
                .await? as std::sync::Arc<dyn crate::preparation::ConsistencyPolicy>)
        });
        app.singleton(async |_app| Ok(crate::exchange::ExchangeService));
        app.singleton_as(async |_app| {
            Ok(std::sync::Arc::new(crate::exchange::ExchangeService)
                as std::sync::Arc<dyn crate::exchange::ExchangeConverter>)
        });
        app.singleton(async |_app| Ok(crate::repository::WalletRepository));
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::repository::WalletRepository>().await?
                as std::sync::Arc<dyn crate::repository::WalletModelRepository>)
        });
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::repository::WalletRepository>().await?
                as std::sync::Arc<dyn crate::repository::WalletBalanceRepository>)
        });
        app.singleton_as(async |_| {
            Ok(
                std::sync::Arc::new(crate::projector::DefaultWalletBatchProjector)
                    as std::sync::Arc<dyn crate::projector::WalletBatchProjector>,
            )
        });
        app.singleton_as(async |_app| {
            Ok(std::sync::Arc::new(crate::clock::SystemClock)
                as std::sync::Arc<dyn crate::clock::ClockService>)
        });
        app.bind(async |_app| Ok(crate::cast::CastService));
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::cast::CastService>().await?
                as std::sync::Arc<dyn crate::cast::WalletCast>)
        });
        app.singleton(async |_app| Ok(crate::identifier::IdentifierSequence::default()));
        app.singleton_as(async |app| {
            Ok(
                std::sync::Arc::new(crate::identifier::IdentifierFactory::new(
                    app.resolve::<dyn crate::clock::ClockService>().await?,
                    app.resolve::<crate::identifier::IdentifierSequence>()
                        .await?,
                ))
                    as std::sync::Arc<dyn crate::identifier::IdentifierFactoryService>,
            )
        });
        app.singleton(async |app| {
            Ok(crate::atomic::AtomicService::new(
                app.resolve::<dyn crate::cast::WalletCast>().await?,
                app.resolve::<crate::lock::LockService>().await?,
                app.resolve::<crate::database::DatabaseService>().await?,
            )
            .with_state(
                app.resolve::<dyn crate::balance_state::BalanceState>()
                    .await?,
                app.resolve::<crate::bookkeeper::BookkeeperService>()
                    .await?,
            ))
        });
        app.singleton(async |_app| Ok(crate::api::TransactionQueryHandler));
        app.singleton(async |_app| Ok(crate::api::TransferQueryHandler));
        app.instance(crate::config::WalletMathConfig::default());
        app.bind(async |app| {
            let configuration = app.resolve::<crate::config::WalletMathConfig>().await?;
            Ok(MathService::new(configuration.scale))
        });
        app.singleton_as(async |app| {
            Ok(app.resolve::<MathService>().await?
                as std::sync::Arc<dyn crate::math::MathOperations>)
        });
        app.bind(async |_app| Ok(FormatterService::new()));
        app.singleton_as(async |app| {
            Ok(app.resolve::<FormatterService>().await?
                as std::sync::Arc<dyn crate::formatter::FormatterOperations>)
        });
        app.bind(async |_app| Ok(JsonService::new()));
        app.singleton_as(async |app| {
            Ok(app.resolve::<JsonService>().await?
                as std::sync::Arc<dyn crate::json::JsonOperations>)
        });
        app.singleton(async |app| {
            let configuration = app.resolve::<crate::config::WalletPurchaseConfig>().await?;
            Ok(
                WalletConfigure::new_with_purchase_configuration((*configuration).clone())
                    .with_creating_configuration(
                        (*app.resolve::<crate::config::WalletCreatingConfig>().await?).clone(),
                    ),
            )
        });
        app.instance(crate::config::WalletDatabaseConfig::default());
        app.singleton_as(async |_| {
            Ok(std::sync::Arc::new(crate::records::BaseWalletRecordFactory)
                as std::sync::Arc<dyn crate::records::WalletRecordFactory>)
        });
        app.singleton_as(async |_| {
            Ok(
                std::sync::Arc::new(crate::records::BaseTransactionRecordFactory)
                    as std::sync::Arc<dyn crate::records::TransactionRecordFactory>,
            )
        });
        app.singleton_as(async |_| {
            Ok(
                std::sync::Arc::new(crate::records::BaseTransferRecordFactory)
                    as std::sync::Arc<dyn crate::records::TransferRecordFactory>,
            )
        });
        app.singleton(async |app| {
            Ok(crate::records::ConfiguredRecordFactories::new(
                app.resolve::<dyn crate::records::WalletRecordFactory>()
                    .await?,
                app.resolve::<dyn crate::records::TransactionRecordFactory>()
                    .await?,
                app.resolve::<dyn crate::records::TransferRecordFactory>()
                    .await?,
            ))
        });
        app.singleton(async |app| {
            let configuration = app.resolve::<crate::config::WalletDatabaseConfig>().await?;
            let connection = match configuration.connection.as_deref() {
                Some(name) => laravel::db::connection(name)?,
                None => laravel::db::default_connection()?,
            };
            Ok(crate::database::ConnectionService::new(connection))
        });
        app.singleton(async |app| {
            Ok(crate::database::DatabaseService::new(
                app.resolve::<crate::database::ConnectionService>().await?,
            ))
        });
        app.singleton(async |app| {
            let math = app.resolve::<dyn crate::math::MathOperations>().await?;
            let config = app.resolve::<crate::config::WalletStorageConfig>().await?;
            Ok(crate::storage::StorageService::new(
                math,
                app.resolve::<laravel::cache::CacheManager>()
                    .await?
                    .store(&config.store)?,
                config.ttl,
            ))
        });
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::storage::StorageService>().await?
                as std::sync::Arc<dyn crate::storage::StorageOperations>)
        });
        app.singleton(async |app| {
            Ok(crate::storage::StorageServiceLockDecorator::new(
                app.resolve::<dyn crate::storage::StorageOperations>()
                    .await?,
                app.resolve::<crate::lock::LockService>().await?,
                app.resolve::<dyn crate::math::MathOperations>().await?,
            )
            .with_state(
                app.resolve::<dyn crate::balance_state::BalanceState>()
                    .await?,
            ))
        });
        app.singleton(async |app| {
            let connection = app.resolve::<crate::database::ConnectionService>().await?;
            let config = app.resolve::<crate::config::WalletLockConfig>().await?;
            Ok(crate::lock::LockService::new(
                connection,
                app.resolve::<laravel::cache::CacheManager>()
                    .await?
                    .store(&config.store)?,
                config.ttl,
            ))
        });
        app.singleton(async |app| {
            Ok(crate::wallet::WalletService::new(
                app.resolve::<dyn crate::math::MathOperations>().await?,
                app.resolve::<dyn crate::identifier::IdentifierFactoryService>()
                    .await?,
                app.resolve::<dyn crate::clock::ClockService>().await?,
                app.resolve::<crate::database::DatabaseService>().await?,
                app.resolve::<crate::regulator::RegulatorService>().await?,
                app.config()
                    .section::<crate::config::WalletDefaults>()
                    .clone(),
            )
            .with_creating_configuration(
                app.resolve::<crate::config::WalletCreatingConfig>().await?,
            )
            .with_translator(app.resolve::<dyn crate::translation::Translator>().await?)
            .with_model_repository(
                app.resolve::<dyn crate::repository::WalletModelRepository>()
                    .await?,
            )
            .with_preparation(
                app.resolve::<dyn crate::preparation::WalletPreparation>()
                    .await?,
            )
            .with_consistency(
                app.resolve::<dyn crate::preparation::ConsistencyPolicy>()
                    .await?,
            ))
        });
        app.singleton(async |app| {
            let regulator = crate::regulator::RegulatorService::new(
                app.resolve::<dyn crate::math::MathOperations>().await?,
                app.resolve::<crate::bookkeeper::BookkeeperService>()
                    .await?,
            )
            .with_scratch(
                app.resolve::<dyn crate::regulator::scratch::RegulatorScratch>()
                    .await?,
            );
            app.resolve::<crate::database::DatabaseService>()
                .await?
                .on_beginning(regulator.begin_callback());
            Ok(regulator)
        });
        app.singleton(async |_| Ok(crate::regulator::scratch::DefaultRegulatorScratch));
        app.singleton_as(async |app| {
            Ok(app
                .resolve::<crate::regulator::scratch::DefaultRegulatorScratch>()
                .await?
                as std::sync::Arc<dyn crate::regulator::scratch::RegulatorScratch>)
        });
        app.singleton(async |app| {
            Ok(crate::bookkeeper::BookkeeperService::new(
                app.resolve::<crate::storage::StorageServiceLockDecorator>()
                    .await?,
                app.resolve::<crate::lock::LockService>().await?,
            ))
        });
        app.singleton(async |_| Ok(crate::models::PayableModelRegistry::default()));
        app.singleton_as(async |app| {
            Ok(app.resolve::<crate::models::PayableModelRegistry>().await?
                as std::sync::Arc<dyn crate::models::PayableModelResolver>)
        });
        app.bind(async |app| {
            Ok(crate::cart::Cart::new(
                app.resolve::<dyn crate::cast::WalletCast>().await?,
                app.resolve::<dyn crate::math::MathOperations>().await?,
            ))
        });
        app.bind(async |_app| Ok(crate::models::Transaction::default()));
        app.bind(async |_app| Ok(crate::models::Transfer::default()));
        app.instance(crate::config::WalletPurchaseConfig::default());
        app.bind(async |app| {
            let configuration = app.resolve::<crate::config::WalletPurchaseConfig>().await?;
            Ok(crate::models::Purchase::new((*configuration).clone()))
        });
        app.bind(async |_app| Ok(crate::models::Wallet::default()));
    }
}
