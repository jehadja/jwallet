//! Public regulation joins actual native transaction lifecycle; original wallet tests unchanged.
use crate::support::users::UserFactory;
use jwallet::{events::BalanceUpdatedEvent, models::Wallet, regulator::RegulatorService};
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Observed(Mutex<Vec<String>>);
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Observed::default()));
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                laravel::resolve::<Observed>()
                    .await?
                    .0
                    .lock()
                    .unwrap()
                    .push(event.balance.clone());
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
async fn sql_balance(wallet: &Wallet) -> String {
    jwallet::persistence::read_balance(wallet).await.unwrap()
}
async fn funded() -> Arc<Wallet> {
    let owner = UserFactory::create().await.unwrap();
    let wallet = owner.wallet().await.unwrap();
    wallet.deposit(100, None, true).await.unwrap();
    laravel::resolve::<Observed>()
        .await
        .unwrap()
        .0
        .lock()
        .unwrap()
        .clear();
    wallet
}
#[laravel::test(app=app)]
async fn public_increase_projects_and_emits_only_when_native_transaction_commits(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    let connection = laravel::db::default_connection().unwrap();
    connection
        .transaction(async |_| {
            assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
            assert_eq!(regulator.diff(&wallet).unwrap(), "10");
            assert_eq!(wallet.balance().await.unwrap(), "110");
            assert_eq!(sql_balance(&wallet).await, "100");
            assert!(
                laravel::resolve::<Observed>()
                    .await
                    .unwrap()
                    .0
                    .lock()
                    .unwrap()
                    .is_empty()
            );
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    assert_eq!(sql_balance(&wallet).await, "110");
    assert_eq!(wallet.balance().await.unwrap(), "110");
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("110".into())
    );
    assert_eq!(regulator.diff(&wallet).unwrap(), "0");
    assert_eq!(
        *laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap(),
        vec!["110"]
    );
}
#[laravel::test(app=app)]
async fn public_increase_rolls_back_without_money_or_event_leak(_app: laravel::Application) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    let connection = laravel::db::default_connection().unwrap();
    let result = connection
        .transaction(async |_| {
            assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
            Err::<(), laravel::Error>(laravel::Error::msg("abort public adjustment"))
        })
        .await;
    assert!(result.is_err());
    assert_eq!(sql_balance(&wallet).await, "100");
    assert_eq!(wallet.balance().await.unwrap(), "100");
    assert_eq!(regulator.diff(&wallet).unwrap(), "0");
    assert!(
        laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap()
            .is_empty()
    );
}
#[laravel::test(app=app)]
async fn outside_public_adjustments_keep_exact_rounded_pending_value(_app: laravel::Application) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    for expected in ["101", "102", "103"] {
        assert_eq!(regulator.increase(&wallet, 0.6).await.unwrap(), expected);
    }
    assert_eq!(regulator.diff(&wallet).unwrap(), "3");
    assert_eq!(sql_balance(&wallet).await, "100");
    assert!(
        laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(regulator.forget(&wallet).await.unwrap());
    assert_eq!(wallet.balance().await.unwrap(), "100");
}

#[laravel::test(app=app)]
async fn public_increase_rounds_the_sum_instead_of_the_incoming_negative_half(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
    assert_eq!(regulator.increase(&wallet, -0.5).await.unwrap(), "110");
    assert_eq!(regulator.diff(&wallet).unwrap(), "10");
    assert_eq!(sql_balance(&wallet).await, "100");
    assert!(regulator.forget(&wallet).await.unwrap());
}

