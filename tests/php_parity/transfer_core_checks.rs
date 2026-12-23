//! Real SQL transfer contracts: both ledger legs, linkage and financial atomicity.
use crate::support::users::UserFactory;
use jwallet::{
    ErrorKind,
    config::WalletTables,
    models::{Transfer, WalletTarget},
    state::WalletKey,
    transfer::{Extra, TransferExtra, TransferLegInput, TransferOption, TransferStatus},
    wallet::WalletService,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn key(value: Option<WalletKey>) -> i64 {
    match value {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("expected the actual integer SQL key, got {other:?}"),
    }
}

async fn assert_pair(transfer: &Transfer, from: i64, to: i64, amount: &str) {
    let deposit = transfer
        .deposit()
        .await
        .unwrap()
        .expect("actual deposit relation");
    let withdraw = transfer
        .withdraw()
        .await
        .unwrap()
        .expect("actual withdrawal relation");
    assert_ne!(deposit.key(), withdraw.key());
    assert_eq!(deposit.amount(), amount);
    assert_eq!(
        withdraw.amount(),
        if amount == "0" {
            "0".into()
        } else {
            format!("-{amount}")
        }
    );
    assert_eq!(deposit.wallet_key(), Some(WalletKey::Integer(to)));
    assert_eq!(withdraw.wallet_key(), Some(WalletKey::Integer(from)));
    assert_eq!(transfer.from_key(), Some(WalletKey::Integer(from)));
    assert_eq!(transfer.to_key(), Some(WalletKey::Integer(to)));
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    // Keep the actual UUID bound as a value on all drivers. PostgreSQL
    // requires a UUID operand for equality with its native UUID column.
    let uuid =
        if laravel::db::default_connection().unwrap().driver() == laravel::db::Driver::Postgres {
            let mut value = laravel::db::Raw::__template();
            value.__sql("CAST(");
            value.__value(transfer.uuid());
            value.__sql(" AS UUID)");
            laravel::db::expr(value)
        } else {
            laravel::db::expr(transfer.uuid())
        };
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .filter(laravel::db::col("id").eq(key(transfer.key())))
            .filter(laravel::db::col("deposit_id").eq(key(deposit.key())))
            .filter(laravel::db::col("withdraw_id").eq(key(withdraw.key())))
            .filter(laravel::db::col("from_id").eq(from))
            .filter(laravel::db::col("to_id").eq(to))
            .filter(laravel::db::col("uuid").eq(uuid))
            .filter(laravel::db::col("status").eq("transfer"))
            .count()
            .await
            .unwrap(),
        1
    );
    for transaction in [&deposit, &withdraw] {
        assert_eq!(
            laravel::db::table(tables.physical(&tables.transaction))
                .filter(laravel::db::col("id").eq(key(transaction.key())))
                .filter(laravel::db::col("wallet_id").eq(key(transaction.wallet_key())))
                .filter(laravel::db::col("amount").eq(transaction.amount()))
                .filter(laravel::db::col("confirmed").eq(transaction.confirmed()))
                .count()
                .await
                .unwrap(),
            1
        );
    }
}

fn options(deposit_confirmed: bool, withdraw_confirmed: bool, uuid: &str) -> TransferExtra {
    TransferExtra::Options(Box::new(Extra {
        deposit: Some(TransferLegInput::Option(TransferOption {
            meta: Some(serde_json::json!({"leg":"deposit"})),
            confirmed: deposit_confirmed,
            uuid: None,
        })),
        withdraw: Some(TransferLegInput::Option(TransferOption {
            meta: Some(serde_json::json!({"leg":"withdraw"})),
            confirmed: withdraw_confirmed,
            uuid: None,
        })),
        uuid: Some(uuid.into()),
        extra: Some(serde_json::json!({"transfer":"retained-extra"})),
    }))
}

