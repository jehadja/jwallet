//! Fractional projections consume the selected wallet cast before exact arithmetic.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    cast::{CastService, WalletCast},
    models::{Transaction, Wallet, WalletTarget},
    records::AttributeValue,
    state::WalletKey,
    wallet::WalletService,
};
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Cast {
    replacement: Mutex<Option<(WalletKey, Arc<Wallet>)>>,
    calls: Mutex<Vec<(Option<WalletKey>, bool)>>,
    error: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl WalletCast for Cast {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if let WalletTarget::Wallet(wallet) = target {
            self.calls.lock().unwrap().push((wallet.key(), save));
            if let Some(error) = self.error.lock().unwrap().clone() {
                return Err(error);
            }
            if let Some((source, selected)) = self.replacement.lock().unwrap().as_ref()
                && wallet.key().as_ref() == Some(source)
            {
                return Ok(selected.clone());
            }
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
async fn fixture() -> (Arc<Wallet>, Arc<Wallet>, Arc<Transaction>) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(1000).await.unwrap();
    let original = user.wallet().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let selected = service
        .create_wallet(
            &user,
            vec![
                (
                    "name".into(),
                    AttributeValue::Text("fractional-selected".into()),
                ),
                (
                    "slug".into(),
                    AttributeValue::Text("fractional-selected".into()),
                ),
                ("decimal_places".into(), AttributeValue::Integer(3)),
            ],
        )
        .await
        .unwrap();
    selected.deposit(10000, None, true).await.unwrap();
    let cast = laravel::resolve::<Cast>().await.unwrap();
    *cast.replacement.lock().unwrap() = Some((original.key().unwrap(), selected.clone()));
    cast.calls.lock().unwrap().clear();
    (original, selected, transaction)
}
#[laravel::test(app=app)]
async fn accessor_reads_selected_related_wallet_precision(_app: laravel::Application) {
    let (original, _, transaction) = fixture().await;
    assert_eq!(original.decimal_places(), 2);
    assert_eq!(transaction.amount_float().await.unwrap(), "1.000");
    assert_eq!(
        *laravel::resolve::<Cast>()
            .await
            .unwrap()
            .calls
            .lock()
            .unwrap(),
        vec![(original.key(), true)]
    );
    assert_eq!(transaction.amount(), "1000");
}
#[laravel::test(app=app)]
async fn setter_uses_selected_precision_then_preserves_explicit_save_boundary(
    _app: laravel::Application,
) {
    let (original, _, transaction) = fixture().await;
    transaction.set_amount_float("1.5005").await.unwrap();
    assert_eq!(transaction.amount(), "1501");
    assert_eq!(
        *laravel::resolve::<Cast>()
            .await
            .unwrap()
            .calls
            .lock()
            .unwrap(),
        vec![(original.key(), true)]
    );
    let persisted = Transaction::query().get().await.unwrap();
    assert_eq!(
        persisted
            .iter()
            .find(|row| row.key() == transaction.key())
            .unwrap()
            .amount(),
        "1000"
    );
    transaction.save().await.unwrap();
    let persisted = Transaction::query().get().await.unwrap();
    assert_eq!(
        persisted
            .iter()
            .find(|row| row.key() == transaction.key())
            .unwrap()
            .amount(),
        "1501"
    );
}
#[laravel::test(app=app)]
async fn cast_error_precedes_fractional_setter_mutation(_app: laravel::Application) {
    let (_, _, transaction) = fixture().await;
    let error = Error::from_parts(
        ErrorKind::Runtime,
        "selected fractional cast",
        "71",
        ErrorOrigin::External,
        None,
    );
    *laravel::resolve::<Cast>()
        .await
        .unwrap()
        .error
        .lock()
        .unwrap() = Some(error.clone());
    let actual = transaction
        .set_amount_float("1.5")
        .await
        .expect_err("selected cast failure must propagate");
    assert!(actual.same_instance(&error));
    assert_eq!(transaction.amount(), "1000");
}
#[laravel::test(app=app)]
async fn wallet_deposit_converts_selected_scale_then_recasts_original_actor(
    _app: laravel::Application,
) {
    let (original, selected, _) = fixture().await;
    let transaction = original.deposit_float("1.5", None, true).await.unwrap();
    assert_eq!(transaction.amount(), "1500");
    assert_eq!(transaction.wallet_key(), selected.key());
    assert_eq!(transaction.payable_key(), original.holder_key());
    let operation_calls = laravel::resolve::<Cast>()
        .await
        .unwrap()
        .calls
        .lock()
        .unwrap()
        .clone();
    assert_eq!(selected.balance().await.unwrap(), "11500");
    assert_eq!(
        jwallet::persistence::find_wallet_by_id(original.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .record_state()
            .unwrap()
            .attribute("balance"),
        Some(AttributeValue::Text("1000".into()))
    );
    assert_eq!(operation_calls, vec![(original.key(), true); 4]);
}
#[laravel::test(app=app)]
async fn wallet_withdraw_converts_selected_scale_then_recasts_original_actor(
    _app: laravel::Application,
) {
    let (original, selected, _) = fixture().await;
    let transaction = original.withdraw_float("1.5", None, true).await.unwrap();
    assert_eq!(transaction.amount(), "-1500");
    assert_eq!(transaction.wallet_key(), selected.key());
    assert_eq!(transaction.payable_key(), original.holder_key());
    let operation_calls = laravel::resolve::<Cast>()
        .await
        .unwrap()
        .calls
        .lock()
        .unwrap()
        .clone();
    assert_eq!(selected.balance().await.unwrap(), "8500");
    assert_eq!(
        jwallet::persistence::find_wallet_by_id(original.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .record_state()
            .unwrap()
            .attribute("balance"),
        Some(AttributeValue::Text("1000".into()))
    );
    assert_eq!(
        operation_calls,
        vec![
            (original.key(), true),
            (original.key(), true),
            (original.key(), false),
            (selected.key(), false),
            (original.key(), true),
            (original.key(), true),
            (original.key(), true)
        ]
    );
}
#[laravel::test(app=app)]
async fn wallet_force_withdraw_converts_selected_scale_and_allows_negative_balance(
    _app: laravel::Application,
) {
    let (original, selected, _) = fixture().await;
    let transaction = original
        .force_withdraw_float("20", None, true)
        .await
        .unwrap();
    assert_eq!(transaction.amount(), "-20000");
    assert_eq!(transaction.wallet_key(), selected.key());
    assert_eq!(transaction.payable_key(), original.holder_key());
    let operation_calls = laravel::resolve::<Cast>()
        .await
        .unwrap()
        .calls
        .lock()
        .unwrap()
        .clone();
    assert_eq!(selected.balance().await.unwrap(), "-10000");
    assert_eq!(
        jwallet::persistence::find_wallet_by_id(original.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .record_state()
            .unwrap()
            .attribute("balance"),
        Some(AttributeValue::Text("1000".into()))
    );
    assert_eq!(operation_calls, vec![(original.key(), true); 4]);
    assert_eq!(selected.balance().await.unwrap(), "-10000");
}
#[laravel::test(app=app)]
async fn fractional_transfer_uses_source_saving_cast_for_conversion(_app: laravel::Application) {
    let (original, selected, _) = fixture().await;
    let recipient = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let transfer = service
        .transfer_float(
            WalletTarget::Wallet(&original),
            WalletTarget::Holder(&recipient),
            "1.5",
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().amount(),
        "-1500"
    );
    assert_eq!(
        transfer.from_wallet().await.unwrap().unwrap().key(),
        selected.key()
    );
    assert_eq!(
        laravel::resolve::<Cast>()
            .await
            .unwrap()
            .calls
            .lock()
            .unwrap()[0],
        (original.key(), true)
    );
}

#[laravel::test(app=app)]
async fn selected_wallet_operation_does_not_acquire_the_original_wallet_lock(
    _app: laravel::Application,
) {
    use std::time::Duration;
    let (original, selected, _) = fixture().await;
    let cache = laravel::cache::store("memory").unwrap();
    let unrelated = cache.lock(
        &format!("wallet_lock::{}", original.uuid()),
        Duration::from_secs(30),
    );
    assert!(unrelated.acquire().await.unwrap());
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        original.deposit_float("1.5", None, true),
    )
    .await;
    assert!(unrelated.release().await.unwrap());
    assert!(
        result.is_ok(),
        "the operation must lock the selected wallet without waiting for the original wallet's unrelated lease"
    );
    let transaction = result.unwrap().unwrap();
    assert_eq!(transaction.wallet_key(), selected.key());
    assert_eq!(selected.balance().await.unwrap(), "11500");
}
