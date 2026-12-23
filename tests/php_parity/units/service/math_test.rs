// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/MathTest.php; preserve every original checkpoint.
use crate::support::{php_float, php_int};
use jwallet::ErrorKind;

#[laravel::test(app = crate::support::create_app)]
async fn test_abs_invalid_dataset_0(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        provider.abs(".").unwrap_err().kind(),
        ErrorKind::NumberFormat
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_abs_invalid_dataset_1(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        provider.abs("hello").unwrap_err().kind(),
        ErrorKind::NumberFormat
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_abs_invalid_dataset_2(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        provider.abs("--121").unwrap_err().kind(),
        ErrorKind::NumberFormat
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_abs_invalid_dataset_3(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        provider.abs("---121").unwrap_err().kind(),
        ErrorKind::NumberFormat
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_abs(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(php_int(&provider.abs(123).unwrap()), 123);
    assert_eq!(php_int(&provider.abs(-123).unwrap()), 123);
    assert_eq!(php_int(&provider.abs(0.0).unwrap()), 0);
    assert_eq!(php_int(&provider.abs(123.0).unwrap()), 123);
    assert_eq!(php_float(&provider.abs(123.11).unwrap()), 123.11);
    assert_eq!(php_float(&provider.abs(-123.11).unwrap()), 123.11);
    assert_eq!(php_int(&provider.abs("123.").unwrap()), 123);
    assert_eq!(php_float(&provider.abs(".11").unwrap()), 0.11);
    assert_eq!(php_float(&provider.abs("123.11").unwrap()), 123.11);
    assert_eq!(php_float(&provider.abs("-123.11").unwrap()), 123.11);
}

#[laravel::test(app = crate::support::create_app)]
async fn test_compare(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(provider.compare(1, 1).unwrap(), 0);
    assert_eq!(provider.compare(1, 2).unwrap(), -1);
    assert_eq!(provider.compare(2, 1).unwrap(), 1);
    assert_eq!(provider.compare(1.33, 1.33).unwrap(), 0);
    assert_eq!(provider.compare(1.44, 2).unwrap(), -1);
    assert_eq!(provider.compare(2, 1.44).unwrap(), 1);
    assert_eq!(provider.compare("1.33", "1.33").unwrap(), 0);
    assert_eq!(provider.compare("1.44", "2").unwrap(), -1);
    assert_eq!(provider.compare("2", "1.44").unwrap(), 1);
}

#[laravel::test(app = crate::support::create_app)]
async fn test_add(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        provider
            .compare(provider.add(1, 5, None).unwrap(), 6)
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(provider.add(-1, 5, None).unwrap(), 4)
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(provider.add(1.17, 4.83, None).unwrap(), 6.0)
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(provider.add(-1.44, 5.43, None).unwrap(), 3.99)
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .add("4.331733759839529271053448625299468628", 1.4, None)
                    .unwrap(),
                "5.731733759839529271053448625299468628"
            )
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .add(
                        "5.731733759839529271053448625299468628",
                        "-5.731733759839529271053448625299468627",
                        None
                    )
                    .unwrap(),
                "0.000000000000000000000000000000000001"
            )
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_sub(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(php_int(&provider.sub(1, 5, None).unwrap()), -4);
    assert_eq!(php_int(&provider.sub(-1, 5, None).unwrap()), -6);
    assert_eq!(php_float(&provider.sub(1.17, 4.83, None).unwrap()), -3.66);
    assert_eq!(php_float(&provider.sub(-1.44, 5.43, None).unwrap()), -6.87);
    assert_eq!(
        provider
            .compare(
                provider
                    .sub("4.331733759839529271053448625299468628", 1.4, None)
                    .unwrap(),
                "2.931733759839529271053448625299468628"
            )
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .sub(
                        "5.731733759839529271053448625299468628",
                        "5.731733759839529271053448625299468627",
                        None
                    )
                    .unwrap(),
                "0.000000000000000000000000000000000001"
            )
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_div(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(php_float(&provider.div(1, 5, None).unwrap()), 0.2);
    assert_eq!(php_float(&provider.div(-1, 5, None).unwrap()), -0.2);
    assert_eq!(
        php_float(&provider.div(1.17, 4.83, Some(14)).unwrap()),
        0.24223602484472
    );
    assert_eq!(
        php_float(&provider.div(-1.44, 5.43, Some(14)).unwrap()),
        -0.26519337016574
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .div("4.331733759839529271053448625299468628", 1.4, None)
                    .unwrap(),
                "3.0940955427425209078953204466424775914285714285714285714285714285"
            )
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .div(
                        "5.731733759839529271053448625299468628",
                        "5.731733759839529271053448625299468627",
                        None
                    )
                    .unwrap(),
                "1.0000000000000000000000000000000000001744672802157504419105369811"
            )
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_mul(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(php_int(&provider.mul(1, 5, None).unwrap()), 5);
    assert_eq!(php_int(&provider.mul(-1, 5, None).unwrap()), -5);
    assert_eq!(php_float(&provider.mul(1.17, 4.83, None).unwrap()), 5.6511);
    assert_eq!(
        php_float(&provider.mul(-1.44, 5.43, None).unwrap()),
        -7.8192
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .mul("4.331733759839529271053448625299468628", 1.4, None)
                    .unwrap(),
                "6.0644272637753409794748280754192560792000000000000000000000000000"
            )
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .mul(
                        "5.731733759839529271053448625299468628",
                        "5.731733759839529271053448625299468627",
                        None
                    )
                    .unwrap(),
                "32.8527718936841866108362353549577464458763784076112941028307058338"
            )
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_pow(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(php_int(&provider.pow(1, 5, None).unwrap()), 1);
    assert_eq!(php_int(&provider.pow(-1, 5, None).unwrap()), -1);
    assert_eq!(php_float(&provider.pow(1.17, 4, None).unwrap()), 1.87388721);
    assert_eq!(
        php_float(&provider.pow(-1.44, 5, None).unwrap()),
        -6.1917364224
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .pow("4.331733759839529271053448625299468628", 14, None)
                    .unwrap(),
                "818963567.1194514424328910747572247977826032927674623819207642247854744523"
            )
            .unwrap(),
        0
    );
    assert_eq!(
        provider
            .compare(
                provider
                    .pow("5.731733759839529271053448625299468628", 6, None)
                    .unwrap(),
                "35458.1485207464760293448564751702377579632773756221209731837301291644"
            )
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_ceil(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(provider.ceil(35458).unwrap(), "35458");
    assert_eq!(provider.ceil("35458.00000000").unwrap(), "35458");
    assert_eq!(provider.ceil(35458.0000001).unwrap(), "35459");
    assert_eq!(provider.ceil(35458.4).unwrap(), "35459");
    assert_eq!(provider.ceil(35458.5).unwrap(), "35459");
    assert_eq!(provider.ceil(35458.6).unwrap(), "35459");
    assert_eq!(
        provider
            .ceil("35458.1485207464760293448564751702377579632773756221209731837301291644")
            .unwrap(),
        "35459"
    );
    assert_eq!(provider.ceil(-35458).unwrap(), "-35458");
    assert_eq!(provider.ceil(-35458.0000001).unwrap(), "-35458");
    assert_eq!(provider.ceil(-35458.4).unwrap(), "-35458");
    assert_eq!(provider.ceil(-35458.5).unwrap(), "-35458");
    assert_eq!(provider.ceil(-35458.6).unwrap(), "-35458");
    assert_eq!(
        provider
            .ceil("-35458.1485207464760293448564751702377579632773756221209731837301291644")
            .unwrap(),
        "-35458"
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_floor(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(provider.floor(35458).unwrap(), "35458");
    assert_eq!(provider.floor("35458.00000000").unwrap(), "35458");
    assert_eq!(provider.floor(35458.0000001).unwrap(), "35458");
    assert_eq!(provider.floor(35458.4).unwrap(), "35458");
    assert_eq!(provider.floor(35458.5).unwrap(), "35458");
    assert_eq!(provider.floor(35458.6).unwrap(), "35458");
    assert_eq!(
        provider
            .floor("35458.1485207464760293448564751702377579632773756221209731837301291644")
            .unwrap(),
        "35458"
    );
    assert_eq!(provider.floor(-35458).unwrap(), "-35458");
    assert_eq!(provider.floor(-35458.0000001).unwrap(), "-35459");
    assert_eq!(provider.floor(-35458.4).unwrap(), "-35459");
    assert_eq!(provider.floor(-35458.5).unwrap(), "-35459");
    assert_eq!(provider.floor(-35458.6).unwrap(), "-35459");
    assert_eq!(
        provider
            .floor("-35458.1485207464760293448564751702377579632773756221209731837301291644")
            .unwrap(),
        "-35459"
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_round(_app: laravel::Application) {
    let provider = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(provider.round(35458, 0).unwrap(), "35458");
    assert_eq!(provider.round("35458.00000000", 0).unwrap(), "35458");
    assert_eq!(provider.round(35458.0000001, 0).unwrap(), "35458");
    assert_eq!(provider.round(35458.4, 0).unwrap(), "35458");
    assert_eq!(provider.round(35458.5, 0).unwrap(), "35459");
    assert_eq!(provider.round(35458.6, 0).unwrap(), "35459");
    assert_eq!(
        provider
            .round(
                "35458.1485207464760293448564751702377579632773756221209731837301291644",
                0
            )
            .unwrap(),
        "35458"
    );
    assert_eq!(provider.round(-35458, 0).unwrap(), "-35458");
    assert_eq!(provider.round(-35458.0000001, 0).unwrap(), "-35458");
    assert_eq!(provider.round(-35458.4, 0).unwrap(), "-35458");
    assert_eq!(provider.round(-35458.5, 0).unwrap(), "-35459");
    assert_eq!(provider.round(-35458.6, 0).unwrap(), "-35459");
    assert_eq!(
        provider
            .round(
                "-35458.1485207464760293448564751702377579632773756221209731837301291644",
                0
            )
            .unwrap(),
        "-35458"
    );
}
