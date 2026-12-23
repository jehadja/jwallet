//! Default posting checks, including stale SQL handles and exact minor-unit amounts.
use crate::support::{item_policies::ItemTaxFactory, users::UserFactory};
use jwallet::{
    ErrorKind,
    api::{
        AmountUnit, TransactionCommand, TransactionQueryHandler, TransferCommand,
        TransferQueryHandler,
    },
    models::{TransactionType, WalletTarget},
    wallet::WalletService,
};

#[laravel::test(app = crate::support::create_app)]
async fn stale_withdrawal_rechecks_the_actual_amount(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let stale = wallet.force_withdraw(10, None, false).await.unwrap();
    let fresh = jwallet::persistence::transaction_by_id(stale.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    fresh.set_amount_float("-2.00").await.unwrap();
    assert!(fresh.save().await.unwrap());
    assert_eq!(fresh.amount(), "-200");
    assert_eq!(stale.amount(), "-10");
    assert!(!wallet.safe_confirm(&stale).await.unwrap());
    assert_eq!(
        wallet.confirm(&stale).await.unwrap_err().kind(),
        ErrorKind::InsufficientFunds
    );
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    assert_eq!(wallet.available_balance().await.unwrap(), "100");
    assert!(wallet.force_confirm(&stale).await.unwrap());
    assert_eq!(wallet.balance_int().await.unwrap(), -100);
}

#[laravel::test(app = crate::support::create_app)]
async fn safe_confirmation_verifies_persisted_state_and_owner(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let stale = user.deposit(17).await.unwrap();
    let other = UserFactory::create().await.unwrap().wallet().await.unwrap();
    assert!(!other.safe_confirm(&stale).await.unwrap());
    let fresh = jwallet::persistence::transaction_by_id(stale.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert!(wallet.reset_confirm(&fresh).await.unwrap());
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(wallet.safe_confirm(&stale).await.unwrap());
    assert_eq!(wallet.balance_int().await.unwrap(), 17);
    assert_eq!(wallet.available_balance().await.unwrap(), "17");
}

#[laravel::test(app = crate::support::create_app)]
async fn fractional_minor_units_cannot_create_credit_across_scales(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.set_decimal_places(0).unwrap();
    user.deposit("1.000").await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    for value in ["0.49", "0.50", "0.51", "5e-1"] {
        let result = service
            .transfer(
                WalletTarget::Wallet(&wallet),
                WalletTarget::Holder(&other),
                value,
                None,
            )
            .await;
        assert!(matches!(result,Err(e) if e.kind()==ErrorKind::AmountInvalid));
        assert!(wallet.deposit(value, None, true).await.is_err());
        assert!(wallet.force_withdraw(value, None, false).await.is_err());
    }
    assert_eq!(wallet.balance_int().await.unwrap(), 1);
    assert_eq!(wallet.available_balance().await.unwrap(), "1");
    assert_eq!(other.balance_int().await.unwrap(), 0);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 1);
}

#[laravel::test(app = crate::support::create_app)]
async fn ordinary_transfer_checks_fee_against_available_credit(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let item = ItemTaxFactory::create("taxable", 100, 3).await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let from = WalletTarget::Holder(&user);
    let to = WalletTarget::Holder(&item);
    assert!(
        service
            .safe_transfer(from, to, 100, None)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        matches!(service.transfer(from,to,100,None).await,Err(e) if e.kind()==ErrorKind::InsufficientFunds)
    );
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 1);
    user.wallet()
        .await
        .unwrap()
        .set_meta(Some(serde_json::json!({"credit":7})))
        .unwrap();
    service.transfer(from, to, 100, None).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), -7);
    assert_eq!(
        service
            .wallet_for(&item)
            .await
            .unwrap()
            .balance_int()
            .await
            .unwrap(),
        100
    );
    service.force_transfer(from, to, 100, None).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), -114);
}

#[laravel::test(app = crate::support::create_app)]
async fn checked_batches_guard_aggregate_debits(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let other = UserFactory::create().await.unwrap();
    let from = WalletTarget::Holder(&user);
    let to = WalletTarget::Holder(&other);
    let tx = laravel::resolve::<TransactionQueryHandler>().await.unwrap();
    let debit = || TransactionCommand {
        kind: TransactionType::Withdraw,
        target: from,
        amount: 60.into(),
        unit: AmountUnit::Minor,
        meta: None,
        confirmed: true,
        uuid: None,
    };
    assert!(
        matches!(tx.apply_checked(vec![debit(),debit()]).await,Err(e) if e.kind()==ErrorKind::InsufficientFunds)
    );
    let transfers = laravel::resolve::<TransferQueryHandler>().await.unwrap();
    let send = || TransferCommand {
        from,
        to,
        amount: 60.into(),
        unit: AmountUnit::Minor,
        extra: None,
    };
    assert!(
        matches!(transfers.apply_checked(vec![send(),send()]).await,Err(e) if e.kind()==ErrorKind::InsufficientFunds)
    );
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert_eq!(other.balance_int().await.unwrap(), 0);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 1);
    transfers.apply_checked(vec![send()]).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 40);
    assert_eq!(other.balance_int().await.unwrap(), 60);
}

