//! Actual dispatch order, commit boundaries and listener failures on real SQL operations.
use crate::support::users::UserFactory;
use jwallet::{
    Error,
    config::WalletTables,
    events::{BalanceUpdatedEvent, TransactionCreatedEvent, WalletCreatedEvent},
    models::TransactionType,
    state::WalletKey,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
enum Observed {
    Wallet {
        id: i64,
        uuid: String,
        holder: WalletKey,
    },
    Transaction {
        id: i64,
        wallet: i64,
        kind: TransactionType,
    },
    Balance {
        wallet: i64,
        uuid: String,
        balance: String,
    },
}

#[derive(Default)]
struct EventLog {
    events: Mutex<Vec<Observed>>,
    balance_failure: Mutex<Option<Error>>,
}
impl EventLog {
    fn take(&self) -> Vec<Observed> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }
    fn trace(&self) -> Vec<Observed> {
        self.events.lock().unwrap().clone()
    }
}

fn recording_app() -> laravel::Application {
    let log = Arc::new(EventLog::default());
    let stored = log.clone();
    crate::support::app_builder()
        .with_services(move |services| {
            let stored = stored.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
        })
        .with_events(move |events, _| {
            let wallet_log = log.clone();
            events.listen_at_dispatch(move |event: laravel::event::Event<WalletCreatedEvent>| {
                let log = wallet_log.clone();
                async move {
                    log.events.lock().unwrap().push(Observed::Wallet {
                        id: event.wallet_id,
                        uuid: event.wallet_uuid.clone(),
                        holder: event.holder_id.clone(),
                    });
                    Ok::<(), laravel::Error>(())
                }
            });
            let transaction_log = log.clone();
            events.listen_at_dispatch(
                move |event: laravel::event::Event<TransactionCreatedEvent>| {
                    let log = transaction_log.clone();
                    async move {
                        log.events.lock().unwrap().push(Observed::Transaction {
                            id: event.id,
                            wallet: event.wallet_id,
                            kind: event.transaction_type,
                        });
                        Ok::<(), laravel::Error>(())
                    }
                },
            );
            let balance_log = log.clone();
            events.listen_at_dispatch(move |event: laravel::event::Event<BalanceUpdatedEvent>| {
                let log = balance_log.clone();
                async move {
                    log.events.lock().unwrap().push(Observed::Balance {
                        wallet: event.wallet_id,
                        uuid: event.wallet_uuid.clone(),
                        balance: event.balance.clone(),
                    });
                    let error = log.balance_failure.lock().unwrap().clone();
                    match error {
                        Some(error) => Err(error.into()),
                        None => Ok(()),
                    }
                }
            });
        })
        .create()
}

fn key(value: Option<WalletKey>) -> i64 {
    match value {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("expected an actual SQL key, got {other:?}"),
    }
}

#[laravel::test(app = recording_app)]
async fn first_deposit_dispatches_wallet_then_transaction_then_committed_balance(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(10).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let id = key(wallet.key());
    assert_eq!(
        laravel::resolve::<EventLog>().await.unwrap().trace(),
        vec![
            Observed::Wallet {
                id,
                uuid: wallet.uuid(),
                holder: WalletKey::Integer(user.key())
            },
            Observed::Transaction {
                id: key(transaction.key()),
                wallet: id,
                kind: TransactionType::Deposit
            },
            Observed::Balance {
                wallet: id,
                uuid: wallet.uuid(),
                balance: "10".into()
            },
        ]
    );
}

#[laravel::test(app = recording_app)]
async fn outer_commit_groups_event_classes_and_emits_one_final_balance_per_wallet(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    let (one, two, three) = laravel::db::transaction(async |_tx| {
        let one = first.deposit(10).await.map_err(laravel::Error::from)?;
        let two = second.deposit(20).await.map_err(laravel::Error::from)?;
        let three = first.deposit(5).await.map_err(laravel::Error::from)?;
        assert!(
            log.trace().is_empty(),
            "pushed events must wait for the outer commit"
        );
        Ok((one, two, three))
    })
    .await
    .unwrap();
    let first_wallet = first.wallet().await.unwrap();
    let second_wallet = second.wallet().await.unwrap();
    let first_id = key(first_wallet.key());
    let second_id = key(second_wallet.key());
    assert_eq!(
        log.trace(),
        vec![
            Observed::Wallet {
                id: first_id,
                uuid: first_wallet.uuid(),
                holder: WalletKey::Integer(first.key())
            },
            Observed::Wallet {
                id: second_id,
                uuid: second_wallet.uuid(),
                holder: WalletKey::Integer(second.key())
            },
            Observed::Transaction {
                id: key(one.key()),
                wallet: first_id,
                kind: TransactionType::Deposit
            },
            Observed::Transaction {
                id: key(two.key()),
                wallet: second_id,
                kind: TransactionType::Deposit
            },
            Observed::Transaction {
                id: key(three.key()),
                wallet: first_id,
                kind: TransactionType::Deposit
            },
            Observed::Balance {
                wallet: first_id,
                uuid: first_wallet.uuid(),
                balance: "15".into()
            },
            Observed::Balance {
                wallet: second_id,
                uuid: second_wallet.uuid(),
                balance: "20".into()
            },
        ]
    );
}

