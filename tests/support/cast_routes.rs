//! Source concrete/interface allocation and override routes, without wallet results.
use jwallet::{
    Error,
    cast::{CastService, WalletCast},
    models::{Wallet, WalletTarget},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
#[derive(Default)]
struct MarkerCalls {
    count: AtomicUsize,
    saves: Mutex<Vec<bool>>,
}
struct Marker {
    calls: Arc<MarkerCalls>,
}
#[async_trait::async_trait]
impl WalletCast for Marker {
    async fn get_wallet(
        &self,
        _target: WalletTarget<'_>,
        save: bool,
    ) -> Result<Arc<Wallet>, Error> {
        self.calls.count.fetch_add(1, Ordering::SeqCst);
        self.calls.saves.lock().unwrap().push(save);
        Err(Error::runtime("source-interface-route-marker"))
    }
}
fn marker_app() -> laravel::Application {
    let calls = Arc::new(MarkerCalls::default());
    crate::support::app_builder()
        .with_services(move |services| {
            let stored = calls.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
            let marker = Arc::new(Marker {
                calls: calls.clone(),
            });
            services.singleton_as(move |_| {
                let marker = marker.clone();
                async move { Ok(marker as Arc<dyn WalletCast>) }
            });
        })
        .create()
}
#[laravel::test(app=crate::support::create_app)]
async fn concrete_is_transient_while_interface_is_shared_as_pinned_php(_app: laravel::Application) {
    let first: Arc<CastService> = laravel::resolve::<CastService>().await.unwrap().into();
    let second: Arc<CastService> = laravel::resolve::<CastService>().await.unwrap().into();
    assert!(!Arc::ptr_eq(&first, &second));
    let iface: Arc<dyn WalletCast> = laravel::resolve::<dyn WalletCast>().await.unwrap().into();
    let again: Arc<dyn WalletCast> = laravel::resolve::<dyn WalletCast>().await.unwrap().into();
    assert!(Arc::ptr_eq(&iface, &again));
    let concrete: Arc<dyn WalletCast> = first;
    assert!(!Arc::ptr_eq(&concrete, &iface));
}
#[laravel::test(app=marker_app)]
async fn interface_override_changes_bought_goods_without_replacing_concrete_price_route(
    _app: laravel::Application,
) {
    use jwallet::product::Product;
    let buyer = crate::support::buyers::BuyerFactory::create()
        .await
        .unwrap();
    let item = crate::support::items::ItemFactory::create("real-route.example", 13, 1)
        .await
        .unwrap();
    let calls = laravel::resolve::<MarkerCalls>().await.unwrap();
    let _actual_concrete_result = item.amount_product(&buyer).await;
    assert_eq!(calls.count.load(Ordering::SeqCst), 0);
    let error = item
        .bought_goods(&[])
        .await
        .err()
        .expect("actual interface marker error");
    assert_eq!(error.message(), "source-interface-route-marker");
    assert_eq!(calls.count.load(Ordering::SeqCst), 1);
    assert_eq!(*calls.saves.lock().unwrap(), vec![true]);
}
