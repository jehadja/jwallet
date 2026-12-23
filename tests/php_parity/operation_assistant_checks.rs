//! Actual SQL effects must consume the selected operation assistant before repository IO.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    Error, ErrorKind, Metadata,
    api::{AmountUnit, TransactionCommand, TransactionQueryHandler},
    assistant::{DefaultOperationAssistant, OperationAssistant, OperationDto, WalletSelection},
    basket::{BasketContract, BasketDto},
    events::BalanceUpdatedEvent,
    models::{Transaction, TransactionType, Wallet, WalletTarget},
    product::Product,
    repository::{SqlTransactionRepository, TransactionRepository},
    state::WalletKey,
    transform::{TransactionDto, TransactionDtoContract},
};
use std::sync::{Arc, Mutex};
#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    None,
    Sums42,
    SumsError,
    UuidsReverse,
    UuidsError,
    Wallets,
    WalletsError,
    Meta,
    MetaError,
}
struct State {
    mode: Mutex<Mode>,
    calls: Mutex<Vec<String>>,
    replacement: Mutex<Option<Arc<Wallet>>>,
    balances: Mutex<Vec<(i64, String)>>,
    marker: Error,
}
impl Default for State {
    fn default() -> Self {
        Self {
            mode: Mutex::new(Mode::None),
            calls: Mutex::new(vec![]),
            replacement: Mutex::new(None),
            balances: Mutex::new(vec![]),
            marker: Error::runtime("actual configured operation assistant failure"),
        }
    }
}
impl State {
    fn mode(&self) -> Mode {
        *self.mode.lock().unwrap()
    }
    fn reset(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
        self.calls.lock().unwrap().clear();
        self.balances.lock().unwrap().clear();
    }
    fn record(&self, call: String) {
        if self.mode() != Mode::None {
            self.calls.lock().unwrap().push(call);
        }
    }
}
struct Hook {
    default: Arc<DefaultOperationAssistant>,
    state: Arc<State>,
}
#[async_trait::async_trait]
impl OperationAssistant for Hook {
    async fn wallets(&self, objects: &[WalletTarget<'_>]) -> Result<WalletSelection, Error> {
        self.state.record("wallets".into());
        if self.state.mode() == Mode::WalletsError {
            return Err(self.state.marker.clone());
        }
        let mut selected = self.default.wallets(objects).await?;
        if self.state.mode() == Mode::Wallets {
            let wallet = self.state.replacement.lock().unwrap().clone().unwrap();
            selected.wallets = vec![(id(&wallet), wallet)];
        }
        Ok(selected)
    }
    fn sums(&self, objects: &[&dyn TransactionDtoContract]) -> Result<Vec<(i64, String)>, Error> {
        self.state.record("sums".into());
        if self.state.mode() == Mode::SumsError {
            return Err(self.state.marker.clone());
        }
        if self.state.mode() == Mode::Sums42 {
            return Ok(vec![(objects[0].wallet_id(), "42".into())]);
        }
        self.default.sums(objects)
    }
    fn uuids(&self, objects: &[OperationDto<'_>]) -> Result<Vec<String>, Error> {
        self.state.record("uuids".into());
        if self.state.mode() == Mode::UuidsError {
            return Err(self.state.marker.clone());
        }
        let mut actual = self.default.uuids(objects)?;
        if self.state.mode() == Mode::UuidsReverse {
            actual.reverse();
        }
        Ok(actual)
    }
    fn meta(
        &self,
        basket: &dyn BasketContract,
        product: &dyn Product,
    ) -> Result<Option<Metadata>, Error> {
        self.state.record("meta".into());
        if self.state.mode() == Mode::MetaError {
            return Err(self.state.marker.clone());
        }
        if self.state.mode() == Mode::Meta {
            return Ok(Some(
                serde_json::json!({"assistant":"actual selected metadata"}),
            ));
        }
        self.default.meta(basket, product)
    }
}
struct Repository(Arc<State>);
#[async_trait::async_trait]
impl TransactionRepository for Repository {
    async fn insert_one(
        &self,
        dto: &dyn TransactionDtoContract,
    ) -> Result<Arc<Transaction>, Error> {
        self.0.record("one".into());
        SqlTransactionRepository.insert_one(dto).await
    }
    async fn insert(&self, objects: &[&dyn TransactionDtoContract]) -> Result<(), Error> {
        self.0.record("insert".into());
        SqlTransactionRepository.insert(objects).await
    }
    async fn find_by_uuids(&self, ids: &[String]) -> Result<Vec<Arc<Transaction>>, Error> {
        self.0.record(format!("find:{}", ids.join(",")));
        SqlTransactionRepository.find_by_uuids(ids).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.instance(State::default());
            services.singleton_as(async |app| {
                Ok(Arc::new(Hook {
                    default: app.resolve::<DefaultOperationAssistant>().await?,
                    state: app.resolve::<State>().await?,
                }) as Arc<dyn OperationAssistant>)
            });
            services.singleton_as(async |app| {
                Ok(Arc::new(Repository(app.resolve::<State>().await?))
                    as Arc<dyn TransactionRepository>)
            });
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                let state = laravel::resolve::<State>().await?;
                if state.mode() != Mode::None {
                    state
                        .balances
                        .lock()
                        .unwrap()
                        .push((event.wallet_id, event.balance.clone()));
                }
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
fn id(wallet: &Wallet) -> i64 {
    match wallet.key().unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual integer model key"),
    }
}
async fn wallet() -> Arc<Wallet> {
    let buyer = BuyerFactory::create().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    wallet.save().await.unwrap();
    wallet
}
async fn persisted(wallet: &Wallet) -> String {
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
async fn transactions() -> u64 {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.transaction))
        .count()
        .await
        .unwrap()
}
fn command<'a>(wallet: &'a Wallet, amount: i64, uuid: &str) -> TransactionCommand<'a> {
    TransactionCommand {
        kind: TransactionType::Deposit,
        target: WalletTarget::Wallet(wallet),
        amount: amount.into(),
        unit: AmountUnit::Minor,
        meta: None,
        confirmed: true,
        uuid: Some(uuid.into()),
    }
}
fn failed<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("actual configured assistant error was ignored"),
    }
}
const A: &str = "018bcfe5-6800-7000-8000-00000000aa01";
const B: &str = "018bcfe5-6800-7000-8000-00000000aa02";
#[laravel::test(app=app)]
async fn selected_sums_before_repository_drive_balance_cache_sql_and_event_with_original_dto_amount(
    _app: laravel::Application,
) {
    let wallet = wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Sums42);
    let actual = wallet.deposit(10, None, true).await.unwrap();
    assert_eq!(actual.amount(), "10");
    assert_eq!(&*state.calls.lock().unwrap(), &["sums", "one"]);
    assert_eq!(wallet.balance().await.unwrap(), "42");
    assert_eq!(persisted(&wallet).await, "42");
    assert_eq!(
        &*state.balances.lock().unwrap(),
        &[(id(&wallet), "42".into())]
    );
}
#[laravel::test(app=app)]
async fn sums_error_precedes_any_repository_operation_and_keeps_same_cause(
    _app: laravel::Application,
) {
    let wallet = wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::SumsError);
    let error = failed(wallet.deposit(10, None, true).await);
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&state.marker));
    assert_eq!(&*state.calls.lock().unwrap(), &["sums"]);
    assert_eq!(transactions().await, 0);
    assert_eq!(persisted(&wallet).await, "0");
}
#[laravel::test(app=app)]
async fn uuid_hook_is_bulk_only_after_insert_and_its_actual_order_reaches_find(
    _app: laravel::Application,
) {
    let wallet = wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    let handler = laravel::resolve::<TransactionQueryHandler>().await.unwrap();
    state.reset(Mode::UuidsReverse);
    handler.apply(vec![command(&wallet, 1, A)]).await.unwrap();
    assert!(
        !state
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call == "uuids")
    );
    assert_eq!(
        state.calls.lock().unwrap().last().map(String::as_str),
        Some("one")
    );
    assert_eq!(transactions().await, 1);
    state.reset(Mode::UuidsReverse);
    handler
        .apply(vec![
            command(&wallet, 2, B),
            command(&wallet, 3, "018bcfe5-6800-7000-8000-00000000aa03"),
        ])
        .await
        .unwrap();
    assert_eq!(
        state.calls.lock().unwrap().last().map(String::as_str),
        Some("find:018bcfe5-6800-7000-8000-00000000aa03,018bcfe5-6800-7000-8000-00000000aa02")
    );
    assert_eq!(
        &*state.calls.lock().unwrap(),
        &[
            "wallets",
            "sums",
            "insert",
            "uuids",
            "find:018bcfe5-6800-7000-8000-00000000aa03,018bcfe5-6800-7000-8000-00000000aa02"
        ]
    );
    assert_eq!(wallet.balance().await.unwrap(), "6");
}
#[laravel::test(app=app)]
async fn uuid_error_after_real_bulk_sql_rolls_back_inserted_ledger_and_balances(
    _app: laravel::Application,
) {
    let wallet = wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::UuidsError);
    let error = failed(
        laravel::resolve::<TransactionQueryHandler>()
            .await
            .unwrap()
            .apply(vec![command(&wallet, 2, A), command(&wallet, 3, B)])
            .await,
    );
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&state.marker));
    assert_eq!(
        &*state.calls.lock().unwrap(),
        &["wallets", "sums", "insert", "uuids"]
    );
    assert_eq!(transactions().await, 0);
    assert_eq!(persisted(&wallet).await, "0");
}
#[laravel::test(app=app)]
async fn selected_wallet_collection_changes_apply_participants_but_not_original_prepared_actor(
    _app: laravel::Application,
) {
    let original = wallet().await;
    let replacement = wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    *state.replacement.lock().unwrap() = Some(replacement.clone());
    state.reset(Mode::Wallets);
    let actual = laravel::resolve::<TransactionQueryHandler>()
        .await
        .unwrap()
        .apply(vec![command(&original, 10, A)])
        .await
        .unwrap();
    assert_eq!(&*state.calls.lock().unwrap(), &["wallets", "sums", "one"]);
    assert_eq!(actual[0].1.wallet_key(), original.key());
    assert_eq!(actual[0].1.amount(), "10");
    assert_eq!(persisted(&original).await, "0");
    assert_eq!(persisted(&replacement).await, "0");
    assert!(state.balances.lock().unwrap().is_empty());
}
#[laravel::test(app=app)]
async fn selected_metadata_is_stored_in_both_real_paid_transaction_legs_without_link_extra(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1000).await.unwrap();
    let item = ItemFactory::create("actual assistant metadata goods", 10, 10)
        .await
        .unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::Meta);
    let transfer = laravel::resolve::<jwallet::payment::PaymentService>()
        .await
        .unwrap()
        .pay(&buyer, &item, false)
        .await
        .unwrap();
    let expected = serde_json::json!({"assistant":"actual selected metadata"});
    assert!(state.calls.lock().unwrap().iter().any(|v| v == "meta"));
    assert!(transfer.extra().is_none());
    assert_eq!(
        transfer.deposit().await.unwrap().unwrap().meta(),
        Some(expected.clone())
    );
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().meta(),
        Some(expected)
    );
}
#[laravel::test(app=app)]
async fn default_assistant_reads_actual_wallets_confirmed_dtos_uuid_order_and_metadata(
    _app: laravel::Application,
) {
    let a = wallet().await;
    let b = wallet().await;
    let helper = laravel::resolve::<DefaultOperationAssistant>()
        .await
        .unwrap();
    let selected = helper
        .wallets(&[
            WalletTarget::Wallet(&a),
            WalletTarget::Wallet(&b),
            WalletTarget::Wallet(&a),
        ])
        .await
        .unwrap();
    assert_eq!(
        selected
            .wallets
            .iter()
            .map(|(key, _)| *key)
            .collect::<Vec<_>>(),
        vec![id(&a), id(&b)]
    );
    assert_eq!(
        selected.per_input.iter().map(|w| id(w)).collect::<Vec<_>>(),
        vec![id(&a), id(&b), id(&a)]
    );
    let make = |wallet: &Wallet, amount: i64, confirmed: bool, uuid: &str| TransactionDto {
        uuid: uuid.into(),
        payable_type: wallet.holder_type(),
        payable_id: wallet.holder_key().unwrap(),
        wallet_id: id(wallet),
        transaction_type: TransactionType::Deposit,
        amount: amount.into(),
        confirmed,
        meta: None,
        created_at: laravel::now(),
        updated_at: laravel::now(),
    };
    let plus = make(&a, 10, true, A);
    let minus = make(&a, -10, true, B);
    let ignored = make(&a, 99, false, "actual-unconfirmed");
    let one = make(&b, 1, true, "actual-one");
    assert_eq!(
        helper.sums(&[&plus, &minus, &ignored, &one]).unwrap(),
        vec![(id(&b), format!("1.{}", "0".repeat(64)))]
    );
    assert_eq!(
        helper
            .uuids(&[
                OperationDto::Transaction(&minus),
                OperationDto::Transaction(&plus)
            ])
            .unwrap(),
        vec![B, A]
    );
    let item = crate::support::items::Item::new();
    let basket = BasketDto::new(vec![], serde_json::json!({"actual":"basket"}), None);
    assert_eq!(
        helper.meta(&basket, &item).unwrap(),
        Some(serde_json::json!({"actual":"basket"}))
    );
    assert!(
        helper
            .meta(&BasketDto::new(vec![], serde_json::json!([]), None), &item)
            .unwrap()
            .is_none()
    );
}
#[laravel::test(app=app)]
async fn metadata_error_keeps_actual_cause_and_rolls_back_prepared_checkout(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1000).await.unwrap();
    let item = ItemFactory::create("actual assistant metadata error goods", 10, 10)
        .await
        .unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::MetaError);
    let before = transactions().await;
    let error = failed(
        laravel::resolve::<jwallet::payment::PaymentService>()
            .await
            .unwrap()
            .pay(&buyer, &item, false)
            .await,
    );
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&state.marker));
    assert!(state.calls.lock().unwrap().iter().any(|v| v == "meta"));
    assert_eq!(transactions().await, before);
    assert_eq!(buyer.balance().await.unwrap(), "1000");
}

