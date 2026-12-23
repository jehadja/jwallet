//! Public batch application consumes configured preparation/repository policies.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    Error, ErrorKind,
    api::{
        AmountUnit, TransactionCommand, TransactionQueryHandler, TransferCommand,
        TransferQueryHandler,
    },
    events::{BalanceUpdatedEvent, TransactionCreatedEvent},
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
    models::{Transaction, TransactionType, Wallet, WalletTarget},
    preparation::{
        PreparationContext, PreparedTransfer, TransactionRequest, TransferRequest,
        WalletPreparation,
    },
    repository::{SqlTransactionRepository, TransactionRepository},
    state::WalletKey,
    transform::{TransactionDto, TransactionDtoContract},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

const A: &str = "018bcfe5-6800-7000-8000-000000000301";
const B: &str = "018bcfe5-6800-7000-8000-000000000302";
const C: &str = "018bcfe5-6800-7000-8000-000000000303";

#[derive(Clone, Debug, PartialEq)]
enum Call {
    One(String),
    Insert(Vec<String>),
    Find(Vec<String>),
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Failure {
    #[default]
    None,
    Insert,
    Find,
    SecondPreparation,
    TransferPreparation,
}
struct State {
    calls: Mutex<Vec<Call>>,
    failure: Mutex<Failure>,
    prepared: AtomicUsize,
    lazy: Mutex<Vec<bool>>,
    transaction_events: Mutex<Vec<i64>>,
    balance_events: Mutex<Vec<i64>>,
    marker: Error,
}
impl Default for State {
    fn default() -> Self {
        Self {
            calls: Mutex::new(vec![]),
            failure: Mutex::new(Failure::None),
            prepared: AtomicUsize::new(0),
            lazy: Mutex::new(vec![]),
            transaction_events: Mutex::new(vec![]),
            balance_events: Mutex::new(vec![]),
            marker: Error::runtime("configured batch repository/preparation failure"),
        }
    }
}
impl State {
    fn reset(&self, failure: Failure) {
        self.calls.lock().unwrap().clear();
        self.transaction_events.lock().unwrap().clear();
        self.balance_events.lock().unwrap().clear();
        self.lazy.lock().unwrap().clear();
        self.prepared.store(0, Ordering::SeqCst);
        *self.failure.lock().unwrap() = failure;
    }
    fn failure(&self) -> Failure {
        *self.failure.lock().unwrap()
    }
}
struct Repository(Arc<State>);
#[async_trait::async_trait]
impl TransactionRepository for Repository {
    async fn insert_one(
        &self,
        dto: &dyn TransactionDtoContract,
    ) -> Result<Arc<Transaction>, Error> {
        self.0
            .calls
            .lock()
            .unwrap()
            .push(Call::One(dto.uuid().to_owned()));
        SqlTransactionRepository.insert_one(dto).await
    }
    async fn insert(&self, dtos: &[&dyn TransactionDtoContract]) -> Result<(), Error> {
        self.0.calls.lock().unwrap().push(Call::Insert(
            dtos.iter().map(|d| d.uuid().to_owned()).collect(),
        ));
        SqlTransactionRepository.insert(dtos).await?;
        if self.0.failure() == Failure::Insert {
            return Err(self.0.marker.clone());
        }
        Ok(())
    }
    async fn find_by_uuids(&self, ids: &[String]) -> Result<Vec<Arc<Transaction>>, Error> {
        self.0.calls.lock().unwrap().push(Call::Find(ids.to_vec()));
        if self.0.failure() == Failure::Find {
            return Err(self.0.marker.clone());
        }
        let mut actual = SqlTransactionRepository.find_by_uuids(ids).await?;
        actual.reverse();
        Ok(actual)
    }
}
struct Preparation(Arc<State>);
#[async_trait::async_trait]
impl WalletPreparation for Preparation {
    async fn transaction(
        &self,
        context: &PreparationContext<'_>,
        request: TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        let ordinal = self.0.prepared.fetch_add(1, Ordering::SeqCst);
        if self.0.failure() == Failure::SecondPreparation && ordinal == 1 {
            return Err(self.0.marker.clone());
        }
        context.default_transaction(request).await
    }
    async fn transfer(
        &self,
        context: &PreparationContext<'_>,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        self.0.lazy.lock().unwrap().push(request.wallets.is_none());
        if self.0.failure() == Failure::TransferPreparation {
            return Err(self.0.marker.clone());
        }
        context.default_transfer(request).await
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
            s.singleton(async |_| Ok(State::default()));
            s.singleton_as(async |s| {
                Ok(Arc::new(Repository(s.resolve::<State>().await?))
                    as Arc<dyn TransactionRepository>)
            });
            s.singleton_as(async |s| {
                Ok(Arc::new(Preparation(s.resolve::<State>().await?))
                    as Arc<dyn WalletPreparation>)
            });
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
        .with_events(|events, _| {
            events.listen_at_dispatch(
                async |event: laravel::event::Event<TransactionCreatedEvent>| {
                    laravel::resolve::<State>()
                        .await?
                        .transaction_events
                        .lock()
                        .unwrap()
                        .push(event.id);
                    Ok::<(), laravel::Error>(())
                },
            );
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                laravel::resolve::<State>()
                    .await?
                    .balance_events
                    .lock()
                    .unwrap()
                    .push(event.wallet_id);
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
fn id(wallet: &Wallet) -> i64 {
    match wallet.key().unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual integer wallet key"),
    }
}
fn command<'a>(
    wallet: &'a Wallet,
    amount: i64,
    confirmed: bool,
    uuid: &str,
) -> TransactionCommand<'a> {
    TransactionCommand {
        kind: if amount < 0 {
            TransactionType::Withdraw
        } else {
            TransactionType::Deposit
        },
        target: WalletTarget::Wallet(wallet),
        amount: amount.abs().into(),
        unit: AmountUnit::Minor,
        meta: None,
        confirmed,
        uuid: Some(uuid.to_owned()),
    }
}
async fn row_count() -> u64 {
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.transaction))
        .count()
        .await
        .unwrap()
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
fn rejected<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("configured failure was ignored"),
    }
}