#[laravel::test(app = crate::support::create_app)]
async fn funded_sql_wallets_are_ready_before_transfer(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    second.deposit(20).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 100);
    assert_eq!(second.balance_int().await.unwrap(), 20);
    assert_ne!(
        first.wallet().await.unwrap().key(),
        second.wallet().await.unwrap().key()
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn normal_transfer_persists_both_legs_and_copies_plain_metadata(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let metadata = serde_json::json!({"reference":"order-7", "literal":"001"});
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let transfer = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            Some(TransferExtra::Metadata(metadata.clone())),
        )
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 70);
    assert_eq!(second.balance_int().await.unwrap(), 30);
    assert_pair(
        &transfer,
        key(first.wallet().await.unwrap().key()),
        key(second.wallet().await.unwrap().key()),
        "30",
    )
    .await;
    let deposit = transfer.deposit().await.unwrap().unwrap();
    let withdraw = transfer.withdraw().await.unwrap().unwrap();
    assert!(deposit.confirmed());
    assert!(withdraw.confirmed());
    assert_eq!(deposit.meta(), Some(metadata.clone()));
    assert_eq!(withdraw.meta(), Some(metadata));
    assert_eq!(transfer.extra(), None);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn self_transfer_retains_both_legs_without_changing_balance(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let transfer = user.transfer(&user, 40).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 100);
    let wallet = key(user.wallet().await.unwrap().key());
    assert_pair(&transfer, wallet, wallet, "40").await;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn safe_transfer_absorbs_domain_rejection_without_creating_legs(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    assert!(first.safe_transfer(&second, 10).await.unwrap().is_none());
    first.deposit(5).await.unwrap();
    assert!(first.safe_transfer(&second, 6).await.unwrap().is_none());
    assert_eq!(first.balance_int().await.unwrap(), 5);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn forced_transfer_allows_overdraft(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let transfer = first.force_transfer(&second, 40).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), -40);
    assert_eq!(second.balance_int().await.unwrap(), 40);
    assert_pair(
        &transfer,
        key(first.wallet().await.unwrap().key()),
        key(second.wallet().await.unwrap().key()),
        "40",
    )
    .await;
}

#[laravel::test(app = crate::support::create_app)]
async fn ordinary_negative_transfer_clamps_derived_legs_after_the_funds_check(
    _app: laravel::Application,
) {
    // These ordinary fixtures have neither discount nor tax capabilities.
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let empty = match first.transfer(&second, -1).await {
        Err(error) => error,
        Ok(_) => panic!("the normal transfer checks the empty source before preparing legs"),
    };
    assert_eq!(
        (empty.kind(), empty.code()),
        (ErrorKind::BalanceIsEmpty, "2")
    );
    let forced = first.force_transfer(&second, -1).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    let from = key(first.wallet().await.unwrap().key());
    let to = key(second.wallet().await.unwrap().key());
    assert_pair(&forced, from, to, "0").await;
    first.deposit(5).await.unwrap();
    let normal = first.transfer(&second, -1).await.unwrap();
    assert_pair(&normal, from, to, "0").await;
    let safe = first
        .safe_transfer(&second, -1)
        .await
        .unwrap()
        .expect("funded negative input produces an ordinary zero transfer");
    assert_pair(&safe, from, to, "0").await;
    for transfer in [&forced, &normal, &safe] {
        assert!(transfer.deposit().await.unwrap().unwrap().confirmed());
        assert!(transfer.withdraw().await.unwrap().unwrap().confirmed());
    }
    assert_eq!(first.balance_int().await.unwrap(), 5);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        7
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        3
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn transfer_options_keep_confirmation_and_metadata_independent_per_leg(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let transfer = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            Some(options(false, true, "018bcfe5-687b-7000-8000-000000000001")),
        )
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 70);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert_pair(
        &transfer,
        key(first.wallet().await.unwrap().key()),
        key(second.wallet().await.unwrap().key()),
        "30",
    )
    .await;
    let deposit = transfer.deposit().await.unwrap().unwrap();
    let withdraw = transfer.withdraw().await.unwrap().unwrap();
    assert!(!deposit.confirmed());
    assert!(withdraw.confirmed());
    assert_eq!(deposit.meta(), Some(serde_json::json!({"leg":"deposit"})));
    assert_eq!(withdraw.meta(), Some(serde_json::json!({"leg":"withdraw"})));
    assert_eq!(
        transfer.extra(),
        Some(serde_json::json!({"transfer":"retained-extra"}))
    );
    assert_eq!(transfer.uuid(), "018bcfe5-687b-7000-8000-000000000001");
    let reverse = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            20,
            Some(options(true, false, "018bcfe5-687b-7000-8000-000000000002")),
        )
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 70);
    assert_eq!(second.balance_int().await.unwrap(), 20);
    assert!(reverse.deposit().await.unwrap().unwrap().confirmed());
    assert!(!reverse.withdraw().await.unwrap().unwrap().confirmed());
}

