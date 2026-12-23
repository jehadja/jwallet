//! Public balance getters select actual wallets and the configured formatter.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error, ErrorKind, ErrorOrigin, NumberInput,
    cast::{CastService, WalletCast},
    formatter::{FormatterOperations, FormatterService},
    models::{Wallet, WalletTarget},
    records::AttributeValue,
    state::WalletKey,
    wallet::WalletService,
};
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Policy {
    replacements: Mutex<Vec<(WalletKey, Arc<Wallet>)>>,
    calls: Mutex<Vec<(Option<WalletKey>, bool)>>,
    format_calls: Mutex<Vec<(String, i64)>>,
    format_error: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if let WalletTarget::Wallet(w) = target {
            self.calls.lock().unwrap().push((w.key(), save));
            if let Some((_, replacement)) = self
                .replacements
                .lock()
                .unwrap()
                .iter()
                .find(|(key, _)| w.key().as_ref() == Some(key))
            {
                return Ok(replacement.clone());
            }
        }
        CastService.get_wallet(target, save).await
    }
}
impl FormatterOperations for Policy {
    fn int_value(&self, amount: NumberInput, dp: i64) -> Result<String, Error> {
        FormatterService.int_value(amount, dp)
    }
    fn float_value(&self, amount: NumberInput, dp: i64) -> Result<String, Error> {
        let value = match amount {
            NumberInput::Text(s) => s,
            NumberInput::Integer(n) => n.to_string(),
            other => panic!("unexpected internal money {other:?}"),
        };
        self.format_calls.lock().unwrap().push((value, dp));
        if let Some(e) = self.format_error.lock().unwrap().clone() {
            return Err(e);
        }
        Ok("321.125".into())
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Policy::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletCast>));
            s.singleton_as(async |s| {
                Ok(s.resolve::<Policy>().await? as Arc<dyn FormatterOperations>)
            });
        })
        .create()
}
async fn fixture() -> (User, Arc<Wallet>, Arc<Wallet>, Arc<Wallet>) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(1000).await.unwrap();
    let a = user.wallet().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let mut wallets = Vec::new();
    for (name, dp, amount) in [("balance-cast-b", 3, 2000), ("balance-cast-c", 4, 3000)] {
        let w = service
            .create_wallet(
                &user,
                vec![
                    ("name".into(), AttributeValue::Text(name.into())),
                    ("slug".into(), AttributeValue::Text(name.into())),
                    ("decimal_places".into(), AttributeValue::Integer(dp)),
                ],
            )
            .await
            .unwrap();
        w.deposit(amount, None, true).await.unwrap();
        wallets.push(w);
    }
    let b = wallets.remove(0);
    let c = wallets.remove(0);
    let policy = laravel::resolve::<Policy>().await.unwrap();
    *policy.replacements.lock().unwrap() =
        vec![(a.key().unwrap(), b.clone()), (b.key().unwrap(), c.clone())];
    policy.calls.lock().unwrap().clear();
    (user, a, b, c)
}
#[laravel::test(app=app)]
async fn wallet_balance_reads_one_selected_wallet_without_recursive_selection(
    _app: laravel::Application,
) {
    let (_, a, b, _) = fixture().await;
    assert_eq!(a.balance().await.unwrap(), "2000");
    assert_eq!(a.balance_int().await.unwrap(), 2000);
    assert_eq!(
        *laravel::resolve::<Policy>()
            .await
            .unwrap()
            .calls
            .lock()
            .unwrap(),
        vec![(a.key(), false), (a.key(), false)]
    );
    assert_eq!(b.decimal_places(), 3);
}
#[laravel::test(app=app)]
async fn wallet_fractional_balance_formats_second_selected_balance_at_first_selected_scale(
    _app: laravel::Application,
) {
    let (_, a, b, _) = fixture().await;
    assert_eq!(a.balance_float().await.unwrap(), "321.125");
    let policy = laravel::resolve::<Policy>().await.unwrap();
    assert_eq!(
        *policy.calls.lock().unwrap(),
        vec![(a.key(), false), (b.key(), false)]
    );
    assert_eq!(
        *policy.format_calls.lock().unwrap(),
        vec![("3000".into(), 3)]
    );
}
#[laravel::test(app=app)]
async fn holder_fractional_balance_preserves_selected_wallet_getter_and_formatter(
    _app: laravel::Application,
) {
    let (user, a, _, _) = fixture().await;
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert_eq!(service.balance_float(&user).await.unwrap(), "321.125");
    let policy = laravel::resolve::<Policy>().await.unwrap();
    assert_eq!(*policy.calls.lock().unwrap(), vec![(a.key(), false)]);
    assert_eq!(
        *policy.format_calls.lock().unwrap(),
        vec![("2000".into(), 2)]
    );
}
#[laravel::test(app=app)]
async fn configured_formatter_error_keeps_identity_and_does_not_change_database(
    _app: laravel::Application,
) {
    let (_, a, _, _) = fixture().await;
    let e = Error::from_parts(
        ErrorKind::Runtime,
        "format marker",
        "42",
        ErrorOrigin::External,
        None,
    );
    *laravel::resolve::<Policy>()
        .await
        .unwrap()
        .format_error
        .lock()
        .unwrap() = Some(e.clone());
    let actual = a
        .balance_float()
        .await
        .expect_err("configured formatter must be called");
    assert!(actual.same_instance(&e));
    assert_eq!(
        jwallet::models::Transaction::query()
            .get()
            .await
            .unwrap()
            .len(),
        3
    );
}
