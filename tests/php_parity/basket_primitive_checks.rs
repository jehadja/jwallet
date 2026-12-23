// Unregistered source preparation only; no compilation or execution credit.
// Behavior source: pinned BasketDto.php/ItemDto.php, commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
use jwallet::basket::{BasketDto, BasketKey, ItemDto, ItemDtoContract};
use serde_json::json;
use std::sync::Arc;

#[test]
fn metadata_returns_an_independent_primitive_array_value() {
    let input = json!({"hello": "world", "nested": [1, false, null]});
    let basket = BasketDto::new(vec![], input.clone(), None);
    let mut returned = basket.meta();
    assert_eq!(returned, input);
    returned["nested"][0] = json!(99);
    assert_eq!(basket.meta(), input);
}

#[test]
fn absent_extra_differs_from_explicit_empty_extra() {
    let absent = BasketDto::new(vec![], json!([]), None);
    assert!(absent.extra().is_none());
    let empty = BasketDto::new(vec![], json!([]), Some(json!([])));
    assert_eq!(empty.extra(), Some(json!([])));
}

#[test]
fn extra_payload_returns_an_independent_primitive_array_value() {
    let input = json!({"hello": "world", "nested": [1, false, null]});
    let basket = BasketDto::new(vec![], json!([]), Some(input.clone()));
    let mut returned = basket
        .extra()
        .expect("source extra was explicitly supplied");
    assert_eq!(returned, input);
    returned["nested"][0] = json!(99);
    assert_eq!(basket.extra(), Some(input));
}

#[test]
fn item_collections_keep_order_keys_and_actual_dto_references() {
    let product = crate::support::items::Item::new();
    let first: Arc<dyn ItemDtoContract + '_> = Arc::new(ItemDto::new(&product, 24, None, None));
    let second: Arc<dyn ItemDtoContract + '_> = Arc::new(ItemDto::new(&product, 26, None, None));
    let basket = BasketDto::new(
        vec![
            (BasketKey::Integer(7), first.clone()),
            (BasketKey::Text("code".to_owned()), second.clone()),
        ],
        json!([]),
        None,
    );
    let mut returned = basket.items();
    assert_eq!(returned.len(), 2);
    assert_eq!(returned[0].0, BasketKey::Integer(7));
    assert_eq!(returned[1].0, BasketKey::Text("code".to_owned()));
    assert!(Arc::ptr_eq(&returned[0].1, &first));
    assert!(Arc::ptr_eq(&returned[1].1, &second));
    returned.swap(0, 1);
    returned.clear();
    let retained = basket.items();
    assert_eq!(retained.len(), 2);
    assert!(Arc::ptr_eq(&retained[0].1, &first));
    assert!(Arc::ptr_eq(&retained[1].1, &second));
}

#[test]
fn direct_item_count_retains_signed_constructor_quantity() {
    let product = crate::support::items::Item::new();
    for quantity in [-2, 0, 24, 26] {
        let item = ItemDto::new(&product, quantity, None, None);
        assert_eq!(ItemDtoContract::count(&item), quantity);
    }
}
