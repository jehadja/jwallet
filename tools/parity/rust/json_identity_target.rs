//! Generated observations; native source expectations stay independent.
#[path = "json_identity_observer.rs"]
mod observer;
#[allow(dead_code, unused_imports)]
#[path = "../../../tests/support/mod.rs"]
mod support;
mod hosts {
    pub fn host_test_json_encode_success() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_success",
        )
    }
    pub fn host_test_json_encode_failed() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_failed",
        )
    }
    pub fn host_test_cart() -> laravel::Application {
        crate::observer::create_app("Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_cart")
    }
    pub fn host_test_math_interface() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_math_interface",
        )
    }
    pub fn host_test_transaction() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_transaction",
        )
    }
    pub fn host_test_transfer() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_transfer",
        )
    }
    pub fn host_test_wallet() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_wallet",
        )
    }
    pub fn host_test_database_service() -> laravel::Application {
        crate::observer::create_app(
            "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_database_service",
        )
    }
}
mod json_originals {
    // Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
    // Source: tests/Units/Service/JsonServiceTest.php.
    use jwallet::json::{JsonGraph, JsonNode, JsonService};

    #[laravel::test(app=crate::hosts::host_test_json_encode_success)]
    async fn test_json_encode_success(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let json_service = crate::observer::ObservedJson::new(
            laravel::resolve::<JsonService>().await.unwrap(),
            __recorder.clone(),
        );
        let null = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Null],
        };
        crate::observer::observed_eq!(
            &__recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_success::checkpoint:1",
            json_service.encode(&null).unwrap(),
            None
        );

        let array = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1]), JsonNode::Integer(1)],
        };
        let encoded = json_service.encode(&array).unwrap().unwrap_or_default();
        {
            let __actual_json_valid = serde_json::from_str::<serde_json::Value>(&encoded).is_ok();
            crate::observer::json_assertion(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_success::checkpoint:2",
                &encoded,
                __actual_json_valid,
            );
            assert!(__actual_json_valid);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_json_encode_failed)]
    async fn test_json_encode_failed(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let json_service = crate::observer::ObservedJson::new(
            laravel::resolve::<JsonService>().await.unwrap(),
            __recorder.clone(),
        );
        // $array = [1]; $array[] = &$array: node 0 actually points back to itself.
        let array = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1, 0]), JsonNode::Integer(1)],
        };
        crate::observer::observed_eq!(
            &__recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_failed::checkpoint:1",
            json_service.encode(&array).unwrap(),
            None
        );
    }
}
mod identity_originals {
    // Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
    // Source: tests/Units/Service/SingletonTest.php; retain actual referent identity.
    use crate::support::models::{
        TestTransaction as Transaction, TestTransfer as Transfer, TestWallet as Wallet,
    };
    use jwallet::cart::Cart;
    use jwallet::database::DatabaseService;
    use jwallet::math::MathOperations;

    #[laravel::test(app=crate::hosts::host_test_cart)]
    async fn test_cart(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<Cart>().await.unwrap();
        let second = laravel::resolve::<Cart>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_cart::checkpoint:1",
                "Bavix\\Wallet\\Objects\\Cart",
                &*first,
                &*second,
            );
            assert!(!__identity_equal);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_math_interface)]
    async fn test_math_interface(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<dyn MathOperations>().await.unwrap();
        let second = laravel::resolve::<dyn MathOperations>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_math_interface::checkpoint:1",
                "Bavix\\Wallet\\Internal\\Service\\MathServiceInterface",
                &*first,
                &*second,
            );
            assert!(__identity_equal);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_transaction)]
    async fn test_transaction(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<Transaction>().await.unwrap();
        let second = laravel::resolve::<Transaction>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_transaction::checkpoint:1",
                "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transaction",
                &*first,
                &*second,
            );
            assert!(!__identity_equal);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_transfer)]
    async fn test_transfer(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<Transfer>().await.unwrap();
        let second = laravel::resolve::<Transfer>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_transfer::checkpoint:1",
                "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transfer",
                &*first,
                &*second,
            );
            assert!(!__identity_equal);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_wallet)]
    async fn test_wallet(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<Wallet>().await.unwrap();
        let second = laravel::resolve::<Wallet>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_wallet::checkpoint:1",
                "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Wallet",
                &*first,
                &*second,
            );
            assert!(!__identity_equal);
        };
    }
    #[laravel::test(app=crate::hosts::host_test_database_service)]
    async fn test_database_service(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let first = laravel::resolve::<DatabaseService>().await.unwrap();
        let second = laravel::resolve::<DatabaseService>().await.unwrap();
        {
            let __identity_equal = crate::observer::identity(
                &__recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_database_service::checkpoint:1",
                "Bavix\\Wallet\\Internal\\Service\\DatabaseServiceInterface",
                &*first,
                &*second,
            );
            assert!(__identity_equal);
        };
    }
}
