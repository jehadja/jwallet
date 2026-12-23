//! Selected sender identity controls aggregate checks before money application.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    Error, ErrorKind,
    cast::{CastService, WalletCast},
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
    math::MathOperations,
    models::{Wallet, WalletTarget},
    preparation::{ConsistencyPolicy, PreparationContext, PreparedTransfer, TransferRequest},
    state::WalletKey,
    transfer::TransferStatus,
    wallet::WalletService,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct Policy {
    replacements: Mutex<Vec<(WalletKey, Arc<Wallet>)>>,
    casts: Mutex<Vec<(Option<WalletKey>, bool)>>,
    potentials: Mutex<Vec<(Option<WalletKey>, String, bool)>>,
    failure: Mutex<Option<(WalletKey, Error)>>,
    record_only: Mutex<bool>,
}
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if let WalletTarget::Wallet(wallet) = target {
            self.casts.lock().unwrap().push((wallet.key(), save));
            if let Some((key, error)) = self.failure.lock().unwrap().as_ref()
                && wallet.key().as_ref() == Some(key)
            {
                return Err(error.clone());
            }
            if let Some((_, selected)) = self
                .replacements
                .lock()
                .unwrap()
                .iter()
                .find(|(key, _)| wallet.key().as_ref() == Some(key))
            {
                return Ok(selected.clone());
            }
        }
        CastService.get_wallet(target, save).await
    }
}
#[async_trait::async_trait]
impl ConsistencyPolicy for Policy {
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

        self.potentials
            .lock()
            .unwrap()
            .push((actor_key.clone(), amount.to_owned(), allow_zero));
        if *self.record_only.lock().unwrap() {
            return Ok(());
        }
        context.default_check_potential_for(request).await
    }
}
struct Identifiers {
    base: IdentifierFactory,
    calls: AtomicUsize,
}
impl IdentifierFactoryService for Identifiers {
    fn generate(&self) -> Result<String, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.base.generate()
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
            s.singleton(async |s| {
                Ok(Identifiers {
                    base: IdentifierFactory::new(
                        s.resolve::<dyn jwallet::clock::ClockService>().await?,
                        s.resolve::<IdentifierSequence>().await?,
                    ),
                    calls: AtomicUsize::new(0),
                })
            });
            s.singleton_as(async |s| {
                Ok(s.resolve::<Identifiers>().await? as Arc<dyn IdentifierFactoryService>)
            });
        })
        .create()
}
fn key(wallet: &Wallet) -> i64 {
    match wallet.key().unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual integer SQL key"),
    }
}
async fn balance(wallet: &Wallet) -> String {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(key(wallet)))
        .value::<String>("balance")
        .await
        .unwrap()
        .unwrap()
}
async fn counts() -> (u64, u64) {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    (
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
    )
}
struct Fixture {
    a: Arc<Wallet>,
    b: Arc<Wallet>,
    selected: Arc<Wallet>,
    later: Arc<Wallet>,
    transfers: Vec<PreparedTransfer>,
}
async fn fixture(selected_balance: i64) -> Fixture {
    let mut wallets = Vec::new();
    for amount in [100, 100, selected_balance, 30, 1] {
        let buyer = BuyerFactory::create().await.unwrap();
        buyer.deposit(amount).await.unwrap();
        let wallet = buyer.wallet().await.unwrap();
        assert_eq!(balance(&wallet).await, amount.to_string());
        wallets.push(wallet);
    }
    let a = wallets[0].clone();
    let b = wallets[1].clone();
    let selected = wallets[2].clone();
    let later = wallets[3].clone();
    assert_ne!(a.uuid(), b.uuid());
    assert_ne!(a.uuid(), selected.uuid());
    assert_ne!(b.uuid(), selected.uuid());
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let math = laravel::resolve::<dyn MathOperations>().await.unwrap();
    let context = PreparationContext::new(&service, &*math);
    let mut transfers = Vec::new();
    for sender in [&a, &b] {
        let dto = context
            .default_transfer(TransferRequest {
                from: WalletTarget::Wallet(sender),
                to: WalletTarget::Wallet(&wallets[4]),
                wallets: Some((sender.clone(), wallets[4].clone())),
                status: TransferStatus::Transfer,
                amount: 10.into(),
                extra: None,
            })
            .await
            .unwrap();
        assert_eq!(
            math.compare(dto.withdraw.amount.clone(), (-10).into())
                .unwrap(),
            0
        );
        transfers.push(dto);
    }
    let policy = laravel::resolve::<Policy>().await.unwrap();
    *policy.replacements.lock().unwrap() = vec![
        (a.key().unwrap(), selected.clone()),
        (b.key().unwrap(), selected.clone()),
    ];
    policy.casts.lock().unwrap().clear();
    policy.potentials.lock().unwrap().clear();
    Fixture {
        a,
        b,
        selected,
        later,
        transfers,
    }
}