#[laravel::test(app=app)]
async fn public_single_batch_uses_only_insert_one(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Failure::None);
    let actual = TransactionQueryHandler
        .apply(vec![command(&wallet, 5, true, A)])
        .await
        .unwrap();
    assert_eq!(*state.calls.lock().unwrap(), vec![Call::One(A.into())]);
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].0, A);
    assert_eq!(actual[0].1.amount(), "5");
    assert_eq!(wallet.balance_int().await.unwrap(), 6);
}

#[laravel::test(app=app)]
async fn public_bulk_consumes_whole_slice_then_preserves_repository_and_event_order(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Failure::None);
    let actual = TransactionQueryHandler
        .apply(vec![
            command(&wallet, 7, true, A),
            command(&wallet, 3, false, B),
        ])
        .await
        .unwrap();
    assert_eq!(
        *state.calls.lock().unwrap(),
        vec![
            Call::Insert(vec![A.into(), B.into()]),
            Call::Find(vec![A.into(), B.into()])
        ]
    );
    assert_eq!(
        actual
            .iter()
            .map(|(uuid, _)| uuid.as_str())
            .collect::<Vec<_>>(),
        vec![B, A]
    );
    assert_eq!(
        actual.iter().map(|(_, tx)| tx.uuid()).collect::<Vec<_>>(),
        vec![B, A]
    );
    let actual_ids = actual
        .iter()
        .map(|(_, tx)| match tx.key().unwrap() {
            WalletKey::Integer(id) => id,
            _ => panic!("actual integer transaction key"),
        })
        .collect::<Vec<_>>();
    assert_eq!(*state.transaction_events.lock().unwrap(), actual_ids);
    assert_eq!(actual[0].1.amount(), "3");
    assert!(!actual[0].1.confirmed());
    assert_eq!(wallet.balance_int().await.unwrap(), 8);
    assert_eq!(persisted(&wallet).await, "8");
}

#[laravel::test(app=app)]
async fn public_bulk_aggregates_input_sums_and_first_seen_wallet_order(_app: laravel::Application) {
    let a = BuyerFactory::create().await.unwrap();
    let b = BuyerFactory::create().await.unwrap();
    a.deposit(100).await.unwrap();
    b.deposit(50).await.unwrap();
    let first = a.wallet().await.unwrap();
    let second = b.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Failure::None);
    let actual = TransactionQueryHandler
        .apply(vec![
            command(&first, -10, true, A),
            command(&second, 20, true, B),
            command(&first, -5, true, C),
        ])
        .await
        .unwrap();
    assert_eq!(
        *state.calls.lock().unwrap(),
        vec![
            Call::Insert(vec![A.into(), B.into(), C.into()]),
            Call::Find(vec![A.into(), B.into(), C.into()])
        ]
    );
    assert_eq!(actual.len(), 3);
    assert_eq!(first.balance_int().await.unwrap(), 85);
    assert_eq!(second.balance_int().await.unwrap(), 70);
    assert_eq!(
        *state.balance_events.lock().unwrap(),
        vec![id(&first), id(&second)]
    );
    assert_eq!(persisted(&first).await, "85");
    assert_eq!(persisted(&second).await, "70");
}

async fn rollback(failure: Failure) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let before = row_count().await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(failure);
    let actual = rejected(
        TransactionQueryHandler
            .apply(vec![
                command(&wallet, 7, true, A),
                command(&wallet, -3, true, B),
            ])
            .await,
    );
    assert_eq!(actual.kind(), ErrorKind::TransactionFailed);
    assert_eq!(actual.code(), "1024");
    assert!(actual.previous().unwrap().same_instance(&state.marker));
    assert_eq!(row_count().await, before);
    assert_eq!(persisted(&wallet).await, "100");
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    assert!(state.transaction_events.lock().unwrap().is_empty());
    assert!(state.balance_events.lock().unwrap().is_empty());
}
#[laravel::test(app=app)]
async fn bulk_insert_failure_rolls_back_actual_sql_and_keeps_error_cause(
    _app: laravel::Application,
) {
    rollback(Failure::Insert).await;
}
#[laravel::test(app=app)]
async fn bulk_find_failure_rolls_back_actual_sql_and_keeps_error_cause(_app: laravel::Application) {
    rollback(Failure::Find).await;
}

