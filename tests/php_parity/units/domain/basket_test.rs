// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/BasketTest.php.
use jwallet::basket::BasketDto;

#[laravel::test(app = crate::support::create_app)]
async fn test_meta(_app: laravel::Application) {
    let basket1 = BasketDto::new(vec![], serde_json::json!([]), None);
    // The source getter is array-typed: empty array is the relevant assertEmpty case.
    assert!(crate::support::php_array_same(
        &serde_json::json!([]),
        &basket1.meta()
    ));
    let basket2 = BasketDto::new(vec![], serde_json::json!({"hello":"world"}), None);
    assert!(crate::support::php_array_same(
        &serde_json::json!({"hello":"world"}),
        &basket2.meta()
    ));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_extra(_app: laravel::Application) {
    let basket1 = BasketDto::new(vec![], serde_json::json!([]), None);
    assert!(basket1.extra().is_none());
    let basket2 = BasketDto::new(
        vec![],
        serde_json::json!([]),
        Some(serde_json::json!({"hello":"world"})),
    );
    assert!(crate::support::php_array_same(
        &serde_json::json!({"hello":"world"}),
        &basket2.extra().unwrap()
    ));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_empty(_app: laravel::Application) {
    let basket = BasketDto::new(vec![], serde_json::json!([]), None);
    assert!(basket.items().is_empty());
    assert!(crate::support::php_array_same(
        &serde_json::json!([]),
        &basket.meta()
    ));
    assert_eq!(basket.count(), 0);
}

#[laravel::test(app = crate::support::create_app)]
async fn test_count(_app: laravel::Application) {
    use jwallet::basket::{BasketKey, ItemDto};
    use std::sync::Arc;
    let item = crate::support::items::Item::new();
    let product_dto1 = Arc::new(ItemDto::new(&item, 24, None, None));
    let product_dto2 = Arc::new(ItemDto::new(&item, 26, None, None));
    let basket = BasketDto::new(
        vec![
            (BasketKey::Integer(0), product_dto1),
            (BasketKey::Integer(1), product_dto2),
        ],
        serde_json::json!([]),
        None,
    );
    assert!(crate::support::php_array_same(
        &serde_json::json!([]),
        &basket.meta()
    ));
    assert_eq!(basket.count(), 2);
    let items = basket.items();
    let mut cursor = items.iter();
    let current = cursor.next();
    assert!(current.is_some());
    assert_eq!(current.unwrap().0, BasketKey::Integer(0));
    assert_eq!(current.unwrap().1.count(), 24);
    let current = cursor.next();
    assert!(current.is_some());
    assert_eq!(current.unwrap().1.count(), 26);
    assert_eq!(current.unwrap().0, BasketKey::Integer(1));
}