#[laravel::test(app=app)]
async fn overlapping_selected_senders_share_the_full_amount_and_reject_before_writes(
    _app: laravel::Application,
) {
    let f = fixture(15).await;
    let before = counts().await;
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let generated = ids.calls.load(Ordering::SeqCst);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let math = laravel::resolve::<dyn MathOperations>().await.unwrap();
    let actual = PreparationContext::new(&service, &*math)
        .default_check_transfers(&f.transfers)
        .await
        .expect_err("two selected withdrawals of10 must exceed the actual selected15");
    assert_eq!(actual.kind(), ErrorKind::InsufficientFunds);
    assert_eq!(actual.code(), "16");
    assert_eq!(counts().await, before);
    assert_eq!(ids.calls.load(Ordering::SeqCst), generated);
    assert_eq!(balance(&f.a).await, "100");
    assert_eq!(balance(&f.b).await, "100");
    assert_eq!(balance(&f.selected).await, "15");
}

#[laravel::test(app=app)]
async fn duplicate_selected_wallets_each_recheck_total_and_recast_the_selected_input(
    _app: laravel::Application,
) {
    let f = fixture(5).await;
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy
        .replacements
        .lock()
        .unwrap()
        .push((f.selected.key().unwrap(), f.later.clone()));
    let before = counts().await;
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let math = laravel::resolve::<dyn MathOperations>().await.unwrap();
    PreparationContext::new(&service, &*math)
        .default_check_transfers(&f.transfers)
        .await
        .unwrap();
    assert_eq!(
        *policy.potentials.lock().unwrap(),
        vec![
            (f.selected.key(), format!("20.{}", "0".repeat(64)), false),
            (f.selected.key(), format!("20.{}", "0".repeat(64)), false)
        ]
    );
    assert_eq!(
        *policy.casts.lock().unwrap(),
        vec![
            (f.a.key(), false),
            (f.b.key(), false),
            (f.selected.key(), false),
            (f.later.key(), false),
            (f.selected.key(), false),
            (f.later.key(), false)
        ]
    );
    assert_eq!(counts().await, before);
    assert_eq!(balance(&f.selected).await, "5");
    assert_eq!(balance(&f.later).await, "30");
}

#[laravel::test(app=app)]
async fn first_pass_selected_cast_failure_keeps_identity_before_any_potential_or_effect(
    _app: laravel::Application,
) {
    let f = fixture(15).await;
    let policy = laravel::resolve::<Policy>().await.unwrap();
    let marker = Error::runtime("actual second sender cast failure");
    *policy.failure.lock().unwrap() = Some((f.b.key().unwrap(), marker.clone()));
    *policy.record_only.lock().unwrap() = true;
    let before = counts().await;
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let generated = ids.calls.load(Ordering::SeqCst);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let math = laravel::resolve::<dyn MathOperations>().await.unwrap();
    let actual = PreparationContext::new(&service, &*math)
        .default_check_transfers(&f.transfers)
        .await
        .expect_err("selected sender cast must be called before potential policy");
    assert!(actual.same_instance(&marker));
    assert_eq!(
        *policy.casts.lock().unwrap(),
        vec![(f.a.key(), false), (f.b.key(), false)]
    );
    assert!(policy.potentials.lock().unwrap().is_empty());
    assert_eq!(counts().await, before);
    assert_eq!(ids.calls.load(Ordering::SeqCst), generated);
    assert_eq!(balance(&f.a).await, "100");
    assert_eq!(balance(&f.b).await, "100");
}
