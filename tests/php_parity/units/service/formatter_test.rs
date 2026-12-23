// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/FormatterTest.php.

#[laravel::test(app = crate::support::create_app)]
async fn test_float_value_d_p3(_app: laravel::Application) {
    let formatter = jwallet::formatter::Formatter::from(
        laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
            .await
            .unwrap(),
    );
    let result = formatter.float_value("12345", 3).unwrap();
    assert_eq!(result, "12.345");
}

#[laravel::test(app = crate::support::create_app)]
async fn test_float_value_d_p2(_app: laravel::Application) {
    let formatter = jwallet::formatter::Formatter::from(
        laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
            .await
            .unwrap(),
    );
    let result = formatter.float_value("12345", 2).unwrap();
    assert_eq!(result, "123.45");
}

#[laravel::test(app = crate::support::create_app)]
async fn test_int_value_d_p3(_app: laravel::Application) {
    let formatter = jwallet::formatter::Formatter::from(
        laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
            .await
            .unwrap(),
    );
    let result = formatter.int_value("12.345", 3).unwrap();
    assert_eq!(result, "12345");
}

#[laravel::test(app = crate::support::create_app)]
async fn test_int_value_d_p2(_app: laravel::Application) {
    let formatter = jwallet::formatter::Formatter::from(
        laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
            .await
            .unwrap(),
    );
    let result = formatter.int_value("123.45", 2).unwrap();
    assert_eq!(result, "12345");
}
