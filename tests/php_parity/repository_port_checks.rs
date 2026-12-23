//! Actual SQL creation and callback phase contracts for replaceable repositories.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    Error, NumberInput,
    models::{Transaction, TransactionType, Transfer, Wallet},
    records,
    repository::{SqlTransactionRepository, TransactionRepository},
    state::WalletKey,
    transfer::{SqlTransferRepository, TransferRepository, TransferStatus},
    transform::{
        DefaultTransactionDtoTransformer, TransactionDto, TransactionDtoContract,
        TransactionDtoTransformer, TransferDto, TransferDtoContract,
    },
};
use laravel::db;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
#[derive(Default)]
struct Calls {
    one: AtomicUsize,
    bulk: AtomicUsize,
    find: AtomicUsize,
    fail: Mutex<Option<Error>>,
}
struct SpyTransaction(Arc<Calls>);
#[async_trait::async_trait]
impl TransactionRepository for SpyTransaction {
    async fn insert_one(
        &self,
        dto: &dyn TransactionDtoContract,
    ) -> Result<Arc<Transaction>, Error> {
        self.0.one.fetch_add(1, Ordering::SeqCst);
        SqlTransactionRepository.insert_one(dto).await
    }
    async fn insert(&self, dtos: &[&dyn TransactionDtoContract]) -> Result<(), Error> {
        self.0.bulk.fetch_add(1, Ordering::SeqCst);
        let fail = self.0.fail.lock().unwrap().clone();
        if let Some(error) = fail {
            return Err(error);
        }
        SqlTransactionRepository.insert(dtos).await
    }
    async fn find_by_uuids(&self, ids: &[String]) -> Result<Vec<Arc<Transaction>>, Error> {
        self.0.find.fetch_add(1, Ordering::SeqCst);
        SqlTransactionRepository.find_by_uuids(ids).await
    }
}
struct SpyTransfer(Arc<Calls>);
#[async_trait::async_trait]
impl TransferRepository for SpyTransfer {
    async fn insert_one(&self, dto: &dyn TransferDtoContract) -> Result<Arc<Transfer>, Error> {
        self.0.one.fetch_add(1, Ordering::SeqCst);
        SqlTransferRepository.insert_one(dto).await
    }
    async fn insert(&self, dtos: &[&dyn TransferDtoContract]) -> Result<(), Error> {
        self.0.bulk.fetch_add(1, Ordering::SeqCst);
        let fail = self.0.fail.lock().unwrap().clone();
        if let Some(error) = fail {
            return Err(error);
        }
        SqlTransferRepository.insert(dtos).await
    }
    async fn find_by_uuids(&self, ids: &[String]) -> Result<Vec<Arc<Transfer>>, Error> {
        self.0.find.fetch_add(1, Ordering::SeqCst);
        SqlTransferRepository.find_by_uuids(ids).await
    }
    async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        SqlTransferRepository
            .update_status_by_ids(status, ids)
            .await
    }
}
#[derive(Default)]
struct State {
    transactions: Arc<Calls>,
    transfers: Arc<Calls>,
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(State::default()));
            services.singleton_as(async |app| {
                Ok(Arc::new(SpyTransaction(
                    app.resolve::<State>().await?.transactions.clone(),
                )) as Arc<dyn TransactionRepository>)
            });
            services.singleton_as(async |app| {
                Ok(
                    Arc::new(SpyTransfer(app.resolve::<State>().await?.transfers.clone()))
                        as Arc<dyn TransferRepository>,
                )
            });
        })
        .create()
}
fn id(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual integer key"),
    }
}
fn transaction_dto(wallet: &Wallet, uuid: String, amount: NumberInput) -> TransactionDto {
    let now = laravel::now();
    TransactionDto {
        uuid,
        payable_type: wallet.holder_type(),
        payable_id: wallet.holder_key().unwrap(),
        wallet_id: id(wallet.key()),
        transaction_type: TransactionType::Deposit,
        amount,
        confirmed: true,
        meta: Some(serde_json::json!({"text":"π/", "list":[1,true,null]})),
        created_at: now.clone(),
        updated_at: now,
    }
}
fn reset(c: &Calls) {
    c.one.store(0, Ordering::SeqCst);
    c.bulk.store(0, Ordering::SeqCst);
    c.find.store(0, Ordering::SeqCst)
}
async fn paid_cart_inputs() -> (
    crate::support::buyers::Buyer,
    crate::support::items::Item,
    crate::support::items::Item,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let a = ItemFactory::create("a", 10, 2).await.unwrap();
    let b = ItemFactory::create("b", 20, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    (buyer, a, b)
}
async fn count(table: &str) -> u64 {
    db::table(jwallet::persistence::physical(table))
        .count()
        .await
        .unwrap()
}
#[laravel::test(app=app)]
async fn configured_single_deposit_calls_only_transaction_insert_one(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    let transaction = buyer.deposit(5).await.unwrap();
    assert_eq!(transaction.amount(), "5");
    assert_eq!(state.transactions.one.load(Ordering::SeqCst), 1);
    assert_eq!(state.transactions.bulk.load(Ordering::SeqCst), 0);
    assert_eq!(state.transactions.find.load(Ordering::SeqCst), 0);
}
#[laravel::test(app=app)]
async fn configured_transfer_calls_transaction_bulk_and_transfer_single(
    _app: laravel::Application,
) {
    let a = BuyerFactory::create().await.unwrap();
    let b = BuyerFactory::create().await.unwrap();
    a.deposit(100).await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    reset(&state.transactions);
    reset(&state.transfers);
    a.transfer(&b, 5).await.unwrap();
    assert_eq!(a.balance_int().await.unwrap(), 95);
    assert_eq!(state.transactions.bulk.load(Ordering::SeqCst), 1);
    assert_eq!(state.transactions.one.load(Ordering::SeqCst), 0);
    assert_eq!(state.transactions.find.load(Ordering::SeqCst), 1);
    assert_eq!(state.transfers.one.load(Ordering::SeqCst), 1);
    assert_eq!(state.transfers.bulk.load(Ordering::SeqCst), 0);
}
#[laravel::test(app=app)]
async fn configured_paid_cart_uses_each_bulk_port_once_then_uuid_query(_app: laravel::Application) {
    let (buyer, a, b) = paid_cart_inputs().await;
    let state = laravel::resolve::<State>().await.unwrap();
    reset(&state.transactions);
    reset(&state.transfers);
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&a, 1, None, None)
        .unwrap()
        .with_item(&b, 1, None, None)
        .unwrap();
    let results = laravel::resolve::<jwallet::payment::PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    assert_eq!(results.len(), 2);
    for calls in [&state.transactions, &state.transfers] {
        assert_eq!(calls.bulk.load(Ordering::SeqCst), 1);
        assert_eq!(calls.one.load(Ordering::SeqCst), 0);
        assert_eq!(calls.find.load(Ordering::SeqCst), 1);
    }
}
#[laravel::test(app=app)]
async fn throwing_transfer_bulk_rolls_back_all_real_legs_and_balances(_app: laravel::Application) {
    let (buyer, a, b) = paid_cart_inputs().await;
    for item in [&a, &b] {
        let wallet = laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .unwrap()
            .wallet_for(item)
            .await
            .unwrap();
        wallet.save_or_fail().await.unwrap();
    }
    let state = laravel::resolve::<State>().await.unwrap();
    let failure = Error::runtime("actual configured transfer batch failure");
    *state.transfers.fail.lock().unwrap() = Some(failure.clone());
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&a, 1, None, None)
        .unwrap()
        .with_item(&b, 1, None, None)
        .unwrap();
    let result = laravel::resolve::<jwallet::payment::PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await;
    let error = result
        .err()
        .expect("configured batch failure must propagate");
    let mut cause = &error;
    while !cause.same_instance(&failure) {
        cause = cause.previous().expect("actual failure identity retained");
    }
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    let tables = jwallet::persistence::tables();
    assert_eq!(count(&tables.transaction).await, 1);
    assert_eq!(count(&tables.transfer).await, 0);
    assert_eq!(count(&tables.purchase).await, 0);
}
struct CountingTransactionFactory(Arc<AtomicUsize>);
impl records::TransactionRecordFactory for CountingTransactionFactory {
    fn make(
        &self,
        state: Arc<records::TransactionRecordState>,
    ) -> Result<Arc<dyn records::TransactionRecord>, Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(records::BaseTransactionRecord::from_state(state)))
    }
}
#[laravel::test(app=count_app)]
async fn transaction_bulk_does_not_construct_models_until_uuid_hydration(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let configured = laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    let actual: Arc<dyn records::TransactionRecordFactory> =
        laravel::resolve::<dyn records::TransactionRecordFactory>()
            .await
            .unwrap()
            .into();
    assert!(
        Arc::ptr_eq(&configured.transaction_factory(), &actual),
        "counter belongs to the actual hydration factory"
    );
    let counts = laravel::resolve::<FactoryCounts>().await.unwrap();
    let calls = counts.transactions.clone();
    calls.store(0, Ordering::SeqCst);
    let ids = [
        "00000000-0000-4000-8000-000000000041".to_owned(),
        "00000000-0000-4000-8000-000000000042".to_owned(),
    ];
    let a = transaction_dto(&wallet, ids[0].clone(), 3.into());
    let b = transaction_dto(&wallet, ids[1].clone(), 4.into());
    SqlTransactionRepository.insert(&[&a, &b]).await.unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "bulk SQL must not run model construction hooks"
    );
    let loaded = SqlTransactionRepository.find_by_uuids(&ids).await.unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let actual = loaded
        .iter()
        .map(|model| model.uuid())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(actual, ids.into_iter().collect());
}
#[derive(Default)]
struct AmountProbe(Mutex<Vec<NumberInput>>);
impl TransactionDtoTransformer for AmountProbe {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<records::Attributes, Error> {
        self.0.lock().unwrap().push(dto.amount().clone());
        DefaultTransactionDtoTransformer.extract(dto)
    }
}
fn amount_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(AmountProbe::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<AmountProbe>().await? as Arc<dyn TransactionDtoTransformer>)
            });
        })
        .create()
}
#[laravel::test(app=amount_app)]
async fn single_repository_exposes_original_amount_tag_and_lexical_text_to_transformer(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let probe = laravel::resolve::<AmountProbe>().await.unwrap();
    probe.0.lock().unwrap().clear();
    let integer = transaction_dto(
        &wallet,
        "00000000-0000-4000-8000-000000000049".into(),
        NumberInput::Integer(3),
    );
    SqlTransactionRepository.insert_one(&integer).await.unwrap();
    let lexical = transaction_dto(
        &wallet,
        "00000000-0000-4000-8000-000000000043".into(),
        NumberInput::Text("+003.00".into()),
    );
    SqlTransactionRepository.insert_one(&lexical).await.unwrap();
    assert!(matches!(probe.0.lock().unwrap().as_slice(),
        [NumberInput::Integer(3), NumberInput::Text(value)] if value == "+003.00"));
}
struct CountingTransferFactory(Arc<AtomicUsize>);
impl records::TransferRecordFactory for CountingTransferFactory {
    fn make(
        &self,
        state: Arc<records::TransferRecordState>,
    ) -> Result<Arc<dyn records::TransferRecord>, Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(records::BaseTransferRecord::from_state(state)))
    }
}
#[laravel::test(app=count_app)]
async fn transfer_bulk_does_not_construct_models_until_uuid_hydration(_app: laravel::Application) {
    let a = BuyerFactory::create().await.unwrap();
    let b = BuyerFactory::create().await.unwrap();
    a.deposit(100).await.unwrap();
    let original = a.transfer(&b, 5).await.unwrap();
    let deposit = original.deposit().await.unwrap().unwrap();
    let withdraw = original.withdraw().await.unwrap().unwrap();
    let now = laravel::now();
    let make = |uuid: &str| TransferDto {
        uuid: uuid.into(),
        deposit_id: id(deposit.key()),
        withdraw_id: id(withdraw.key()),
        status: TransferStatus::Transfer,
        from_id: id(original.from_key()),
        to_id: id(original.to_key()),
        discount: 0,
        fee: "0".into(),
        extra: Some(serde_json::json!({"actual":"extra"})),
        created_at: now.clone(),
        updated_at: now.clone(),
    };
    let first = make("00000000-0000-4000-8000-000000000044");
    let second = make("00000000-0000-4000-8000-000000000045");
    let configured = laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    let actual: Arc<dyn records::TransferRecordFactory> =
        laravel::resolve::<dyn records::TransferRecordFactory>()
            .await
            .unwrap()
            .into();
    assert!(
        Arc::ptr_eq(&configured.transfer_factory(), &actual),
        "counter belongs to the actual hydration factory"
    );
    let counts = laravel::resolve::<FactoryCounts>().await.unwrap();
    let calls = counts.transfers.clone();
    calls.store(0, Ordering::SeqCst);
    SqlTransferRepository
        .insert(&[&first, &second])
        .await
        .unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "bulk insert must not construct phantom models"
    );
    let ids = [first.uuid.clone(), second.uuid.clone()];
    let loaded = SqlTransferRepository.find_by_uuids(&ids).await.unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        loaded
            .iter()
            .map(|model| model.uuid())
            .collect::<std::collections::BTreeSet<_>>(),
        ids.into_iter().collect()
    );
}
#[derive(Default)]
struct JsonCalls {
    calls: AtomicUsize,
    inputs: Mutex<Vec<jwallet::json::JsonGraph>>,
}
impl jwallet::json::JsonOperations for JsonCalls {
    fn encode(&self, graph: &jwallet::json::JsonGraph) -> Result<Option<String>, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inputs.lock().unwrap().push(graph.clone());
        Ok(Some(
            r#"{"encoded_by":"configured-bulk","literal":"π/001"}"#.into(),
        ))
    }
}

