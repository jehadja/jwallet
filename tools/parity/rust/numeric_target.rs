//! Generated numeric observation target; source assertions are delegated unchanged.
// Exact host import retains original fixtures; unused fixture APIs are intentional in this separate target.
#[path = "numeric_observer.rs"]
mod observer;
#[allow(dead_code, unused_imports)]
#[path = "../../../tests/support/mod.rs"]
mod support;
mod hosts {
    pub fn host_test_float_value_d_p3() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p3",
        )
    }
    pub fn host_test_float_value_d_p2() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p2",
        )
    }
    pub fn host_test_int_value_d_p3() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p3",
        )
    }
    pub fn host_test_int_value_d_p2() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p2",
        )
    }
    pub fn host_test_abs_invalid_dataset_0() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid#dataset:0",
        )
    }
    pub fn host_test_abs_invalid_dataset_1() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid#dataset:1",
        )
    }
    pub fn host_test_abs_invalid_dataset_2() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid#dataset:2",
        )
    }
    pub fn host_test_abs_invalid_dataset_3() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid#dataset:3",
        )
    }
    pub fn host_test_abs() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs")
    }
    pub fn host_test_compare() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare")
    }
    pub fn host_test_add() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add")
    }
    pub fn host_test_sub() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub")
    }
    pub fn host_test_div() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div")
    }
    pub fn host_test_mul() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul")
    }
    pub fn host_test_pow() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow")
    }
    pub fn host_test_ceil() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil")
    }
    pub fn host_test_floor() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor")
    }
    pub fn host_test_round() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round")
    }
}
mod numeric_math {
    #[allow(unused_imports)]
    use crate::support::{php_float, php_int};
    #[allow(unused_imports)]
    use jwallet::ErrorKind;
    #[laravel::test(app=crate::hosts::host_test_abs_invalid_dataset_0)]
    async fn test_abs_invalid_dataset_0(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid::checkpoint:1",
            provider.abs(".").unwrap_err().kind(),
            ErrorKind::NumberFormat
        );
    }

    #[laravel::test(app=crate::hosts::host_test_abs_invalid_dataset_1)]
    async fn test_abs_invalid_dataset_1(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid::checkpoint:1",
            provider.abs("hello").unwrap_err().kind(),
            ErrorKind::NumberFormat
        );
    }

    #[laravel::test(app=crate::hosts::host_test_abs_invalid_dataset_2)]
    async fn test_abs_invalid_dataset_2(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid::checkpoint:1",
            provider.abs("--121").unwrap_err().kind(),
            ErrorKind::NumberFormat
        );
    }

    #[laravel::test(app=crate::hosts::host_test_abs_invalid_dataset_3)]
    async fn test_abs_invalid_dataset_3(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs_invalid::checkpoint:1",
            provider.abs("---121").unwrap_err().kind(),
            ErrorKind::NumberFormat
        );
    }

    #[laravel::test(app=crate::hosts::host_test_abs)]
    async fn test_abs(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:1",
            php_int(&provider.abs(123).unwrap()),
            123
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:2",
            php_int(&provider.abs(-123).unwrap()),
            123
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:3",
            php_int(&provider.abs(0.0).unwrap()),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:4",
            php_int(&provider.abs(123.0).unwrap()),
            123
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:5",
            php_float(&provider.abs(123.11).unwrap()),
            123.11
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:6",
            php_float(&provider.abs(-123.11).unwrap()),
            123.11
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:7",
            php_int(&provider.abs("123.").unwrap()),
            123
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:8",
            php_float(&provider.abs(".11").unwrap()),
            0.11
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:9",
            php_float(&provider.abs("123.11").unwrap()),
            123.11
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs::checkpoint:10",
            php_float(&provider.abs("-123.11").unwrap()),
            123.11
        );
    }

    #[laravel::test(app=crate::hosts::host_test_compare)]
    async fn test_compare(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:1",
            provider.compare(1, 1).unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:2",
            provider.compare(1, 2).unwrap(),
            -1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:3",
            provider.compare(2, 1).unwrap(),
            1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:4",
            provider.compare(1.33, 1.33).unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:5",
            provider.compare(1.44, 2).unwrap(),
            -1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:6",
            provider.compare(2, 1.44).unwrap(),
            1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:7",
            provider.compare("1.33", "1.33").unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:8",
            provider.compare("1.44", "2").unwrap(),
            -1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_compare::checkpoint:9",
            provider.compare("2", "1.44").unwrap(),
            1
        );
    }

    #[laravel::test(app=crate::hosts::host_test_add)]
    async fn test_add(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:1",
            provider
                .compare(provider.add(1, 5, None).unwrap(), 6)
                .unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:2",
            provider
                .compare(provider.add(-1, 5, None).unwrap(), 4)
                .unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:3",
            provider
                .compare(provider.add(1.17, 4.83, None).unwrap(), 6.0)
                .unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:4",
            provider
                .compare(provider.add(-1.44, 5.43, None).unwrap(), 3.99)
                .unwrap(),
            0
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:5",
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
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:6",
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

    #[laravel::test(app=crate::hosts::host_test_sub)]
    async fn test_sub(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:1",
            php_int(&provider.sub(1, 5, None).unwrap()),
            -4
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:2",
            php_int(&provider.sub(-1, 5, None).unwrap()),
            -6
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:3",
            php_float(&provider.sub(1.17, 4.83, None).unwrap()),
            -3.66
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:4",
            php_float(&provider.sub(-1.44, 5.43, None).unwrap()),
            -6.87
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:5",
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
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_sub::checkpoint:6",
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

    #[laravel::test(app=crate::hosts::host_test_div)]
    async fn test_div(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:1",
            php_float(&provider.div(1, 5, None).unwrap()),
            0.2
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:2",
            php_float(&provider.div(-1, 5, None).unwrap()),
            -0.2
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:3",
            php_float(&provider.div(1.17, 4.83, Some(14)).unwrap()),
            0.24223602484472
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:4",
            php_float(&provider.div(-1.44, 5.43, Some(14)).unwrap()),
            -0.26519337016574
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:5",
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
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_div::checkpoint:6",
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

    #[laravel::test(app=crate::hosts::host_test_mul)]
    async fn test_mul(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:1",
            php_int(&provider.mul(1, 5, None).unwrap()),
            5
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:2",
            php_int(&provider.mul(-1, 5, None).unwrap()),
            -5
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:3",
            php_float(&provider.mul(1.17, 4.83, None).unwrap()),
            5.6511
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:4",
            php_float(&provider.mul(-1.44, 5.43, None).unwrap()),
            -7.8192
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:5",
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
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_mul::checkpoint:6",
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

    #[laravel::test(app=crate::hosts::host_test_pow)]
    async fn test_pow(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:1",
            php_int(&provider.pow(1, 5, None).unwrap()),
            1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:2",
            php_int(&provider.pow(-1, 5, None).unwrap()),
            -1
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:3",
            php_float(&provider.pow(1.17, 4, None).unwrap()),
            1.87388721
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:4",
            php_float(&provider.pow(-1.44, 5, None).unwrap()),
            -6.1917364224
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:5",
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
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_pow::checkpoint:6",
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

    #[laravel::test(app=crate::hosts::host_test_ceil)]
    async fn test_ceil(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:1",
            provider.ceil(35458).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:2",
            provider.ceil("35458.00000000").unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:3",
            provider.ceil(35458.0000001).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:4",
            provider.ceil(35458.4).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:5",
            provider.ceil(35458.5).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:6",
            provider.ceil(35458.6).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:7",
            provider
                .ceil("35458.1485207464760293448564751702377579632773756221209731837301291644")
                .unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:8",
            provider.ceil(-35458).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:9",
            provider.ceil(-35458.0000001).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:10",
            provider.ceil(-35458.4).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:11",
            provider.ceil(-35458.5).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:12",
            provider.ceil(-35458.6).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_ceil::checkpoint:13",
            provider
                .ceil("-35458.1485207464760293448564751702377579632773756221209731837301291644")
                .unwrap(),
            "-35458"
        );
    }

    #[laravel::test(app=crate::hosts::host_test_floor)]
    async fn test_floor(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:1",
            provider.floor(35458).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:2",
            provider.floor("35458.00000000").unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:3",
            provider.floor(35458.0000001).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:4",
            provider.floor(35458.4).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:5",
            provider.floor(35458.5).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:6",
            provider.floor(35458.6).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:7",
            provider
                .floor("35458.1485207464760293448564751702377579632773756221209731837301291644")
                .unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:8",
            provider.floor(-35458).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:9",
            provider.floor(-35458.0000001).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:10",
            provider.floor(-35458.4).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:11",
            provider.floor(-35458.5).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:12",
            provider.floor(-35458.6).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_floor::checkpoint:13",
            provider
                .floor("-35458.1485207464760293448564751702377579632773756221209731837301291644")
                .unwrap(),
            "-35459"
        );
    }

    #[laravel::test(app=crate::hosts::host_test_round)]
    async fn test_round(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let provider = jwallet::math::Math::from(crate::observer::observe_math(
            laravel::resolve::<dyn jwallet::math::MathOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:1",
            provider.round(35458, 0).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:2",
            provider.round("35458.00000000", 0).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:3",
            provider.round(35458.0000001, 0).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:4",
            provider.round(35458.4, 0).unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:5",
            provider.round(35458.5, 0).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:6",
            provider.round(35458.6, 0).unwrap(),
            "35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:7",
            provider
                .round(
                    "35458.1485207464760293448564751702377579632773756221209731837301291644",
                    0
                )
                .unwrap(),
            "35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:8",
            provider.round(-35458, 0).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:9",
            provider.round(-35458.0000001, 0).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:10",
            provider.round(-35458.4, 0).unwrap(),
            "-35458"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:11",
            provider.round(-35458.5, 0).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:12",
            provider.round(-35458.6, 0).unwrap(),
            "-35459"
        );
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_round::checkpoint:13",
            provider
                .round(
                    "-35458.1485207464760293448564751702377579632773756221209731837301291644",
                    0
                )
                .unwrap(),
            "-35458"
        );
    }
}
mod numeric_formatter {
    #[allow(unused_imports)]
    use crate::support::{php_float, php_int};
    #[allow(unused_imports)]
    use jwallet::ErrorKind;
    #[laravel::test(app=crate::hosts::host_test_float_value_d_p3)]
    async fn test_float_value_d_p3(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let formatter = jwallet::formatter::Formatter::from(crate::observer::observe_formatter(
            laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        let result = formatter.float_value("12345", 3).unwrap();
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p3::checkpoint:1",
            result,
            "12.345"
        );
    }

    #[laravel::test(app=crate::hosts::host_test_float_value_d_p2)]
    async fn test_float_value_d_p2(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let formatter = jwallet::formatter::Formatter::from(crate::observer::observe_formatter(
            laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        let result = formatter.float_value("12345", 2).unwrap();
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p2::checkpoint:1",
            result,
            "123.45"
        );
    }

    #[laravel::test(app=crate::hosts::host_test_int_value_d_p3)]
    async fn test_int_value_d_p3(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let formatter = jwallet::formatter::Formatter::from(crate::observer::observe_formatter(
            laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        let result = formatter.int_value("12.345", 3).unwrap();
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p3::checkpoint:1",
            result,
            "12345"
        );
    }

    #[laravel::test(app=crate::hosts::host_test_int_value_d_p2)]
    async fn test_int_value_d_p2(_app: laravel::Application) {
        let __numeric_guard = crate::observer::CaseGuard::enter().await;
        let __numeric_recorder = __numeric_guard.recorder();

        let formatter = jwallet::formatter::Formatter::from(crate::observer::observe_formatter(
            laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
                .await
                .unwrap(),
            __numeric_recorder.clone(),
        ));
        let result = formatter.int_value("123.45", 2).unwrap();
        crate::observer::observed_assert_eq!(
            &*__numeric_recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p2::checkpoint:1",
            result,
            "12345"
        );
    }
}