#[laravel::test(app = recording_app)]
async fn net_zero_outer_commit_emits_transactions_without_a_balance_update(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let (deposit, withdrawal) = laravel::db::transaction(async |_tx| {
        let deposit = user.deposit(20).await.map_err(laravel::Error::from)?;
        let withdrawal = user.withdraw(20).await.map_err(laravel::Error::from)?;
        Ok((deposit, withdrawal))
    })
    .await
    .unwrap();
    let wallet = key(user.wallet().await.unwrap().key());
    assert_eq!(
        log.trace(),
        vec![
            Observed::Transaction {
                id: key(deposit.key()),
                wallet,
                kind: TransactionType::Deposit
            },
            Observed::Transaction {
                id: key(withdrawal.key()),
                wallet,
                kind: TransactionType::Withdraw
            },
        ]
    );
    assert_eq!(user.balance_int().await.unwrap(), 100);
}

#[derive(Debug)]
struct ListenerFailure;
impl std::fmt::Display for ListenerFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("retained listener failure")
    }
}
impl std::error::Error for ListenerFailure {}
impl jwallet::PackageException for ListenerFailure {
    fn code(&self) -> &str {
        "73"
    }
    fn identity(&self) -> &'static str {
        "JwalletTest\\ListenerFailure"
    }
}

#[laravel::test(app = recording_app)]
async fn balance_listener_failure_retains_identity_after_sql_has_committed(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    let expected = Error::from_package(ListenerFailure);
    *log.balance_failure.lock().unwrap() = Some(expected.clone());
    let error = match user.deposit(10).await {
        Err(error) => error,
        Ok(_) => panic!("actual listener failure was not propagated"),
    };
    assert!(
        error.same_instance(&expected),
        "actual error: {error:?}; expected retained error: {expected:?}"
    );
    assert_eq!(error.code(), "73");
    assert!(
        error.sql_commit_acknowledged(),
        "lost SQL commit acknowledgement"
    );
    assert!(
        !expected.sql_commit_acknowledged(),
        "the original error is unchanged"
    );
    assert_eq!(user.balance_int().await.unwrap(), 10);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("10"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(log.trace().len(), 2);
}

#[laravel::test(app = recording_app)]
async fn rolled_back_native_savepoint_never_dispatches_its_events(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let expected = Error::runtime("rollback child");
    laravel::db::transaction(async |_outer| {
        let rejected = laravel::db::transaction(async |_child| {
            user.deposit(20).await.map_err(laravel::Error::from)?;
            Err::<(), laravel::Error>(expected.clone().into())
        })
        .await;
        assert!(
            rejected
                .unwrap_err()
                .downcast_ref::<Error>()
                .unwrap()
                .same_instance(&expected)
        );
        assert!(log.trace().is_empty());
        Ok(())
    })
    .await
    .unwrap();
    assert!(log.trace().is_empty());
    assert_eq!(user.balance_int().await.unwrap(), 100);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = recording_app)]
