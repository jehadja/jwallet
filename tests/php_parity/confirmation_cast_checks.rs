//! Source CanConfirm + Atomic: retain the original actor through every selection.
//! Supplemental real-SQL controls, initially unregistered; no primary assertions change.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    cast::{CastService, WalletCast},
    config::WalletTables,
    models::{Transaction, Wallet, WalletTarget},
    state::WalletKey,
    wallet::WalletService,
};
use std::sync::{Arc, Mutex};

type Call = (&'static str, Option<WalletKey>, bool);
#[derive(Default)]
struct Cast {
    actor_wallet: Mutex<Option<WalletKey>>,
    actor_owner: Mutex<Option<WalletKey>>,
    selected: Mutex<Option<Arc<Wallet>>>,
    calls: Mutex<Vec<Call>>,
    failure: Mutex<Option<(usize, Error)>>,
}
impl Cast {
    fn reset_calls(&self) {
        self.calls.lock().unwrap().clear();
    }
    fn fail(&self, ordinal: usize, error: &Error) {
        self.reset_calls();
        *self.failure.lock().unwrap() = Some((ordinal, error.clone()));
    }
}
#[async_trait::async_trait]
impl WalletCast for Cast {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        let (kind, key, matches) = match target {
            WalletTarget::Wallet(wallet) => (
                "wallet",
                wallet.key(),
                wallet.key() == *self.actor_wallet.lock().unwrap(),
            ),
            WalletTarget::Holder(owner) => (
                "holder",
                owner.holder_ref().key.clone(),
                owner.holder_ref().key == *self.actor_owner.lock().unwrap(),
            ),
        };
        let ordinal = {
            let mut calls = self.calls.lock().unwrap();
            calls.push((kind, key, save));
            calls.len()
        };
        if let Some((at, error)) = self.failure.lock().unwrap().as_ref()
            && ordinal == *at
        {
            return Err(error.clone());
        }
        if matches && let Some(selected) = self.selected.lock().unwrap().clone() {
            return Ok(selected);
        }
        CastService.get_wallet(target, save).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Cast::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Cast>().await? as Arc<dyn WalletCast>));
        })
        .create()
}
fn id(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(id)) => id,
        other => panic!("real integer SQL key: {other:?}"),
    }
}
async fn balance(wallet: &Wallet) -> String {
    let t = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(t.physical(&t.wallet))
        .filter(laravel::db::col("id").eq(id(wallet.key())))
        .value::<String>("balance")
        .await
        .unwrap()
        .unwrap()
}
async fn assert_flag(transaction: &Transaction, confirmed: bool) {
    let t = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(t.physical(&t.transaction))
            .filter(laravel::db::col("id").eq(id(transaction.key())))
            .filter(laravel::db::col("confirmed").eq(confirmed))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(transaction.confirmed(), confirmed);
}
async fn fixture() -> (User, Arc<Wallet>, Arc<Wallet>, Arc<Transaction>, Arc<Cast>) {
    let actor = UserFactory::create().await.unwrap();
    actor.deposit(10).await.unwrap();
    let a = actor.wallet().await.unwrap();
    let recipient = UserFactory::create().await.unwrap();
    recipient.deposit(5).await.unwrap();
    let transaction = recipient
        .deposit_with_options(20, None, false)
        .await
        .unwrap();
    let b = recipient.wallet().await.unwrap();
    let cast = laravel::resolve::<Cast>().await.unwrap();
    *cast.actor_wallet.lock().unwrap() = a.key();
    *cast.actor_owner.lock().unwrap() = Some(WalletKey::Integer(actor.key()));
    *cast.selected.lock().unwrap() = Some(b.clone());
    cast.reset_calls();
    (actor, a, b, transaction, cast.into())
}

#[laravel::test(app = app)]
async fn original_wallet_force_and_reset_use_the_selected_wallet_for_ownership_and_money(
    _app: laravel::Application,
) {
    let (_, a, b, transaction, cast) = fixture().await;
    assert!(a.force_confirm(&transaction).await.unwrap());
    assert_flag(&transaction, true).await;
    assert_eq!(balance(&a).await, "10");
    assert_eq!(balance(&b).await, "25");
    assert_eq!(
        *cast.calls.lock().unwrap(),
        vec![("wallet", a.key(), true); 2]
    );
    cast.reset_calls();
    assert!(a.reset_confirm(&transaction).await.unwrap());
    assert_flag(&transaction, false).await;
    assert_eq!(balance(&a).await, "10");
    assert_eq!(balance(&b).await, "5");
    assert_eq!(
        *cast.calls.lock().unwrap(),
        vec![("wallet", a.key(), true); 2]
    );
}

#[laravel::test(app = app)]
async fn holder_confirmation_keeps_the_original_holder_at_both_selection_boundaries(
    _app: laravel::Application,
) {
    let (actor, a, b, transaction, cast) = fixture().await;
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert!(service.force_confirm(&actor, &transaction).await.unwrap());
    assert_flag(&transaction, true).await;
    assert_eq!(balance(&a).await, "10");
    assert_eq!(balance(&b).await, "25");
    assert_eq!(
        *cast.calls.lock().unwrap(),
        vec![("holder", Some(WalletKey::Integer(actor.key())), true); 2]
    );
}

#[laravel::test(app = app)]
async fn safe_confirmation_preserves_entry_cast_error_identity_and_package_suppression(
    _app: laravel::Application,
) {
    let (_, a, b, transaction, cast) = fixture().await;
    let error = Error::runtime("actual entry cast failure");
    cast.fail(1, &error);
    let actual = a
        .safe_confirm(&transaction)
        .await
        .expect_err("external entry failure must escape the safe wrapper");
    assert!(actual.same_instance(&error));
    let denied = Error::from_parts(
        ErrorKind::WalletOwnerInvalid,
        "selected cast denial",
        "64",
        ErrorOrigin::Package,
        None,
    );
    cast.fail(1, &denied);
    assert!(!a.safe_confirm(&transaction).await.unwrap());
    cast.fail(1, &denied);
    assert!(
        !a.safe_reset_confirm(&transaction).await.unwrap(),
        "entry cast failure precedes reset's unconfirmed-idempotence branch"
    );
    assert_eq!(balance(&a).await, "10");
    assert_eq!(balance(&b).await, "5");
    assert_flag(&transaction, false).await;
}

#[laravel::test(app = app)]
async fn pending_actor_save_precedes_inner_cast_failure_but_not_entry_cast_failure(
    _app: laravel::Application,
) {
    let owner = UserFactory::create().await.unwrap();
    let transaction = owner.deposit_with_options(20, None, false).await.unwrap();
    let owner_wallet = owner.wallet().await.unwrap();
    let user = UserFactory::create().await.unwrap();
    let pending = user.wallet().await.unwrap();
    assert!(!pending.exists());
    let cast = laravel::resolve::<Cast>().await.unwrap();
    let failure = Error::runtime("actual selected cast boundary");
    cast.fail(1, &failure);
    let actual = pending.force_confirm(&transaction).await.unwrap_err();
    assert!(actual.same_instance(&failure));
    assert!(!pending.exists());
    cast.fail(2, &failure);
    let actual = pending.force_confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (actual.kind(), actual.code()),
        (ErrorKind::TransactionFailed, "1024")
    );
    assert!(actual.previous().unwrap().same_instance(&failure));
    assert!(
        pending.exists(),
        "Atomic's entry save=true completes before its inner transaction"
    );
    assert_eq!(balance(&pending).await, "0");
    assert_eq!(balance(&owner_wallet).await, "0");
    assert_flag(&transaction, false).await;
}
