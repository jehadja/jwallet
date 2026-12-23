//! Supplemental direct-Wallet preflight contracts; initially unregistered.
//! HasWallet.php 91/333 and HasWalletFloat.php 144: casts apply to the original
//! actor each time. These preflights create no ledger movement, but save=true
//! may persist a pending wallet before a later policy/cast failure.
use crate::support::users::UserFactory;
use jwallet::{
    Error, NumberInput,
    cast::{CastService, WalletCast},
    config::WalletTables,
    models::{Wallet, WalletTarget},
    preparation::{ConsistencyPolicy, PreparationContext},
    state::WalletKey,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
enum Call {
    Cast(Option<WalletKey>, bool),
    Policy(NumberInput, NumberInput, bool),
}
#[derive(Clone)]
struct Selection {
    actor: WalletKey,
    credit: Arc<Wallet>,
    balance: Arc<Wallet>,
}
#[derive(Default)]
struct Policy {
    selected: Mutex<Option<Selection>>,
    calls: Mutex<Vec<Call>>,
    error: Mutex<Option<Error>>,
    deny: Mutex<bool>,
}
impl Policy {
    fn take_calls(&self) -> Vec<Call> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if let WalletTarget::Wallet(wallet) = target {
            self.calls
                .lock()
                .unwrap()
                .push(Call::Cast(wallet.key(), save));
            if let Some(selected) = self.selected.lock().unwrap().as_ref()
                && wallet.key().as_ref() == Some(&selected.actor)
            {
                return Ok(if save {
                    selected.credit.clone()
                } else {
                    selected.balance.clone()
                });
            }
        }
        CastService.get_wallet(target, save).await
    }
}
#[async_trait::async_trait]
impl ConsistencyPolicy for Policy {
    fn can_withdraw(
        &self,
        context: &PreparationContext<'_>,
        balance: NumberInput,
        amount: NumberInput,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Policy(balance.clone(), amount.clone(), allow_zero));
        if let Some(error) = self.error.lock().unwrap().clone() {
            return Err(error);
        }
        if *self.deny.lock().unwrap() {
            return Ok(false);
        }
        context.default_can_withdraw(balance, amount, allow_zero)
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Policy::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletCast>));
            s.singleton_as(
                async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn ConsistencyPolicy>),
            );
        })
        .create()
}
// Pinned wallet.math.scale defaults to 64; Math.add(None) retains that scale.
fn summed_balance(integer: &str) -> NumberInput {
    NumberInput::Text(format!("{integer}.{}", "0".repeat(64)))
}
async fn ledger_count() -> u64 {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(tables.physical(&tables.transaction))
        .count()
        .await
        .unwrap()
}
async fn wallet_count() -> u64 {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .count()
        .await
        .unwrap()
}
async fn split_fixture() -> (Arc<Wallet>, Arc<Policy>) {
    let actor_user = UserFactory::create().await.unwrap();
    actor_user.deposit(10).await.unwrap();
    let actor = actor_user.wallet().await.unwrap();
    actor
        .set_meta(Some(serde_json::json!({"credit": "7"})))
        .unwrap();
    actor.save().await.unwrap();
    let credit_user = UserFactory::create().await.unwrap();
    credit_user.deposit(1000).await.unwrap();
    let credit = credit_user.wallet().await.unwrap();
    credit
        .set_meta(Some(serde_json::json!({"credit": "30"})))
        .unwrap();
    credit.set_decimal_places(3).unwrap();
    credit.save().await.unwrap();
    let balance_user = UserFactory::create().await.unwrap();
    balance_user.deposit(40).await.unwrap();
    let balance = balance_user.wallet().await.unwrap();
    balance
        .set_meta(Some(serde_json::json!({"credit": "999"})))
        .unwrap();
    balance.save().await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    *policy.selected.lock().unwrap() = Some(Selection {
        actor: actor.key().unwrap(),
        credit,
        balance,
    });
    policy.take_calls();
    (actor, policy.into())
}

#[laravel::test(app = app)]
async fn direct_preflight_splits_selected_credit_and_original_balance_cast(
    _app: laravel::Application,
) {
    let (actor, policy) = split_fixture().await;
    assert!(actor.can_withdraw("60", false).await.unwrap());
    assert_eq!(
        policy.take_calls(),
        vec![
            Call::Cast(actor.key(), true),
            Call::Cast(actor.key(), false),
            Call::Policy(summed_balance("70"), NumberInput::Text("60".into()), false),
        ]
    );
    assert!(!actor.can_withdraw("71", false).await.unwrap());
    assert!(actor.can_withdraw("-1", false).await.unwrap());
    assert!(actor.can_withdraw("0", true).await.unwrap());
    assert_eq!(ledger_count().await, 3);
    let stored = jwallet::persistence::find_wallet_by_id(actor.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.record_state().unwrap().attribute("balance"),
        Some(jwallet::records::AttributeValue::Text("10".into()))
    );
}

#[laravel::test(app = app)]
async fn fractional_preflight_recasts_original_actor_after_selected_precision(
    _app: laravel::Application,
) {
    let (actor, policy) = split_fixture().await;
    assert_eq!(actor.decimal_places(), 2);
    assert!(!actor.can_withdraw_float("0.0705").await.unwrap());
    assert_eq!(
        policy.take_calls(),
        vec![
            Call::Cast(actor.key(), true),
            Call::Cast(actor.key(), true),
            Call::Cast(actor.key(), false),
            Call::Policy(summed_balance("70"), NumberInput::Text("71".into()), false),
        ]
    );
    assert!(actor.can_withdraw_float("0.0695").await.unwrap());
    assert_eq!(ledger_count().await, 3);
}

#[laravel::test(app = app)]
async fn direct_preflight_preserves_policy_result_error_and_prior_wallet_save(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let actor = user.wallet().await.unwrap();
    assert!(!actor.exists());
    assert_eq!(wallet_count().await, 0);
    let policy = laravel::resolve::<Policy>().await.unwrap();
    *policy.deny.lock().unwrap() = true;
    assert!(
        !actor.can_withdraw("-1", false).await.unwrap(),
        "selected policy overrides otherwise true default comparison"
    );
    assert!(
        actor.exists(),
        "the preceding save=true cast materializes the pending wallet"
    );
    assert_eq!(wallet_count().await, 1);
    assert_eq!(
        policy.take_calls(),
        vec![
            Call::Cast(None, true),
            Call::Cast(actor.key(), false),
            Call::Policy(summed_balance("0"), NumberInput::Text("-1".into()), false),
        ]
    );
    let failure = Error::runtime("selected direct preflight policy failure");
    *policy.error.lock().unwrap() = Some(failure.clone());
    let actual = actor
        .can_withdraw("1", false)
        .await
        .expect_err("policy failure must propagate");
    assert!(actual.same_instance(&failure));
    assert_eq!(wallet_count().await, 1);
    assert_eq!(ledger_count().await, 0);
}