#[laravel::test(app=app)]
async fn ordinary_transfer_uses_direct_casts_while_batch_handler_consumes_selected_wallet_collection(
    _app: laravel::Application,
) {
    let from = wallet().await;
    let to = wallet().await;
    from.deposit(100, None, true).await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Mode::WalletsError);
    let error = failed(
        laravel::resolve::<jwallet::api::TransferQueryHandler>()
            .await
            .unwrap()
            .apply(vec![jwallet::api::TransferCommand {
                from: WalletTarget::Wallet(&from),
                to: WalletTarget::Wallet(&to),
                amount: 10.into(),
                unit: AmountUnit::Minor,
                extra: None,
            }])
            .await,
    );
    assert!(error.same_instance(&state.marker));
    assert_eq!(&*state.calls.lock().unwrap(), &["wallets"]);
    assert_eq!(persisted(&from).await, "100");
    assert_eq!(persisted(&to).await, "0");
    assert_eq!(transactions().await, 1);
    state.reset(Mode::WalletsError);
    let actual = from
        .transfer(WalletTarget::Wallet(&to), 10, None)
        .await
        .unwrap();
    assert_eq!(actual.from_key(), from.key());
    assert!(
        !state
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call == "wallets")
    );
    assert_eq!(persisted(&from).await, "90");
    assert_eq!(persisted(&to).await, "10");
    assert_eq!(transactions().await, 3);
}
