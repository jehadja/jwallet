//! Loaded model relations survive actual transfer-as-ledger-metadata use.
use crate::support::users::UserFactory;
use jwallet::{
    models::WalletTarget, state::WalletKey, transfer::TransferExtra, wallet::WalletService,
};
use laravel::db;

fn id(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual SQL integer key"),
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn loaded_transfer_relations_are_retained_in_actual_next_ledger_metadata(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let user_meta = serde_json::json!({"literal":"001","amount":"0003.00","null":null,"nested":{"uuid":"opaque-user-value","created_at":"keep-me"}});
    let transfer = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            Some(TransferExtra::Metadata(user_meta.clone())),
        )
        .await
        .unwrap();
    let deposit = transfer.deposit().await.unwrap().unwrap();
    let withdraw = transfer.withdraw().await.unwrap().unwrap();
    let from = transfer.from_wallet().await.unwrap().unwrap();
    let to = transfer.to_wallet().await.unwrap().unwrap();
    let meta = transfer.to_array().await.unwrap();
    for name in ["created_at", "updated_at"] {
        let date = meta[name]
            .as_str()
            .expect("typed model date becomes JSON text");
        assert!(
            date.ends_with('Z'),
            "model dates use standard UTC JSON: {date}"
        );
        assert!(
            !date.contains('['),
            "zone display annotations are not JSON dates"
        );
    }
    assert_eq!(meta["deposit"]["id"], id(deposit.key()));
    assert_eq!(meta["withdraw"]["id"], id(withdraw.key()));
    assert_eq!(meta["from"]["id"], id(from.key()));
    assert_eq!(meta["to"]["id"], id(to.key()));
    assert_eq!(meta["deposit"]["amount"], deposit.amount());
    assert_eq!(meta["withdraw"]["amount"], withdraw.amount());
    assert_eq!(meta["deposit"]["confirmed"], true);
    assert_eq!(meta["deposit"]["meta"], user_meta);
    assert_eq!(
        meta["from"]["balance"],
        match from.record_state().unwrap().attribute("balance").unwrap() {
            jwallet::records::AttributeValue::Text(value) => value,
            value => panic!("actual exact balance text {value:?}"),
        }
    );
    assert_eq!(
        meta["to"]["balance"],
        match to.record_state().unwrap().attribute("balance").unwrap() {
            jwallet::records::AttributeValue::Text(value) => value,
            value => panic!("actual exact balance text {value:?}"),
        }
    );
    // Serializing must preserve arbitrary nested user data without interpreting its keys.
    assert_eq!(meta["deposit"]["meta"]["nested"]["created_at"], "keep-me");
    let followup = service
        .transfer(
            WalletTarget::Holder(&second),
            WalletTarget::Holder(&first),
            10,
            Some(TransferExtra::Metadata(meta.clone())),
        )
        .await
        .unwrap();
    let leg = followup.deposit().await.unwrap().unwrap();
    #[derive(db::FromRow)]
    struct Stored {
        meta: Option<serde_json::Value>,
    }
    let stored = db::table(jwallet::persistence::physical(
        &jwallet::persistence::transaction_table(),
    ))
    .filter(db::col("id").eq(id(leg.key())))
    .first::<Stored>()
    .await
    .unwrap()
    .unwrap();
    assert_eq!(stored.meta, Some(meta));
}

#[laravel::test(app=crate::support::create_app)]
async fn serializing_unloaded_relations_does_not_load_them(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let transfer = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            None,
        )
        .await
        .unwrap();
    let loaded = jwallet::persistence::transfer_by_id(transfer.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    let meta = loaded.to_array().await.unwrap();
    for relation in ["from", "to", "deposit", "withdraw"] {
        assert!(!loaded.relation_loaded(relation));
        assert!(meta.get(relation).is_none());
    }
    let deposit = loaded.deposit().await.unwrap().unwrap();
    let partial = loaded.to_array().await.unwrap();
    assert_eq!(partial["deposit"]["id"], id(deposit.key()));
    for relation in ["from", "to", "withdraw"] {
        assert!(partial.get(relation).is_none());
    }
}

// Source Wallet.balance is an accessor during toArray, not a raw attribute copy.
#[laravel::test(app=crate::support::create_app)]
async fn transfer_metadata_reads_pending_related_wallet_balances_before_outer_commit(
    _app: laravel::Application,
) {
    use crate::support::users::UserFactory;
    use jwallet::{database::DatabaseService, models::WalletTarget, wallet::WalletService};
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let receiver = second.wallet().await.unwrap();
    receiver.save_or_fail().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            let transfer = service
                .transfer(
                    WalletTarget::Holder(&first),
                    WalletTarget::Holder(&second),
                    30,
                    None,
                )
                .await?;
            let from = transfer
                .from_wallet()
                .await?
                .expect("actual source cached from");
            let to = transfer
                .to_wallet()
                .await?
                .expect("actual source cached to");
            // Readiness: actual pending balances are visible before serialization.
            assert_eq!(from.balance().await?, "70");
            assert_eq!(to.balance().await?, "30");
            let metadata = transfer.to_array().await?;
            assert_eq!(metadata["from"]["balance"], "70");
            assert_eq!(metadata["to"]["balance"], "30");
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(first.wallet().await.unwrap().balance().await.unwrap(), "70");
    assert_eq!(
        second.wallet().await.unwrap().balance().await.unwrap(),
        "30"
    );
}