fn json_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(JsonCalls::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<JsonCalls>().await? as Arc<dyn jwallet::json::JsonOperations>)
            });
        })
        .create()
}
#[laravel::test(app=json_app)]
async fn only_bulk_array_columns_call_configured_json_encoder(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let json = laravel::resolve::<JsonCalls>().await.unwrap();
    json.calls.store(0, Ordering::SeqCst);
    let first = transaction_dto(
        &wallet,
        "00000000-0000-4000-8000-000000000046".into(),
        3.into(),
    );
    SqlTransactionRepository.insert_one(&first).await.unwrap();
    assert_eq!(
        json.calls.load(Ordering::SeqCst),
        0,
        "single insert uses model casts, not batch JSON service"
    );
    let second = transaction_dto(
        &wallet,
        "00000000-0000-4000-8000-000000000047".into(),
        4.into(),
    );
    let third = transaction_dto(
        &wallet,
        "00000000-0000-4000-8000-000000000048".into(),
        5.into(),
    );
    SqlTransactionRepository
        .insert(&[&second, &third])
        .await
        .unwrap();
    assert_eq!(
        json.calls.load(Ordering::SeqCst),
        2,
        "each actual array-valued batch column reaches configured JSON once"
    );
    assert_eq!(
        *json.inputs.lock().unwrap(),
        vec![
            jwallet::json::JsonGraph::from_metadata(second.meta.clone().unwrap()),
            jwallet::json::JsonGraph::from_metadata(third.meta.clone().unwrap()),
        ],
        "the configured encoder sees the actual complete transformed metadata"
    );
    let rows = SqlTransactionRepository
        .find_by_uuids(&[second.uuid.clone(), third.uuid.clone()])
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(
            row.meta(),
            Some(serde_json::json!({
                "encoded_by":"configured-bulk", "literal":"π/001"
            })),
            "actual SQL must retain the configured encoder result"
        );
    }
}

#[derive(Default)]
struct FactoryCounts {
    transactions: Arc<AtomicUsize>,
    transfers: Arc<AtomicUsize>,
}
fn count_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(FactoryCounts::default()));
            services.singleton(async |app| {
                Ok(records::ConfiguredRecordFactories::new(
                    app.resolve::<dyn records::WalletRecordFactory>().await?,
                    app.resolve::<dyn records::TransactionRecordFactory>()
                        .await?,
                    app.resolve::<dyn records::TransferRecordFactory>().await?,
                ))
            });
            services.singleton_as(async |app| {
                Ok(Arc::new(CountingTransactionFactory(
                    app.resolve::<FactoryCounts>().await?.transactions.clone(),
                ))
                    as Arc<dyn records::TransactionRecordFactory>)
            });
            services.singleton_as(async |app| {
                Ok(Arc::new(CountingTransferFactory(
                    app.resolve::<FactoryCounts>().await?.transfers.clone(),
                ))
                    as Arc<dyn records::TransferRecordFactory>)
            });
        })
        .create()
}