#[laravel::test(app=app)]
async fn all_transaction_preparation_finishes_before_any_repository_write(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let before = row_count().await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Failure::SecondPreparation);
    let actual = rejected(
        TransactionQueryHandler
            .apply(vec![
                command(&wallet, 7, true, A),
                command(&wallet, 3, true, B),
            ])
            .await,
    );
    assert!(actual.same_instance(&state.marker));
    assert_eq!(state.prepared.load(Ordering::SeqCst), 2);
    assert!(state.calls.lock().unwrap().is_empty());
    assert_eq!(row_count().await, before);
    assert_eq!(persisted(&wallet).await, "100");
}

#[laravel::test(app=app)]
async fn selected_transfer_lazy_policy_runs_before_receiver_wallet_or_identifier(
    _app: laravel::Application,
) {
    let sender = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    let before = laravel::db::table(tables.physical(&tables.wallet))
        .count()
        .await
        .unwrap();
    let identifiers = laravel::resolve::<Identifiers>().await.unwrap();
    let generated = identifiers.calls.load(Ordering::SeqCst);
    let state = laravel::resolve::<State>().await.unwrap();
    state.reset(Failure::TransferPreparation);
    let actual = rejected(
        TransferQueryHandler
            .apply(vec![TransferCommand {
                from: WalletTarget::Holder(&sender),
                to: WalletTarget::Holder(&receiver),
                amount: 7.into(),
                unit: AmountUnit::Minor,
                extra: None,
            }])
            .await,
    );
    assert!(actual.same_instance(&state.marker));
    assert_eq!(*state.lazy.lock().unwrap(), vec![true]);
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        before
    );
    assert_eq!(identifiers.calls.load(Ordering::SeqCst), generated);
    assert!(state.calls.lock().unwrap().is_empty());
    assert_eq!(sender.balance_int().await.unwrap(), 100);
}

#[laravel::test(app=app)]
async fn large_transfer_batches_keep_links_and_roll_back_late_duplicates(
    _app: laravel::Application,
) {
    use jwallet::transfer::{Extra, TransferExtra};

    let sender = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    sender.deposit(2000).await.unwrap();
    receiver.deposit(1).await.unwrap();
    let from = sender.wallet().await.unwrap();
    let to = receiver.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    let transfers = laravel::db::table(tables.physical(&tables.transfer));
    let starting_rows = row_count().await;
    let mut total = 0;
    for (size, duplicate) in [(499, false), (500, false), (600, false), (600, true)] {
        state.reset(Failure::None);
        let uuid = |index: i64| format!("018bcfe5-6800-7000-8000-{:012}", total + index);
        let batch = (0..size)
            .map(|index| TransferCommand {
                from: WalletTarget::Wallet(&from),
                to: WalletTarget::Wallet(&to),
                amount: 1.into(),
                unit: AmountUnit::Minor,
                extra: Some(TransferExtra::Options(Box::new(Extra {
                    deposit: None,
                    withdraw: None,
                    uuid: Some(uuid(if duplicate && index == size - 1 {
                        0
                    } else {
                        index
                    })),
                    extra: None,
                }))),
            })
            .collect();
        let result = TransferQueryHandler.apply(batch).await;
        if duplicate {
            let error = rejected(result);
            assert_eq!(error.kind(), ErrorKind::TransactionFailed);
            assert!(state.transaction_events.lock().unwrap().is_empty());
            assert!(state.balance_events.lock().unwrap().is_empty());
        } else {
            let result = result.unwrap_or_else(|err| panic!("{size} transfers failed: {err}"));
            assert_eq!(result.len(), size as usize);
            for (index, (key, transfer)) in result.iter().enumerate() {
                assert_eq!(*key, uuid(index as i64));
                assert_eq!(transfer.withdraw().await.unwrap().unwrap().amount(), "-1");
                assert_eq!(transfer.deposit().await.unwrap().unwrap().amount(), "1");
            }
            assert_eq!(
                state.transaction_events.lock().unwrap().len(),
                size as usize * 2
            );
            assert_eq!(state.balance_events.lock().unwrap().len(), 2);
            total += size;
        }
        assert_eq!(row_count().await, starting_rows + 2 * total as u64);
        assert_eq!(transfers.count().await.unwrap(), total as u64);
        assert_eq!(persisted(&from).await, (2000 - total).to_string());
        assert_eq!(persisted(&to).await, (1 + total).to_string());
        assert_eq!(from.balance_int().await.unwrap(), 2000 - total);
        assert_eq!(to.balance_int().await.unwrap(), 1 + total);
        assert_eq!(
            from.available_balance().await.unwrap(),
            (2000 - total).to_string()
        );
        assert_eq!(
            to.available_balance().await.unwrap(),
            (1 + total).to_string()
        );
    }
}