#[laravel::test(app=app)]
async fn native_transaction_preserves_negative_half_sum_rounding_at_commit(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    laravel::db::default_connection()
        .unwrap()
        .transaction(async |_| {
            assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
            assert_eq!(regulator.increase(&wallet, -0.5).await.unwrap(), "110");
            assert_eq!(sql_balance(&wallet).await, "100");
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    assert_eq!(sql_balance(&wallet).await, "110");
    assert_eq!(wallet.balance().await.unwrap(), "110");
    assert_eq!(
        *laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap(),
        vec!["110"]
    );
}

// Manual public lifecycle is distinct from transaction-owned automatic cleanup.
#[laravel::test(app=app)]
async fn sync_replaces_pending_difference_against_the_current_logical_amount(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
    assert!(regulator.sync(&wallet, 100).await.unwrap());
    assert_eq!(regulator.diff(&wallet).unwrap(), "-10");
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "90");
    assert!(regulator.sync(&wallet, 100).await.unwrap());
    assert_eq!(regulator.diff(&wallet).unwrap(), "10");
    assert_eq!(regulator.decrease(&wallet, 3).await.unwrap(), "107");
    assert_eq!(sql_balance(&wallet).await, "100");
    regulator.committing().await.unwrap();
    assert_eq!(sql_balance(&wallet).await, "107");
    assert_eq!(regulator.diff(&wallet).unwrap(), "7");
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "114");
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::from("100")
    );
    regulator.committed().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::from("107")
    );
    assert_eq!(regulator.diff(&wallet).unwrap(), "0");
    assert_eq!(
        *laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap(),
        ["107"]
    );
}
#[laravel::test(app=app)]
async fn repeated_manual_committing_keeps_the_difference_until_committed(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    assert_eq!(regulator.increase(&wallet, 10).await.unwrap(), "110");
    regulator.committing().await.unwrap();
    assert_eq!(sql_balance(&wallet).await, "110");
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "120");
    regulator.committing().await.unwrap();
    assert_eq!(sql_balance(&wallet).await, "120");
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "130");
    regulator.committed().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::from("120")
    );
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "120");
    assert_eq!(
        *laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap(),
        ["120"]
    );
}
#[laravel::test(app=app)]
async fn purge_and_committed_without_projection_discard_pending_without_balance_events(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    regulator.increase(&wallet, 10).await.unwrap();
    regulator.purge().await.unwrap();
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "100");
    regulator.increase(&wallet, 12).await.unwrap();
    regulator.committed().await.unwrap();
    assert_eq!(regulator.amount(&wallet).await.unwrap(), "100");
    assert_eq!(sql_balance(&wallet).await, "100");
    assert!(
        laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[laravel::test(app=app)]
async fn empty_manual_projection_preserves_the_previous_successful_commit_receipt(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    regulator.increase(&wallet, 10).await.unwrap();
    regulator.committing().await.unwrap();
    assert_eq!(sql_balance(&wallet).await, "110");
    assert!(regulator.sync(&wallet, 120).await.unwrap());
    assert_eq!(regulator.diff(&wallet).unwrap(), "0");
    regulator.committing().await.unwrap();
    assert_eq!(sql_balance(&wallet).await, "110");
    regulator.committed().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::from("110")
    );
    assert_eq!(
        *laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap(),
        ["110"]
    );
}

#[laravel::test(app=app)]
async fn forgotten_native_adjustment_neither_projects_nor_emits_a_balance(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    laravel::db::transaction(async |_| {
        assert_eq!(regulator.increase(&wallet, 10).await?, "110");
        assert!(regulator.forget(&wallet).await?);
        assert_eq!(regulator.diff(&wallet)?, "0");
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(sql_balance(&wallet).await, "100");
    assert_eq!(wallet.balance().await.unwrap(), "100");
    assert!(
        laravel::resolve::<Observed>()
            .await
            .unwrap()
            .0
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[laravel::test(app=app)]
async fn reused_soft_deleted_wallet_keeps_the_committed_balance_on_cold_read(
    _app: laravel::Application,
) {
    use crate::support::buyers::{Buyer, BuyerFactory};
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let original = buyer.wallet().await.unwrap();
    assert!(original.delete().await.unwrap());
    let reloaded = Buyer::find(buyer.key()).await.unwrap().unwrap();
    reloaded.deposit(2).await.unwrap();
    let wallet = reloaded.wallet().await.unwrap();
    assert_eq!(wallet.uuid(), original.uuid());
    assert!(wallet.deleted_at().is_some());
    assert_eq!(sql_balance(&wallet).await, "3");
    laravel::resolve::<jwallet::bookkeeper::BookkeeperService>()
        .await
        .unwrap()
        .forget(&wallet)
        .await
        .unwrap();
    let cold = Buyer::find(buyer.key()).await.unwrap().unwrap();
    assert_eq!(cold.balance_int().await.unwrap(), 3);
}
