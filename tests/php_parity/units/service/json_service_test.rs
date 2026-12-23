// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/JsonServiceTest.php.
use jwallet::json::{JsonGraph, JsonNode, JsonService};

#[laravel::test(app = crate::support::create_app)]
async fn test_json_encode_success(_app: laravel::Application) {
    let json_service = laravel::resolve::<JsonService>().await.unwrap();
    let null = JsonGraph {
        root: 0,
        nodes: vec![JsonNode::Null],
    };
    assert_eq!(json_service.encode(&null).unwrap(), None);

    let array = JsonGraph {
        root: 0,
        nodes: vec![JsonNode::Array(vec![1]), JsonNode::Integer(1)],
    };
    let encoded = json_service.encode(&array).unwrap().unwrap_or_default();
    assert!(serde_json::from_str::<serde_json::Value>(&encoded).is_ok());
}

#[laravel::test(app = crate::support::create_app)]
async fn test_json_encode_failed(_app: laravel::Application) {
    let json_service = laravel::resolve::<JsonService>().await.unwrap();
    // $array = [1]; $array[] = &$array: node 0 actually points back to itself.
    let array = JsonGraph {
        root: 0,
        nodes: vec![JsonNode::Array(vec![1, 0]), JsonNode::Integer(1)],
    };
    assert_eq!(json_service.encode(&array).unwrap(), None);
}