async fn batch_balance_events_follow_first_seen_wallet_order_instead_of_numeric_ids(
    _app: laravel::Application,
) {
    use jwallet::api::{AmountUnit, TransactionCommand, TransactionQueryHandler};
    use jwallet::models::WalletTarget;
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let first_wallet = first.wallet().await.unwrap();
    let second_wallet = second.wallet().await.unwrap();
    first_wallet.save_or_fail().await.unwrap();
    second_wallet.save_or_fail().await.unwrap();
    let first_id = key(first_wallet.key());
    let second_id = key(second_wallet.key());
    assert!(first_id < second_id);
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let transactions = laravel::resolve::<TransactionQueryHandler>()
        .await
        .unwrap()
        .apply(vec![
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Wallet(&second_wallet),
                amount: 20.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Wallet(&first_wallet),
                amount: 10.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
        ])
        .await
        .unwrap();
    assert_eq!(transactions.len(), 2);
    assert_eq!(
        log.trace(),
        vec![
            Observed::Transaction {
                id: key(transactions[0].1.key()),
                wallet: second_id,
                kind: TransactionType::Deposit,
            },
            Observed::Transaction {
                id: key(transactions[1].1.key()),
                wallet: first_id,
                kind: TransactionType::Deposit,
            },
            Observed::Balance {
                wallet: second_id,
                uuid: second_wallet.uuid(),
                balance: "20".into(),
            },
            Observed::Balance {
                wallet: first_id,
                uuid: first_wallet.uuid(),
                balance: "10".into(),
            },
        ]
    );
}

/// ADR-0015: retain the same listener across rollback and discard its aborted events.
#[laravel::test(app = recording_app)]
async fn rollback_keeps_listener_and_only_next_committed_movement_is_dispatched(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(5).await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let mut aborted_uuid = None;
    let failed: laravel::Result<()> = laravel::db::transaction(async |_tx| {
        let transaction = user.deposit(11).await.map_err(laravel::Error::from)?;
        aborted_uuid = Some(transaction.uuid());
        assert!(log.trace().is_empty());
        Err(laravel::Error::msg("rollback before event dispatch"))
    })
    .await;
    assert!(failed.is_err());
    assert!(log.trace().is_empty());
    assert_eq!(user.wallet().await.unwrap().balance().await.unwrap(), "5");
    let aborted_uuid = aborted_uuid.unwrap();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let table = tables.physical(&tables.transaction);
    let persisted = jwallet::models::Transaction::query().get().await.unwrap();
    assert!(persisted.iter().all(|row| row.uuid() != aborted_uuid));
    let committed = user.deposit(7).await.unwrap();
    assert_ne!(committed.uuid(), aborted_uuid);
    let wallet = user.wallet().await.unwrap();
    assert_eq!(wallet.balance().await.unwrap(), "12");
    assert_eq!(laravel::db::table(table.as_str()).count().await.unwrap(), 2);
    assert_eq!(
        log.trace(),
        vec![
            Observed::Transaction {
                id: key(committed.key()),
                wallet: key(wallet.key()),
                kind: TransactionType::Deposit,
            },
            Observed::Balance {
                wallet: key(wallet.key()),
                uuid: wallet.uuid(),
                balance: "12".into(),
            },
        ]
    );
}

#[laravel::test(app = recording_app)]
async fn child_rollback_discards_only_child_events_when_root_already_has_a_queue(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let id = key(wallet.key());
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let retained = laravel::db::transaction(async |_| {
        let kept = user.deposit(10).await?;
        let child = laravel::db::transaction(async |_| {
            user.deposit(20).await?;
            Err::<(), _>(laravel::Error::msg("reject child deposit"))
        })
        .await;
        assert!(child.is_err());
        assert_eq!(user.balance_int().await?, 110);
        Ok(kept)
    })
    .await
    .unwrap();
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "110"
    );
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        log.trace(),
        vec![
            Observed::Transaction {
                id: key(retained.key()),
                wallet: id,
                kind: TransactionType::Deposit
            },
            Observed::Balance {
                wallet: id,
                uuid: wallet.uuid(),
                balance: "110".into()
            }
        ]
    );
}

#[laravel::test(app = recording_app)]
async fn automatic_restore_reports_the_reconciled_balance_once(_app: laravel::Application) {
    let owner = UserFactory::create().await.unwrap();
    owner.deposit(1000).await.unwrap();
    let wallet = owner.wallet().await.unwrap();
    let id = key(wallet.key());
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    assert!(wallet.force_delete().await.unwrap());
    wallet
        .transactions()
        .await
        .unwrap()
        .where_wallet_id(wallet.key())
        .delete()
        .await
        .unwrap();
    assert!(wallet.refresh_balance().await.unwrap());
    assert_eq!(wallet.balance().await.unwrap(), "0");
    assert_eq!(
        log.take(),
        vec![
            Observed::Wallet {
                id,
                uuid: wallet.uuid(),
                holder: WalletKey::Integer(owner.key())
            },
            Observed::Balance {
                wallet: id,
                uuid: wallet.uuid(),
                balance: "0".into()
            },
        ]
    );
}

