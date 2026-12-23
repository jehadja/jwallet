//! UNREGISTERED source draft: native configured-model identity, no PHP classname
//! literals or comparator normalization. No execution or diagnostic feature credit.
use crate::support::{
    buyers::BuyerFactory,
    items::ItemFactory,
    models::{TestTransaction, TestTransfer, TestWallet},
};
use jwallet::{ErrorKind, ErrorOrigin, payment::PaymentService};

#[laravel::test(app=crate::support::create_app)]
async fn missing_refund_diagnostic_uses_configured_native_transfer_model(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let purchased = ItemFactory::create("purchased", 59, 1).await.unwrap();
    let absent = ItemFactory::create("not purchased", 10, 1).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let transfer = payment.pay(&buyer, &purchased, false).await.unwrap();
    // Actual configured projections on persisted business results, not class labels
    // inferred from the comparison's expected operand or a phantom record make().
    assert!(transfer.record::<TestTransfer>().is_some());
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .unwrap()
            .record::<TestTransaction>()
            .is_some()
    );
    assert!(
        buyer
            .wallet()
            .await
            .unwrap()
            .record::<TestWallet>()
            .is_some()
    );
    let before = buyer.balance_int().await.unwrap();
    let error = payment
        .refund(&buyer, &absent, false, false)
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.origin(), error.code()),
        (ErrorKind::ModelNotFound, ErrorOrigin::Package, "2048")
    );
    assert_eq!(
        error.message(),
        format!(
            "No query results for model [{}]",
            std::any::type_name::<TestTransfer>()
        )
    );
    assert!(error.previous().is_none());
    assert_eq!(buyer.balance_int().await.unwrap(), before);
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table()
        ))
        .count()
        .await
        .unwrap(),
        3
    );
}

// PROPOSED descriptor API spelling below; align with Root's eventual API before
// registering. Absence of these APIs is a setup prerequisite, never behavioral red.
struct AliasedTransferFactory;
impl jwallet::records::TransferRecordFactory for AliasedTransferFactory {
    fn route(&self) -> jwallet::records::RecordRoute {
        jwallet::records::RecordRoute::default().with_model_identity(
            jwallet::records::ModelIdentity::of::<TestTransfer>()
                .with_morph_alias("merchant-return-transfer"),
        )
    }
    fn make(
        &self,
        state: std::sync::Arc<jwallet::records::TransferRecordState>,
    ) -> Result<std::sync::Arc<dyn jwallet::records::TransferRecord>, jwallet::Error> {
        Ok(std::sync::Arc::new(TestTransfer::from_state(state)))
    }
}
#[laravel::test(app=crate::support::create_app)]
async fn explicit_model_alias_controls_diagnostic_but_typeid_matches_actual_projection(
    _app: laravel::Application,
) {
    let factories = laravel::resolve::<jwallet::records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    factories.set_transfer_factory(std::sync::Arc::new(AliasedTransferFactory));
    let buyer = BuyerFactory::create().await.unwrap();
    let purchased = ItemFactory::create("actual aliased model", 59, 1)
        .await
        .unwrap();
    let absent = ItemFactory::create("unpaid product", 10, 1).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let transfer = payment.pay(&buyer, &purchased, false).await.unwrap();
    let record = transfer
        .record::<TestTransfer>()
        .expect("actual typed SQL projection");
    let route = factories.transfer_factory().route();
    let identity = route
        .model_identity
        .as_ref()
        .expect("explicit factory descriptor");
    assert_eq!(identity.type_id(), std::any::Any::type_id(record));
    assert_eq!(identity.rust_name(), std::any::type_name::<TestTransfer>());
    assert_eq!(identity.morph_alias(), Some("merchant-return-transfer"));
    let error = payment
        .refund(&buyer, &absent, false, false)
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.origin(), error.code()),
        (ErrorKind::ModelNotFound, ErrorOrigin::Package, "2048")
    );
    assert_eq!(
        error.message(),
        "No query results for model [merchant-return-transfer]"
    );
    assert!(error.previous().is_none());
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table()
        ))
        .count()
        .await
        .unwrap(),
        3
    );
}
