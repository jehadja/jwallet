//! Real-SQL configured preparation, extraction and selected application semantics.
use crate::support::{
    buyers::{Buyer, BuyerFactory},
    items::{Item, ItemFactory},
};
use jwallet::{
    Error, ErrorKind, MinorAmount,
    cast::{CastService, WalletCast},
    events::TransactionCreatedEvent,
    gift::GiftService,
    models::{HolderRef, Transaction, TransactionType, Wallet, WalletOwner, WalletTarget},
    preparation::{
        PreparationContext, PreparedTransfer, TransactionRequest, TransferRequest,
        WalletPreparation,
    },
    product::{Customer, Product},
    records::{AttributeValue as A, Attributes},
    repository::{SqlTransactionRepository, TransactionRepository},
    state::WalletKey,
    transform::{
        DefaultTransactionDtoTransformer, TransactionDto, TransactionDtoContract,
        TransactionDtoTransformer,
    },
    wallet::WalletService,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Pass,
    GiftUnconfirmed,
    GiftStoredAmount,
    GiftRedirect,
    GiftFinalProduct,
    TransferSelection,
    TransferFinalError,
}
struct Routes {
    payer: Arc<Wallet>,
    apply: Arc<Wallet>,
    final_from: Arc<Wallet>,
    recipient: Arc<Wallet>,
    product: Arc<Wallet>,
    final_product: Arc<Wallet>,
}
struct State {
    mode: Mutex<Mode>,
    routes: Mutex<Option<Routes>>,
    inserted: AtomicUsize,
    prepared: AtomicBool,
    sender_casts: AtomicUsize,
    recipient_seen: AtomicBool,
    metadata_phases: Mutex<Vec<usize>>,
    events: AtomicUsize,
    marker: Error,
}
impl Default for State {
    fn default() -> Self {
        Self {
            mode: Mutex::new(Mode::Pass),
            routes: Mutex::new(None),
            inserted: AtomicUsize::new(0),
            prepared: AtomicBool::new(false),
            sender_casts: AtomicUsize::new(0),
            recipient_seen: AtomicBool::new(false),
            metadata_phases: Mutex::new(vec![]),
            events: AtomicUsize::new(0),
            marker: Error::runtime("actual final-link selected cast failure"),
        }
    }
}
impl State {
    fn mode(&self) -> Mode {
        *self.mode.lock().unwrap()
    }
    fn activate(&self, mode: Mode, routes: Routes) {
        *self.routes.lock().unwrap() = Some(routes);
        *self.mode.lock().unwrap() = mode;
        self.inserted.store(0, Ordering::SeqCst);
        self.prepared.store(false, Ordering::SeqCst);
        self.sender_casts.store(0, Ordering::SeqCst);
        self.recipient_seen.store(false, Ordering::SeqCst);
        self.events.store(0, Ordering::SeqCst);
        self.metadata_phases.lock().unwrap().clear();
    }
}
struct Policy(Arc<State>);
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        let mode = self.0.mode();
        {
            let routes = self.0.routes.lock().unwrap();
            if let Some(r) = routes.as_ref() {
                let payer = match target {
                    WalletTarget::Wallet(w) => w.key() == r.payer.key(),
                    WalletTarget::Holder(owner) => {
                        owner.holder_ref().kind == r.payer.holder_type()
                            && owner.model_key() == r.payer.holder_key()
                    }
                };
                if mode == Mode::GiftRedirect && payer && self.0.inserted.load(Ordering::SeqCst) > 0
                {
                    return Ok(r.apply.clone());
                }
                if self.0.prepared.load(Ordering::SeqCst)
                    && payer
                    && matches!(mode, Mode::TransferSelection | Mode::TransferFinalError)
                {
                    let call = self.0.sender_casts.fetch_add(1, Ordering::SeqCst);
                    if mode == Mode::TransferFinalError {
                        if call == 1 {
                            return Err(self.0.marker.clone());
                        }
                        return Ok(r.apply.clone());
                    }
                    if mode == Mode::TransferSelection {
                        return Ok(if call == 0 {
                            r.apply.clone()
                        } else {
                            r.final_from.clone()
                        });
                    }
                }
                if mode == Mode::GiftFinalProduct {
                    if matches!(target, WalletTarget::Wallet(w) if w.key() == r.recipient.key()) {
                        self.0.recipient_seen.store(true, Ordering::SeqCst);
                    }
                    let product = match target {
                        WalletTarget::Wallet(w) => w.key() == r.product.key(),
                        WalletTarget::Holder(owner) => {
                            owner.holder_ref().kind == r.product.holder_type()
                                && owner.model_key() == r.product.holder_key()
                        }
                    };
                    if product && self.0.recipient_seen.load(Ordering::SeqCst) {
                        return Ok(r.final_product.clone());
                    }
                }
            }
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
        let mut dto = context.default_transaction(request).await?;
        if dto.transaction_type == TransactionType::Withdraw {
            if self.0.mode() == Mode::GiftUnconfirmed {
                dto.confirmed = false;
            }
            if self.0.mode() == Mode::GiftRedirect {
                dto.wallet_id = id(&self.0.routes.lock().unwrap().as_ref().unwrap().apply);
            }
        }
        Ok(dto)
    }
    async fn transfer(
        &self,
        context: &PreparationContext<'_>,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        let mut dto = context.default_transfer(request).await?;
        if matches!(
            self.0.mode(),
            Mode::TransferSelection | Mode::TransferFinalError
        ) {
            dto.withdraw.wallet_id = id(&self.0.routes.lock().unwrap().as_ref().unwrap().apply);
        }
        self.0.prepared.store(true, Ordering::SeqCst);
        Ok(dto)
    }
}
impl TransactionDtoTransformer for Policy {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<Attributes, Error> {
        let mut attributes = DefaultTransactionDtoTransformer.extract(dto)?;
        if self.0.mode() == Mode::GiftStoredAmount {
            let value = if dto.transaction_type() == TransactionType::Withdraw {
                "-99"
            } else {
                "77"
            };
            attributes
                .iter_mut()
                .find(|(name, _)| name == "amount")
                .unwrap()
                .1 = A::Text(value.into());
        }
        Ok(attributes)
    }
}
#[async_trait::async_trait]
impl TransactionRepository for Policy {
    async fn insert_one(
        &self,
        dto: &dyn TransactionDtoContract,
    ) -> Result<Arc<Transaction>, Error> {
        let actual = SqlTransactionRepository.insert_one(dto).await?;
        self.0.inserted.fetch_add(1, Ordering::SeqCst);
        Ok(actual)
    }
}
struct Goods {
    item: Item,
    state: Arc<State>,
}
impl WalletOwner for Goods {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        self.item.holder_ref()
    }
}
#[async_trait::async_trait]
impl Product for Goods {
    async fn amount_product(&self, _: &dyn Customer) -> Result<MinorAmount, Error> {
        Ok(10.into())
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        self.state
            .metadata_phases
            .lock()
            .unwrap()
            .push(self.state.inserted.load(Ordering::SeqCst));
        None
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(State::default()));
            s.singleton(async |s| Ok(Policy(s.resolve::<State>().await?)));
            s.singleton_as(async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletCast>));
            s.singleton_as(
                async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletPreparation>),
            );
            s.singleton_as(async |s| {
                Ok(s.resolve::<Policy>().await? as Arc<dyn TransactionDtoTransformer>)
            });
            s.singleton_as(async |s| {
                Ok(s.resolve::<Policy>().await? as Arc<dyn TransactionRepository>)
            });
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |_: laravel::event::Event<TransactionCreatedEvent>| {
                laravel::resolve::<State>()
                    .await?
                    .events
                    .fetch_add(1, Ordering::SeqCst);
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
fn id(wallet: &Wallet) -> i64 {
    match wallet.key().unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual integer wallet id"),
    }
}
async fn raw(wallet: &Wallet) -> String {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(id(wallet)))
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
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
    )
}
async fn named(owner: &dyn jwallet::models::ModelOwner, name: &str) -> Arc<Wallet> {
    let w = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .create_wallet(
            owner,
            vec![
                ("name".into(), A::Text(name.into())),
                ("slug".into(), A::Text(name.into())),
            ],
        )
        .await
        .unwrap();
    w.deposit(100, None, true).await.unwrap();
    w
}
struct Fixture {
    buyer: Buyer,
    goods: Goods,
    payer: Arc<Wallet>,
    apply: Arc<Wallet>,
    final_from: Arc<Wallet>,
    recipient: Arc<Wallet>,
    product: Arc<Wallet>,
    final_product: Arc<Wallet>,
    state: Arc<State>,
}
async fn fixture(mode: Mode) -> Fixture {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let payer = buyer.wallet().await.unwrap();
    let apply = named(&buyer, "apply-selected").await;
    let final_from = named(&buyer, "link-selected").await;
    let child = BuyerFactory::create().await.unwrap();
    child.deposit(1).await.unwrap();
    let recipient = child.wallet().await.unwrap();
    let item = ItemFactory::create("gift-policy", 10, 100).await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let product = service.wallet_for(&item).await.unwrap();
    product.deposit(1, None, true).await.unwrap();
    let final_product = named(&item, "final-product").await;
    assert_eq!(raw(&payer).await, "100");
    assert_eq!(raw(&apply).await, "100");
    assert_eq!(raw(&product).await, "1");
    let state: Arc<State> = laravel::resolve::<State>().await.unwrap().into();
    let routes = Routes {
        payer: payer.clone(),
        apply: apply.clone(),
        final_from: final_from.clone(),
        recipient: recipient.clone(),
        product: product.clone(),
        final_product: final_product.clone(),
    };
    state.activate(mode, routes);
    Fixture {
        buyer,
        goods: Goods {
            item,
            state: state.clone(),
        },
        payer,
        apply,
        final_from,
        recipient,
        product,
        final_product,
        state,
    }
}

