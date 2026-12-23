//! Checked PHP identity compatibility over actual native records; SDK is(&Self)
//! cannot compare distinct model types and aliases None to default connection.
use super::user_multi::UserMulti;
use jwallet::{models::PayableModel, state::WalletKey};
#[derive(Debug, PartialEq, Eq)]
struct Identity {
    key: Option<WalletKey>,
    table: &'static str,
    connection: Option<String>,
}
fn location<M: laravel::model::Model>(record: &M) -> (&'static str, Option<String>) {
    let table = M::META
        .table
        .strip_prefix("tests")
        .expect("explicit source test table prefix");
    let connection = record
        .__connection()
        .name()
        .or(M::META.connection)
        .map(|name| {
            if name == "sqlite" {
                "testing".to_owned()
            } else {
                name.to_owned()
            }
        });
    (table, connection)
}
fn native<M: laravel::model::Model<Key = u64>>(record: &M) -> Identity {
    let (table, connection) = location(record);
    let key = i64::try_from(*M::META.key.get(record))
        .expect("native source fixture key in PHP integer domain");
    Identity {
        key: Some(WalletKey::Integer(key)),
        table,
        connection,
    }
}
fn checked_identity(model: &dyn PayableModel) -> Identity {
    if let Some(value) = model.as_any().downcast_ref::<super::buyers::Buyer>() {
        return native(&value.record);
    }
    if let Some(value) = model.as_any().downcast_ref::<super::users::User>() {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::user_dynamic::UserDynamic>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::user_float::UserFloat>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::user_confirm::UserConfirm>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::user_multi::UserMulti>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::user_cashier::UserCashier>()
    {
        return native(&value.record);
    }
    if let Some(value) = model.as_any().downcast_ref::<super::items::ItemMeta>() {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemDiscount>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemTax>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemDiscountTax>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemMinTax>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemMaxTax>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemMerchantFeeDeductible>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemWallet>()
    {
        return native(&value.record);
    }
    if let Some(value) = model
        .as_any()
        .downcast_ref::<super::item_policies::ItemMultiPrice>()
    {
        return native(&value.record);
    }
    if let Some(value) = model.as_any().downcast_ref::<super::items::Item>() {
        return value.record.as_ref().map(native).unwrap_or(Identity {
            key: None,
            table: "items",
            connection: None,
        });
    }
    if let Some(value) = model.as_any().downcast_ref::<super::managers::Manager>() {
        let (table, connection) = location(&value.record);
        return Identity {
            key: Some(WalletKey::Integer(value.key())),
            table,
            connection,
        };
    }
    panic!("unsupported actual native model capability in checked PHP identity adapter")
}
pub(super) fn user_multi_is(model: &UserMulti, other: Option<&dyn PayableModel>) -> bool {
    let Some(other) = other else {
        return false;
    };
    checked_identity(model) == checked_identity(other)
}
#[cfg(test)]
mod checks {
    use super::*;
    use crate::support::{
        buyers::{Buyer, BuyerFactory, BuyerRecord},
        items::ItemFactory,
        user_multi::UserMultiFactory,
    };
    #[laravel::test(app=crate::support::create_app)]
    async fn cross_class_native_identity_uses_real_key_table_and_nullable_argument(
        _app: laravel::Application,
    ) {
        let multi = UserMultiFactory::create().await.unwrap();
        let buyer = Buyer::from_record(
            BuyerRecord::find(multi.key() as u64)
                .await
                .unwrap()
                .unwrap(),
        );
        assert!(multi.is_same_payable(Some(&buyer)));
        let different = BuyerFactory::create().await.unwrap();
        assert!(!multi.is_same_payable(Some(&different)));
        let item = ItemFactory::create("different-table.example", 10, 1)
            .await
            .unwrap();
        assert_eq!(item.record.as_ref().unwrap().id, multi.key() as u64);
        assert!(!multi.is_same_payable(Some(&item)));
        assert!(!multi.is_same_payable(None));
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn strict_configured_connection_does_not_apply_sdk_default_alias(
        _app: laravel::Application,
    ) {
        let multi = UserMultiFactory::create().await.unwrap();
        let mut native = multi.record.clone();
        // The SDK's public metadata marks unknown/default connection as None.
        native.__connection = Default::default();
        assert!(
            multi.record.is(&native),
            "SDK deliberately aliases unknown to named default"
        );
        let deserialized = UserMulti::from_record(native);
        assert!(
            !multi.is_same_payable(Some(&deserialized)),
            "source configured None remains distinct"
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn manager_identity_uses_observed_public_key_not_stored_uuid(_app: laravel::Application) {
        let manager = crate::support::managers::ManagerFactory::create()
            .await
            .unwrap();
        let identity = checked_identity(&manager);
        assert_eq!(identity.key, Some(WalletKey::Integer(manager.key())));
        assert_eq!(identity.table, "managers");
        assert!(manager.record.id.contains('-'));
    }
}
