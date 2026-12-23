//! Original-actor operation entry phases, stopping at actual configured failures.
//! Pinned HasWallet transfer/forceTransfer and CanExchange forceExchange.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind, ErrorOrigin, NumberInput,
    cast::{CastService, WalletCast},
    config::WalletTables,
    models::{Wallet, WalletTarget},
    preparation::{
        ConsistencyPolicy, PreparationContext, PreparedTransfer, TransferRequest, WalletPreparation,
    },
    pricing::{TaxPolicy, TaxService},
    state::WalletKey,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
enum Call {
    Cast(Option<WalletKey>, bool),
    Potential(Option<WalletKey>, String, bool),
    Prepare(Option<WalletKey>, Option<WalletKey>, bool, NumberInput),
    Tax(Option<WalletKey>, NumberInput),
}
struct Hooks {
    replacement: Mutex<Option<(WalletKey, Arc<Wallet>)>>,
    calls: Mutex<Vec<Call>>,
    mode: Mutex<u8>,
    error: Error,
}
impl Default for Hooks {
    fn default() -> Self {
        Self {
            replacement: Mutex::new(None),
            calls: Mutex::new(vec![]),
            mode: Mutex::new(0),
            error: Error::from_parts(
                ErrorKind::AmountInvalid,
                "actual selected entry-policy failure",
                "1",
                ErrorOrigin::Package,
                None,
            ),
        }
    }
}
fn target_key(target: WalletTarget<'_>) -> Option<WalletKey> {
    match target {
        WalletTarget::Wallet(w) => w.key(),
        WalletTarget::Holder(owner) => owner.holder_ref().key.clone(),
    }
}
#[async_trait::async_trait]
impl WalletCast for Hooks {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Cast(target_key(target), save));
        if let WalletTarget::Wallet(wallet) = target
            && let Some((actor, selected)) = self.replacement.lock().unwrap().as_ref()
            && wallet.key().as_ref() == Some(actor)
        {
            return Ok(selected.clone());
        }
        CastService.get_wallet(target, save).await
    }
}
#[async_trait::async_trait]
impl ConsistencyPolicy for Hooks {
    async fn check_potential(
        &self,
        context: &PreparationContext<'_>,
        request: jwallet::preparation::PotentialRequest<'_>,
    ) -> Result<(), Error> {
        let amount = request.amount;
        let allow_zero = request.allow_zero;
        let actor_key = match request.actor {
            WalletTarget::Wallet(wallet) => wallet.key(),
            WalletTarget::Holder(owner) => owner.model_key(),
        };

        self.calls.lock().unwrap().push(Call::Potential(
            actor_key.clone(),
            amount.into(),
            allow_zero,
        ));
        if *self.mode.lock().unwrap() == 1 {
            return Err(self.error.clone());
        }
        context.default_check_potential_for(request).await
    }
}
#[async_trait::async_trait]
impl WalletPreparation for Hooks {
    async fn transfer(
        &self,
        context: &PreparationContext<'_>,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        self.calls.lock().unwrap().push(Call::Prepare(
            target_key(request.from),
            target_key(request.to),
            request.wallets.is_some(),
            request.amount.clone(),
        ));
        if *self.mode.lock().unwrap() == 2 {
            return Err(self.error.clone());
        }
        context.default_transfer(request).await
    }
}
#[async_trait::async_trait]
impl TaxPolicy for Hooks {
    async fn get_fee(
        &self,
        wallet: WalletTarget<'_>,
        amount: NumberInput,
    ) -> Result<String, Error> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Tax(target_key(wallet), amount.clone()));
        if *self.mode.lock().unwrap() == 3 {
            return Err(self.error.clone());
        }
        TaxService.get_fee(wallet, amount).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Hooks::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Hooks>().await? as Arc<dyn WalletCast>));
            s.singleton_as(async |s| Ok(s.resolve::<Hooks>().await? as Arc<dyn ConsistencyPolicy>));
            s.singleton_as(async |s| Ok(s.resolve::<Hooks>().await? as Arc<dyn WalletPreparation>));
            s.singleton_as(async |s| Ok(s.resolve::<Hooks>().await? as Arc<dyn TaxPolicy>));
        })
        .create()
}
async fn fixture(mode: u8) -> (Arc<Wallet>, Arc<Wallet>, Arc<Wallet>, Arc<Hooks>) {
    let mut wallets = vec![];
    for amount in [100, 200, 3] {
        let owner = UserFactory::create().await.unwrap();
        owner.deposit(amount).await.unwrap();
        wallets.push(owner.wallet().await.unwrap());
    }
    let hooks = laravel::resolve::<Hooks>().await.unwrap();
    *hooks.replacement.lock().unwrap() = Some((wallets[0].key().unwrap(), wallets[1].clone()));
    *hooks.mode.lock().unwrap() = mode;
    hooks.calls.lock().unwrap().clear();
    (
        wallets[0].clone(),
        wallets[1].clone(),
        wallets[2].clone(),
        hooks.into(),
    )
}
async fn assert_no_money_changes(wallets: [&Wallet; 3]) {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
    for (wallet, expected) in wallets.into_iter().zip(["100", "200", "3"]) {
        let id = match wallet.key() {
            Some(WalletKey::Integer(id)) => id,
            _ => panic!("persisted integer key"),
        };
        assert_eq!(
            laravel::db::table(tables.physical(&tables.wallet))
                .filter(laravel::db::col("id").eq(id))
                .value::<String>("balance")
                .await
                .unwrap()
                .unwrap(),
            expected
        );
    }
}
fn actual_error<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("the selected entry hook must fail before money application"),
    }
}

#[laravel::test(app = app)]
async fn normal_transfer_potential_receives_original_actor_after_only_atomic_selection(
    _app: laravel::Application,
) {
    let (a, b, receiver, hooks) = fixture(1).await;
    let actual = actual_error(
        a.transfer(WalletTarget::Wallet(&receiver), "10", None)
            .await,
    );
    assert!(actual.same_instance(&hooks.error));
    assert_eq!(
        *hooks.calls.lock().unwrap(),
        vec![
            Call::Cast(a.key(), true),
            Call::Potential(a.key(), "10".into(), false)
        ]
    );
    assert_no_money_changes([&a, &b, &receiver]).await;
}

#[laravel::test(app = app)]
async fn force_transfer_preparation_runs_before_any_extra_sender_selection(
    _app: laravel::Application,
) {
    let (a, b, receiver, hooks) = fixture(2).await;
    let actual = actual_error(
        a.force_transfer(WalletTarget::Wallet(&receiver), "10", None)
            .await,
    );
    assert!(actual.same_instance(&hooks.error));
    assert_eq!(
        *hooks.calls.lock().unwrap(),
        vec![
            Call::Cast(a.key(), true),
            Call::Prepare(
                a.key(),
                receiver.key(),
                false,
                NumberInput::Text("10".into())
            )
        ]
    );
    assert_no_money_changes([&a, &b, &receiver]).await;
}

#[laravel::test(app = app)]
async fn force_exchange_tax_failure_precedes_sender_currency_selection(_app: laravel::Application) {
    let (a, b, receiver, hooks) = fixture(3).await;
    let actual = actual_error(
        a.force_exchange(WalletTarget::Wallet(&receiver), "10", None)
            .await,
    );
    assert!(actual.same_instance(&hooks.error));
    assert_eq!(
        *hooks.calls.lock().unwrap(),
        vec![
            Call::Cast(a.key(), true),
            Call::Tax(receiver.key(), NumberInput::Text("10".into()))
        ]
    );
    assert_no_money_changes([&a, &b, &receiver]).await;
}