#[laravel::test(app=app)]
async fn gift_unconfirmed_prepared_withdrawal_does_not_change_payer_balance(
    _app: laravel::Application,
) {
    let f = fixture(Mode::GiftUnconfirmed).await;
    let transfer = GiftService
        .gift(
            &f.buyer,
            WalletTarget::Wallet(&f.recipient),
            &f.goods,
            false,
        )
        .await
        .unwrap();
    assert_eq!(raw(&f.payer).await, "100");
    assert_eq!(raw(&f.product).await, "11");
    assert!(!transfer.withdraw().await.unwrap().unwrap().confirmed());
    assert_eq!(*f.state.metadata_phases.lock().unwrap(), vec![0, 1]);
}
#[laravel::test(app=app)]
async fn gift_balance_uses_prepared_dto_amounts_instead_of_transformed_sql_amounts(
    _app: laravel::Application,
) {
    let f = fixture(Mode::GiftStoredAmount).await;
    let transfer = GiftService
        .gift(
            &f.buyer,
            WalletTarget::Wallet(&f.recipient),
            &f.goods,
            false,
        )
        .await
        .unwrap();
    assert_eq!(raw(&f.payer).await, "90");
    assert_eq!(raw(&f.product).await, "11");
    assert_eq!(transfer.withdraw().await.unwrap().unwrap().amount(), "-99");
    assert_eq!(transfer.deposit().await.unwrap().unwrap().amount(), "77");
    assert_eq!(*f.state.metadata_phases.lock().unwrap(), vec![0, 1]);
}
#[laravel::test(app=app)]
async fn gift_keeps_prepared_wallet_id_and_selects_apply_wallet_after_insert(
    _app: laravel::Application,
) {
    let f = fixture(Mode::GiftRedirect).await;
    let transfer = GiftService
        .gift(
            &f.buyer,
            WalletTarget::Wallet(&f.recipient),
            &f.goods,
            false,
        )
        .await
        .unwrap();
    assert_eq!(raw(&f.payer).await, "100");
    assert_eq!(raw(&f.apply).await, "90");
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().wallet_key(),
        f.apply.key()
    );
}
#[laravel::test(app=app)]
async fn transfer_selects_application_wallets_then_reselects_final_link_wallets(
    _app: laravel::Application,
) {
    let f = fixture(Mode::TransferSelection).await;
    let transfer = f
        .payer
        .force_transfer(WalletTarget::Wallet(&f.product), 10, None)
        .await
        .unwrap();
    assert_eq!(raw(&f.payer).await, "100");
    assert_eq!(raw(&f.apply).await, "90");
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().wallet_key(),
        f.apply.key()
    );
    assert_eq!(transfer.from_key(), f.final_from.key());
    assert!(Arc::ptr_eq(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .unwrap()
            .record_state()
            .unwrap(),
        f.final_from.record_state().unwrap()
    ));
    assert_eq!(f.state.sender_casts.load(Ordering::SeqCst), 2);
}
#[laravel::test(app=app)]
async fn transfer_final_link_cast_failure_rolls_back_legs_balances_and_events(
    _app: laravel::Application,
) {
    let f = fixture(Mode::TransferFinalError).await;
    let before = counts().await;
    let actual = match f
        .payer
        .force_transfer(WalletTarget::Wallet(&f.product), 10, None)
        .await
    {
        Err(e) => e,
        Ok(_) => panic!("final-link cast failure ignored"),
    };
    assert_eq!(actual.kind(), ErrorKind::TransactionFailed);
    assert_eq!(actual.code(), "1024");
    assert!(actual.previous().unwrap().same_instance(&f.state.marker));
    assert_eq!(counts().await, before);
    assert_eq!(raw(&f.payer).await, "100");
    assert_eq!(raw(&f.product).await, "1");
    assert_eq!(f.state.events.load(Ordering::SeqCst), 0);
}
#[laravel::test(app=app)]
async fn gift_reselects_product_for_final_link_after_resolving_recipient(
    _app: laravel::Application,
) {
    let f = fixture(Mode::GiftFinalProduct).await;
    let transfer = GiftService
        .gift(
            &f.buyer,
            WalletTarget::Wallet(&f.recipient),
            &f.goods,
            false,
        )
        .await
        .unwrap();
    assert!(f.state.recipient_seen.load(Ordering::SeqCst));
    assert_eq!(transfer.to_key(), f.final_product.key());
    assert_eq!(
        transfer.deposit().await.unwrap().unwrap().wallet_key(),
        f.product.key()
    );
    assert_eq!(raw(&f.product).await, "11");
    assert_eq!(raw(&f.final_product).await, "100");
    assert_eq!(*f.state.metadata_phases.lock().unwrap(), vec![0, 1]);
}

#[laravel::test(app=app)]
async fn default_gift_preserves_repository_unloaded_relations(_app: laravel::Application) {
    let f = fixture(Mode::Pass).await;
    let transfer = GiftService
        .gift(
            &f.buyer,
            WalletTarget::Wallet(&f.recipient),
            &f.goods,
            false,
        )
        .await
        .unwrap();
    for relation in ["deposit", "withdraw", "from", "to"] {
        assert!(
            !transfer.relation_loaded(relation),
            "default gift must not attach {relation}"
        );
    }
    assert_eq!(raw(&f.payer).await, "90");
    assert_eq!(raw(&f.product).await, "11");
}
