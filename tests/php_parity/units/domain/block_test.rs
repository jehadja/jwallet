// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/BlockTest.php.

use jwallet::transfer::{Extra, TransferExtra, TransferLegInput, TransferOption};
use serde_json::json;

#[laravel::test(app=crate::support::create_app)]
async fn test_block_transfer(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BlockTest::test_block_transfer",
    )
    .await
    .unwrap();
    let buyer1 = fixtures.buyer().await.unwrap();
    let buyer2 = fixtures.buyer().await.unwrap();
    let uuid_factory = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap();
    let idempotent = uuid_factory.generate().unwrap();
    let transfer = buyer1
        .force_transfer_with_extra(
            &buyer2,
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"type":"block","idempotent":idempotent})),
                    confirmed: false,
                    uuid: None,
                })),
                withdraw: Some(TransferLegInput::Metadata(json!({"idempotent":idempotent}))),
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(buyer1.balance_int().await.unwrap(), -500);
    assert_eq!(buyer2.balance_int().await.unwrap(), 0);
    assert!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from relation")
            .is_same(Some(&buyer1.wallet().await.unwrap()))
    );
    assert!(
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to relation")
            .is_same(Some(&buyer2.wallet().await.unwrap()))
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .amount_int(),
        -500
    );
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .confirmed()
    );
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .amount_int(),
        500
    );
    assert!(
        !transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .confirmed()
    );
    let transaction = buyer2
        .wallet()
        .await
        .unwrap()
        .wallet_transactions()
        .await
        .unwrap()
        .where_meta_text("type", "block")
        .where_confirmed(false)
        .first()
        .await
        .unwrap();
    assert!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .is_same(transaction.as_deref())
    );
    assert!(
        buyer2
            .wallet()
            .await
            .unwrap()
            .confirm(
                transaction
                    .as_deref()
                    .expect("source typed Transaction argument")
            )
            .await
            .unwrap()
    );
    fixtures.finish().unwrap();
}
