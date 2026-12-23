// Source-derived semantic controls for the pinned empty-cart exception (MIT).
use jwallet::{ErrorKind, ErrorOrigin, cart::Cart};

#[laravel::test(app = crate::support::create_app)]
async fn empty_cart_error_matches_pinned_package_fields(_app: laravel::Application) {
    let cart = laravel::resolve::<Cart<'static>>().await.unwrap();
    let error = cart
        .get_basket_dto()
        .err()
        .expect("actual empty Cart must return its source error");
    assert_eq!(error.kind(), ErrorKind::CartEmpty);
    assert_eq!(error.message(), "Cart is empty");
    assert_eq!(error.code(), "128");
    assert_eq!(error.origin(), ErrorOrigin::Package);
    assert!(error.previous().is_none());
}

#[laravel::test(app = crate::support::create_app)]
async fn independent_empty_calls_create_new_errors_and_clone_retains_one(
    _app: laravel::Application,
) {
    let cart = laravel::resolve::<Cart<'static>>().await.unwrap();
    let first = cart
        .get_basket_dto()
        .err()
        .expect("first real empty Cart call must return an error");
    let second = cart
        .get_basket_dto()
        .err()
        .expect("second real empty Cart call must return an error");
    assert!(!first.same_instance(&second));
    let retained = first.clone();
    assert!(first.same_instance(&retained));
    assert!(!second.same_instance(&retained));
}