#[laravel::test(app = crate::support::create_app)]
async fn exchange_fee_cannot_overdraw_without_force(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let item = ItemTaxFactory::create("taxable exchange", 100, 3)
        .await
        .unwrap();
    let to = WalletTarget::Holder(&item);
    assert!(wallet.safe_exchange(to, 100, None).await.unwrap().is_none());
    assert_eq!(wallet.available_balance().await.unwrap(), "100");
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    wallet.force_exchange(to, 100, None).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), -7);
}

#[laravel::test(app = crate::support::create_app)]
async fn checked_batches_only_spend_prior_confirmed_credits(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tx = laravel::resolve::<TransactionQueryHandler>().await.unwrap();
    let leg = |kind, confirmed| TransactionCommand {
        kind,
        target: WalletTarget::Holder(&user),
        amount: "200.00".into(),
        unit: AmountUnit::Minor,
        meta: None,
        confirmed,
        uuid: None,
    };
    let credit = |confirmed| leg(TransactionType::Deposit, confirmed);
    let debit = || leg(TransactionType::Withdraw, true);
    assert!(
        tx.apply_checked(vec![credit(false), debit()])
            .await
            .is_err()
    );
    assert!(tx.apply_checked(vec![debit(), credit(true)]).await.is_err());
    assert!(tx.apply(vec![debit()]).await.is_err());
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 0);
    tx.apply_checked(vec![credit(true), debit()]).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 2);
    tx.force_apply(vec![debit()]).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), -200);
}

#[laravel::test(app = crate::support::create_app)]
async fn changed_amount_prevents_the_sql_confirmation_write(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let stale = user.deposit_with_options(100, None, false).await.unwrap();
    let fresh = jwallet::persistence::transaction_by_id(stale.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    fresh.set_amount_float("2.00").await.unwrap();
    assert!(fresh.save().await.unwrap());
    assert!(
        !jwallet::persistence::set_transaction_confirmation(&stale, true, laravel::now())
            .await
            .unwrap()
    );
    let stored = jwallet::persistence::transaction_by_id(stale.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert!(!stored.confirmed());
    assert_eq!(stored.amount(), "200");
    assert_eq!(user.balance_int().await.unwrap(), 0);
}

#[laravel::test(app = crate::support::create_app)]
async fn stale_solvent_instruction_stays_rejected_until_explicit_refresh(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(500).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let stale = wallet.force_withdraw(10, None, false).await.unwrap();
    let fresh = jwallet::persistence::transaction_by_id(stale.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    fresh.set_amount_float("-2.00").await.unwrap();
    assert!(fresh.save().await.unwrap());
    assert!(!wallet.safe_confirm(&stale).await.unwrap());
    assert_eq!(stale.amount(), "-10");
    assert_eq!(
        wallet.confirm(&stale).await.unwrap_err().kind(),
        ErrorKind::AmountInvalid
    );
    assert_eq!(stale.amount(), "-10");
    assert!(!stale.confirmed());
    assert_eq!(wallet.available_balance().await.unwrap(), "500");
    assert_eq!(wallet.balance_int().await.unwrap(), 500);
    jwallet::persistence::reload_transaction(&stale)
        .await
        .unwrap();
    assert_eq!(stale.amount(), "-200");
    assert!(wallet.confirm(&stale).await.unwrap());
    assert_eq!(wallet.balance_int().await.unwrap(), 300);
}

#[laravel::test(app = crate::support::create_app)]
async fn stale_kind_or_wallet_cannot_authorize_a_different_instruction(_app: laravel::Application) {
    use jwallet::persistence::tables;
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    other.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let different = other.wallet().await.unwrap();
    let stale = wallet.force_withdraw(10, None, false).await.unwrap();
    let ledger = tables();
    let table = ledger.physical(&ledger.transaction);
    let id = |key| match key {
        Some(jwallet::state::WalletKey::Integer(value)) => value,
        _ => panic!("expected SQL identity"),
    };
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(stale.key())))
            .update(laravel::db::Values::new().set("type", "deposit"))
            .await
            .unwrap(),
        1
    );
    assert!(!wallet.safe_confirm(&stale).await.unwrap());
    assert_eq!(stale.transaction_type(), TransactionType::Withdraw);
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(stale.key())))
            .update(
                laravel::db::Values::new()
                    .set("type", "withdraw")
                    .set("wallet_id", id(different.key()))
            )
            .await
            .unwrap(),
        1
    );
    assert!(!wallet.safe_confirm(&stale).await.unwrap());
    assert!(!different.safe_confirm(&stale).await.unwrap());
    assert_eq!(wallet.available_balance().await.unwrap(), "100");
    assert_eq!(different.available_balance().await.unwrap(), "100");
}
