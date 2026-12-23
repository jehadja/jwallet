//! Minor batch preparation must precede a second/default selected-wallet lookup.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    Error,
    api::{AmountUnit, TransactionCommand, TransactionQueryHandler},
    cast::{CastService, WalletCast},
    models::{TransactionType, Wallet, WalletTarget},
    preparation::{PreparationContext, TransactionRequest, WalletPreparation},
    state::WalletKey,
    transform::TransactionDto,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
struct Policy {
    active: AtomicBool,
    casts: AtomicUsize,
    preparations: AtomicUsize,
    context: Mutex<Option<Option<WalletKey>>>,
    prepare_error: Error,
    extra_cast_error: Error,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            casts: AtomicUsize::new(0),
            preparations: AtomicUsize::new(0),
            context: Mutex::new(None),
            prepare_error: Error::runtime("selected preparation stops before default lookup"),
            extra_cast_error: Error::runtime("unwanted pre-policy second selection"),
        }
    }
}
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if self.active.load(Ordering::SeqCst)
            && matches!(target, WalletTarget::Wallet(_))
            && self.casts.fetch_add(1, Ordering::SeqCst) > 0
        {
            return Err(self.extra_cast_error.clone());
        }
        CastService.get_wallet(target, save).await
    }
}
#[async_trait::async_trait]
impl WalletPreparation for Policy {
    async fn transaction(
        &self,
        context: &PreparationContext<'_>,
        request: TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        if self.active.load(Ordering::SeqCst) {
            self.preparations.fetch_add(1, Ordering::SeqCst);
            *self.context.lock().unwrap() = Some(request.wallet.key());
            return Err(self.prepare_error.clone());
        }
        context.default_transaction(request).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Policy::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletCast>));
            s.singleton_as(
                async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletPreparation>),
            );
        })
        .create()
}
#[laravel::test(app=app)]
async fn selected_minor_batch_preparation_uses_first_context_before_another_cast(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    let before = laravel::db::table(tables.physical(&tables.transaction))
        .count()
        .await
        .unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.casts.store(0, Ordering::SeqCst);
    policy.preparations.store(0, Ordering::SeqCst);
    policy.active.store(true, Ordering::SeqCst);
    let actual = match TransactionQueryHandler
        .apply(vec![TransactionCommand {
            kind: TransactionType::Deposit,
            target: WalletTarget::Wallet(&wallet),
            amount: 5.into(),
            unit: AmountUnit::Minor,
            meta: None,
            confirmed: true,
            uuid: None,
        }])
        .await
    {
        Err(error) => error,
        Ok(_) => panic!("selected preparation failure ignored"),
    };
    assert!(actual.same_instance(&policy.prepare_error));
    assert_eq!(policy.casts.load(Ordering::SeqCst), 1);
    assert_eq!(policy.preparations.load(Ordering::SeqCst), 1);
    assert_eq!(*policy.context.lock().unwrap(), Some(wallet.key()));
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        before
    );
}