#[laravel::test(app = crate::support::create_app)]
async fn failed_sql_transfer_link_rolls_back_both_legs_and_safe_absorbs_wrapped_failure(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let duplicate = "018bcfe5-687b-7000-8000-000000000003";
    service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            10,
            Some(options(true, true, duplicate)),
        )
        .await
        .unwrap();
    for safe in [false, true] {
        if safe {
            let result = service
                .safe_transfer(
                    WalletTarget::Holder(&first),
                    WalletTarget::Holder(&second),
                    20,
                    Some(options(true, true, duplicate)),
                )
                .await
                .unwrap();
            assert!(
                result.is_none(),
                "safe absorbs the package TransactionFailed wrapping the SQL error"
            );
        } else {
            let error = match service
                .transfer(
                    WalletTarget::Holder(&first),
                    WalletTarget::Holder(&second),
                    20,
                    Some(options(true, true, duplicate)),
                )
                .await
            {
                Err(error) => error,
                Ok(_) => panic!("duplicate transfer UUID must fail at the real SQL boundary"),
            };
            assert_eq!(
                (error.kind(), error.code()),
                (ErrorKind::TransactionFailed, "1024")
            );
            assert!(error.message().starts_with("Transaction failed. Message: "));
            assert!(error.previous().is_some(), "retain the actual SQL cause");
        }
        assert_eq!(first.balance_int().await.unwrap(), 90);
        assert_eq!(second.balance_int().await.unwrap(), 10);
        let tables = laravel::resolve::<WalletTables>().await.unwrap();
        assert_eq!(
            laravel::db::table(tables.physical(&tables.transaction))
                .count()
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            laravel::db::table(tables.physical(&tables.transfer))
                .count()
                .await
                .unwrap(),
            1
        );
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn rejected_safe_transfer_does_not_persist_the_recipient_wallet(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    assert!(first.safe_transfer(&second, 1).await.unwrap().is_none());
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("holder_id").eq(second.key()))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn explicit_leg_ids_skip_generation_and_each_clock_sample_reaches_sql(
    _app: laravel::Application,
) {
    struct UnexpectedIdentifier(Arc<AtomicUsize>);
    impl jwallet::identifier::IdentifierFactoryService for UnexpectedIdentifier {
        fn generate(&self) -> Result<String, jwallet::Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(jwallet::Error::runtime(
                "all three transfer IDs were explicitly supplied",
            ))
        }
    }
    struct OrderedClock {
        calls: Arc<AtomicUsize>,
        dates: Vec<laravel::time::ZonedDateTime>,
    }
    impl jwallet::clock::ClockService for OrderedClock {
        fn now(&self) -> Result<laravel::time::ZonedDateTime, jwallet::Error> {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            self.dates
                .get(index)
                .cloned()
                .ok_or_else(|| jwallet::Error::runtime("unexpected extra clock call"))
        }
    }
    #[derive(laravel::db::FromRow)]
    struct Times {
        created_at: laravel::time::Timestamp,
        updated_at: laravel::time::Timestamp,
    }
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    second.deposit(0).await.unwrap();
    let dates: Vec<laravel::time::ZonedDateTime> = [
        "2023-11-14T22:13:20+00:00[UTC]",
        "2023-11-14T22:13:21+00:00[UTC]",
        "2023-11-14T22:13:22+00:00[UTC]",
        "2023-11-14T22:13:23+00:00[UTC]",
        "2023-11-14T22:13:24+00:00[UTC]",
        "2023-11-14T22:13:25+00:00[UTC]",
    ]
    .iter()
    .map(|value| value.parse().unwrap())
    .collect();
    let clock_calls = Arc::new(AtomicUsize::new(0));
    let identifier_calls = Arc::new(AtomicUsize::new(0));
    let service = WalletService::new(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap()
            .into(),
        Arc::new(UnexpectedIdentifier(identifier_calls.clone())),
        Arc::new(OrderedClock {
            calls: clock_calls.clone(),
            dates: dates.clone(),
        }),
        laravel::resolve::<jwallet::database::DatabaseService>()
            .await
            .unwrap()
            .into(),
        laravel::resolve::<jwallet::regulator::RegulatorService>()
            .await
            .unwrap()
            .into(),
        jwallet::config::WalletDefaults::default(),
    );
    let withdraw_uuid = "018bcfe5-687b-7000-8000-000000000010";
    let deposit_uuid = "018bcfe5-687b-7000-8000-000000000011";
    let transfer_uuid = "018bcfe5-687b-7000-8000-000000000012";
    let extra = TransferExtra::Options(Box::new(Extra {
        withdraw: Some(TransferLegInput::Option(TransferOption {
            meta: None,
            confirmed: true,
            uuid: Some(withdraw_uuid.into()),
        })),
        deposit: Some(TransferLegInput::Option(TransferOption {
            meta: None,
            confirmed: true,
            uuid: Some(deposit_uuid.into()),
        })),
        uuid: Some(transfer_uuid.into()),
        extra: None,
    }));
    let transfer = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            Some(extra),
        )
        .await
        .unwrap();
    let withdraw = transfer.withdraw().await.unwrap().unwrap();
    let deposit = transfer.deposit().await.unwrap().unwrap();
    assert_eq!(withdraw.uuid(), withdraw_uuid);
    assert_eq!(deposit.uuid(), deposit_uuid);
    assert_eq!(transfer.uuid(), transfer_uuid);
    assert_eq!(identifier_calls.load(Ordering::SeqCst), 0);
    assert_eq!(clock_calls.load(Ordering::SeqCst), 6);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let selections = [
        (tables.physical(&tables.transaction), key(withdraw.key())),
        (tables.physical(&tables.transaction), key(deposit.key())),
        (tables.physical(&tables.transfer), key(transfer.key())),
    ];
    let states = [
        withdraw.record_state().unwrap().snapshot().attributes,
        deposit.record_state().unwrap().snapshot().attributes,
        transfer.record_state().unwrap().snapshot().attributes,
    ];
    for (index, ((table, id), attributes)) in selections.into_iter().zip(states).enumerate() {
        let actual = laravel::db::table(table)
            .filter(laravel::db::col("id").eq(id))
            .select(["created_at", "updated_at"])
            .first::<Times>()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(actual.created_at, dates[index * 2].timestamp());
        assert_eq!(actual.updated_at, dates[index * 2 + 1].timestamp());
        for (field, expected) in [
            ("created_at", &dates[index * 2]),
            ("updated_at", &dates[index * 2 + 1]),
        ] {
            let value = &attributes.iter().find(|(name, _)| name == field).unwrap().1;
            match value {
                jwallet::records::AttributeValue::DateTime(actual) => {
                    assert_eq!(actual.timestamp(), expected.timestamp())
                }
                other => panic!("actual {field} lost its date value: {other:?}"),
            }
        }
    }
    assert_eq!(first.balance_int().await.unwrap(), 70);
    assert_eq!(second.balance_int().await.unwrap(), 30);
}

