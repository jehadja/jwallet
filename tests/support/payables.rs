//! Real native-record polymorphic hydration in the host application.

#[cfg(test)]
use jwallet::models::WalletOwner;
use jwallet::models::{PayableModel, PayableModelResolver};
use jwallet::state::WalletKey;
use std::sync::Arc;

pub struct NativePayableResolver;

#[async_trait::async_trait]
impl PayableModelResolver for NativePayableResolver {
    async fn load(
        &self,
        kind: &str,
        key: &WalletKey,
    ) -> Result<Option<Arc<dyn PayableModel>>, jwallet::Error> {
        let WalletKey::Integer(key) = key else {
            return Err(jwallet::Error::runtime(
                "unsupported native fixture key type",
            ));
        };
        if kind == "Bavix\\Wallet\\Test\\Infra\\Models\\Manager" {
            return super::managers::Manager::find(*key)
                .await
                .map_err(jwallet::Error::infrastructure)
                .map(|found| found.map(|actual| Arc::new(actual) as Arc<dyn PayableModel>));
        }
        let native_user_kind = matches!(
            kind,
            "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\User"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\UserDynamic"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\UserFloat"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\UserConfirm"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\UserCashier"
        );
        let native_product_kind = matches!(
            kind,
            "Bavix\\Wallet\\Test\\Infra\\Models\\Item"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemTax"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMinTax"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMaxTax"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMerchantFeeDeductible"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemWallet"
                | "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMultiPrice"
        );
        if *key < 0 && (native_user_kind || native_product_kind) {
            let table = if native_product_kind {
                "testsitems"
            } else {
                "testsusers"
            };
            let found = laravel::db::table(table)
                .filter(laravel::db::col("id").eq(*key))
                .count()
                .await
                .map_err(jwallet::Error::infrastructure)?;
            return if found == 0 {
                Ok(None)
            } else {
                Err(jwallet::Error::runtime(
                    "actual negative native fixture ID cannot hydrate into the current u64 auto-ID adapter",
                ))
            };
        }
        let key = u64::try_from(*key)
            .map_err(|_| jwallet::Error::runtime("unsupported native fixture key range"))?;
        macro_rules! load {
            ($record:ty,$model:ty) => {
                Ok(<$record>::find(key)
                    .await
                    .map_err(jwallet::Error::infrastructure)?
                    .map(|record| Arc::new(<$model>::from_record(record)) as Arc<dyn PayableModel>))
            };
        }
        match kind {
            "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer" => {
                load!(super::buyers::BuyerRecord, super::buyers::Buyer)
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\User" => {
                load!(super::users::UserRecord, super::users::User)
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserDynamic" => load!(
                super::user_dynamic::UserDynamicRecord,
                super::user_dynamic::UserDynamic
            ),
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserFloat" => load!(
                super::user_float::UserFloatRecord,
                super::user_float::UserFloat
            ),
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserConfirm" => load!(
                super::user_confirm::UserConfirmRecord,
                super::user_confirm::UserConfirm
            ),
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti" => load!(
                super::user_multi::UserMultiRecord,
                super::user_multi::UserMulti
            ),
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserCashier" => load!(
                super::user_cashier::UserCashierRecord,
                super::user_cashier::UserCashier
            ),
            "Bavix\\Wallet\\Test\\Infra\\Models\\Item" => {
                load!(super::items::ItemRecord, super::items::Item)
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta" => {
                load!(super::items::ItemMetaRecord, super::items::ItemMeta)
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount" => {
                load!(
                    super::item_policies::ItemDiscountRecord,
                    super::item_policies::ItemDiscount
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemTax" => {
                load!(
                    super::item_policies::ItemTaxRecord,
                    super::item_policies::ItemTax
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax" => {
                load!(
                    super::item_policies::ItemDiscountTaxRecord,
                    super::item_policies::ItemDiscountTax
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMinTax" => {
                load!(
                    super::item_policies::ItemMinTaxRecord,
                    super::item_policies::ItemMinTax
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMaxTax" => {
                load!(
                    super::item_policies::ItemMaxTaxRecord,
                    super::item_policies::ItemMaxTax
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMerchantFeeDeductible" => {
                load!(
                    super::item_policies::ItemMerchantFeeDeductibleRecord,
                    super::item_policies::ItemMerchantFeeDeductible
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemWallet" => {
                load!(
                    super::item_policies::ItemWalletRecord,
                    super::item_policies::ItemWallet
                )
            }
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMultiPrice" => {
                load!(
                    super::item_policies::ItemMultiPriceRecord,
                    super::item_policies::ItemMultiPrice
                )
            }
            _ => Err(jwallet::Error::runtime(format!(
                "unsupported native fixture kind: {kind}"
            ))),
        }
    }
}

#[cfg(test)]
mod support_checks {
    use super::*;
    use crate::support::user_confirm::{UserConfirm, UserConfirmFactory};

    #[laravel::test(app = crate::support::create_app)]
    async fn resolves_actual_native_user_confirm_and_retains_identity(_app: laravel::Application) {
        let original = UserConfirmFactory::create().await.unwrap();
        let resolver = laravel::resolve::<dyn PayableModelResolver>()
            .await
            .unwrap();
        let original_holder = jwallet::models::WalletOwner::holder_ref(&original);
        let loaded = resolver
            .load(
                &original_holder.kind,
                original_holder
                    .key
                    .as_ref()
                    .expect("persisted native holder key"),
            )
            .await
            .unwrap()
            .unwrap();
        let typed = loaded
            .as_ref()
            .as_any()
            .downcast_ref::<UserConfirm>()
            .expect("actual concrete native fixture");
        assert_eq!(typed.key(), original.key());
        assert_eq!(typed.record.email, original.record.email);
        assert!(!jwallet::models::WalletOwner::holder_ref(typed).same_instance(original_holder));
        assert!(
            resolver
                .load(&original_holder.kind, &WalletKey::Integer(99999))
                .await
                .unwrap()
                .is_none()
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn negative_keys_query_real_rows_and_keep_representation_or_query_errors(
        _app: laravel::Application,
    ) {
        crate::support::buyers::BuyerFactory::create()
            .await
            .unwrap();
        let resolver = NativePayableResolver;
        let kind = "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer";
        assert!(
            resolver
                .load(kind, &WalletKey::Integer(-1))
                .await
                .unwrap()
                .is_none()
        );
        laravel::db::query!("INSERT INTO testsusers(id,name,email,created_at,updated_at) VALUES(-1,'negative real row','negative@example.test',NULL,NULL)").statement().await.unwrap();
        let found_but_unrepresentable = resolver
            .load(kind, &WalletKey::Integer(-1))
            .await
            .err()
            .expect("actual found negative row is unrepresentable");
        assert_eq!(
            found_but_unrepresentable.kind(),
            jwallet::ErrorKind::Runtime
        );
        assert_eq!(laravel::db::table("testsusers").count().await.unwrap(), 2);
        laravel::db::query!("DROP TABLE testsusers")
            .statement()
            .await
            .unwrap();
        let query_error = resolver
            .load(kind, &WalletKey::Integer(-1))
            .await
            .err()
            .expect("actual query failure propagates");
        assert_eq!(query_error.kind(), jwallet::ErrorKind::External);
        assert!(std::error::Error::source(&query_error).is_some());
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn manager_resolver_uses_actual_id_lookup_without_rowid_repair(
        _app: laravel::Application,
    ) {
        let manager = crate::support::managers::ManagerFactory::create()
            .await
            .unwrap();
        let resolver = NativePayableResolver;
        let holder = manager.holder_ref();
        assert!(
            resolver
                .load(&holder.kind, holder.key.as_ref().unwrap())
                .await
                .unwrap()
                .is_none()
        );
    }
    macro_rules! product_hydration {
        ($test:ident,$module:ident,$factory:ident,$model:ident,$record_id:expr) => {
            #[laravel::test(app=crate::support::create_app)]
            async fn $test(_app: laravel::Application) {
                let original =
                    crate::support::$module::$factory::create("native-hydrated.example", 233, 11)
                        .await
                        .unwrap();
                let holder = original.holder_ref();
                let loaded = NativePayableResolver
                    .load(&holder.kind, holder.key.as_ref().unwrap())
                    .await
                    .unwrap()
                    .unwrap();
                let concrete = loaded
                    .as_ref()
                    .as_any()
                    .downcast_ref::<crate::support::$module::$model>()
                    .expect("actual concrete native product type");
                assert_eq!(($record_id)(concrete), ($record_id)(&original));
                assert_eq!(concrete.holder_ref().key, holder.key);
                assert!(!concrete.holder_ref().same_instance(holder));
            }
        };
    }
    product_hydration!(
        item_hydrates_actual_native_product,
        items,
        ItemFactory,
        Item,
        |v: &crate::support::items::Item| v.record.as_ref().unwrap().id
    );
    product_hydration!(
        metadata_item_hydrates_actual_native_product,
        items,
        ItemMetaFactory,
        ItemMeta,
        |v: &crate::support::items::ItemMeta| v.record.id
    );
    product_hydration!(
        discount_tax_hydrates_actual_native_product,
        item_policies,
        ItemDiscountTaxFactory,
        ItemDiscountTax,
        |v: &crate::support::item_policies::ItemDiscountTax| v.record.id
    );
}