#[laravel::test(app = recording_app)]
async fn integrity_safe_transfer_reports_committed_listener_failure(_app: laravel::Application) {
    let sender = UserFactory::create().await.unwrap();
    let recipient = UserFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    recipient
        .wallet()
        .await
        .unwrap()
        .save_or_fail()
        .await
        .unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    let expected = Error::from_package(ListenerFailure);
    *log.balance_failure.lock().unwrap() = Some(expected.clone());
    let result = sender.safe_transfer(&recipient, 30).await;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    for (name, count) in [(&tables.transfer, 1), (&tables.transaction, 3)] {
        assert_eq!(
            laravel::db::table(tables.physical(name))
                .count()
                .await
                .unwrap(),
            count
        );
    }
    for (owner, balance) in [(&sender, "70"), (&recipient, "30")] {
        assert_eq!(
            laravel::db::table(tables.physical(&tables.wallet))
                .filter(laravel::db::col("id").eq(key(owner.wallet().await.unwrap().key())))
                .value::<String>("balance")
                .await
                .unwrap()
                .as_deref(),
            Some(balance)
        );
    }
    let Err(error) = result else {
        panic!("safe transfer hid the acknowledged commit")
    };
    assert!(error.sql_commit_acknowledged());
    assert!(error.same_instance(&expected));
    assert!(
        Error::runtime("wrapper")
            .with_previous(error)
            .sql_commit_acknowledged()
    );
}

#[laravel::test(app = recording_app)]
async fn integrity_safe_confirm_reports_committed_listener_failure(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let pending = user.deposit_with_options(25, None, false).await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    let expected = Error::from_package(ListenerFailure);
    *log.balance_failure.lock().unwrap() = Some(expected.clone());
    let result = user.wallet().await.unwrap().safe_confirm(&pending).await;
    assert_eq!(user.balance_int().await.unwrap(), 25);
    assert!(pending.confirmed());
    let error = result.expect_err("safe confirm hid the acknowledged commit");
    assert!(error.sql_commit_acknowledged());
    assert!(error.same_instance(&expected));
}

#[laravel::test(app = recording_app)]
async fn replay_after_committed_listener_failure_moves_money_only_once(_app: laravel::Application) {
    let sender = UserFactory::create().await.unwrap();
    let recipient = UserFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let from = sender.wallet().await.unwrap();
    let to = recipient.wallet().await.unwrap();
    to.save_or_fail().await.unwrap();
    let service = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    *log.balance_failure.lock().unwrap() = Some(Error::from_package(ListenerFailure));
    let key = laravel::str::uuid();
    let result = service.transfer_once(&from, &to, 30, key, None).await;
    let Err(error) = result else {
        panic!("expected a listener failure")
    };
    assert!(error.sql_commit_acknowledged());
    *log.balance_failure.lock().unwrap() = None;
    let record = service
        .transfer_once(&from, &to, 30, key, None)
        .await
        .unwrap();
    assert_eq!(record.uuid(), key.to_string());
    assert_eq!(from.available_balance().await.unwrap(), "70");
    assert_eq!(to.available_balance().await.unwrap(), "30");
    assert_eq!(from.balance_int().await.unwrap(), 70);
    assert_eq!(to.balance_int().await.unwrap(), 30);
}

#[laravel::test(app = recording_app)]
async fn explicit_leg_uuids_preserve_reference_transaction_event_order(_app: laravel::Application) {
    use jwallet::{
        models::WalletTarget,
        transfer::{Extra, TransferExtra, TransferLegInput, TransferOption},
        wallet::WalletService,
    };
    let sender = UserFactory::create().await.unwrap();
    let recipient = UserFactory::create().await.unwrap();
    sender.deposit(1000).await.unwrap();
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.take();
    let leg = |uuid: &str, confirmed| {
        Some(TransferLegInput::Option(TransferOption {
            meta: None,
            confirmed,
            uuid: Some(uuid.to_owned()),
        }))
    };
    let result = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .transfer(
            WalletTarget::Holder(&sender),
            WalletTarget::Holder(&recipient),
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: leg("018bcfe5-6800-7000-8000-000000000001", true),
                withdraw: leg("018bcfe5-6800-7000-8000-000000000002", false),
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    let events: Vec<_> = log
        .take()
        .into_iter()
        .filter_map(|event| match event {
            Observed::Transaction { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(
        events,
        vec![
            key(result.deposit().await.unwrap().unwrap().key()),
            key(result.withdraw().await.unwrap().unwrap().key())
        ]
    );
}