#[laravel::test(app = crate::support::create_app)]
async fn opposite_transfers_lock_loaded_wallets_before_opening_sql(_app: laravel::Application) {
    let users = Arc::new([
        UserFactory::create().await.unwrap(),
        UserFactory::create().await.unwrap(),
    ]);
    for user in users.iter() {
        user.deposit(200).await.unwrap();
    }
    let gate = Arc::new(tokio::sync::Barrier::new(2));
    let mut workers = Vec::new();
    for (from, to, amount) in [(0, 1, 100), (1, 0, 40)] {
        let users = users.clone();
        let gate = gate.clone();
        workers.push(laravel::task::spawn(async move {
            gate.wait().await;
            let transfer = users[from].transfer(&users[to], amount).await.unwrap();
            assert_pair(
                &transfer,
                key(users[from].wallet().await.unwrap().key()),
                key(users[to].wallet().await.unwrap().key()),
                &amount.to_string(),
            )
            .await;
        }));
    }
    for worker in workers {
        tokio::time::timeout(std::time::Duration::from_secs(15), worker)
            .await
            .expect("opposite transfers timed out")
            .unwrap();
    }
    for (user, expected) in users.iter().zip(["140", "260"]) {
        let wallet = user.wallet().await.unwrap();
        assert_eq!(wallet.balance().await.unwrap(), expected);
        assert_eq!(wallet.available_balance().await.unwrap(), expected);
        assert_eq!(
            jwallet::persistence::read_balance(&wallet).await.unwrap(),
            expected
        );
        assert_eq!(
            wallet
                .wallet_transactions()
                .await
                .unwrap()
                .count()
                .await
                .unwrap(),
            3
        );
    }
}
