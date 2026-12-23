//! Pending amounts round before adding booked minor units; batches aggregate before rounding.
use crate::support::users::UserFactory;
use jwallet::preparation::ConsistencyPolicy;
use jwallet::{database::DatabaseService, regulator::RegulatorService};
use std::sync::Arc;

struct FractionalMinorUnits;
impl ConsistencyPolicy for FractionalMinorUnits {
    fn allow_fractional_minor_units(&self) -> bool {
        true
    }
}

/// Exercise the explicit PHP compatibility policy independently of strict postings.
pub(crate) fn legacy_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton_as(async |_| {
                Ok(Arc::new(FractionalMinorUnits) as Arc<dyn ConsistencyPolicy>)
            });
        })
        .create()
}

#[laravel::test(app=legacy_app)]
async fn fractional_minor_delta_is_visible_inside_the_outer_transaction(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            user.deposit_with_options("0.6", None, true).await?;
            assert_eq!(user.balance_int().await?, 1);
            assert_eq!(
                laravel::resolve::<RegulatorService>()
                    .await
                    .map_err(jwallet::Error::from_framework_transport)?
                    .diff(&wallet)
                    .unwrap(),
                "1"
            );
            Ok(true)
        })
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1);
}
#[laravel::test(app=legacy_app)]
async fn half_unit_rounds_as_a_delta_when_the_booked_balance_is_negative(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.force_withdraw(1, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), -1);
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            wallet.deposit("0.5", None, true).await?;
            assert_eq!(wallet.balance_int().await?, 0);
            Ok(true)
        })
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
}
#[laravel::test(app=legacy_app)]
async fn fractional_self_transfer_aggregates_both_legs_before_rounding(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let transfer = user.force_transfer(&user, "0.5").await.unwrap();
    assert_eq!(transfer.withdraw().await.unwrap().unwrap().amount(), "-0.5");
    assert_eq!(transfer.deposit().await.unwrap().unwrap().amount(), "0.5");
    assert_eq!(user.balance_int().await.unwrap(), 0);
}
