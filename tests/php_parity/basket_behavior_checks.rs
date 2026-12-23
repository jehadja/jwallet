//! Supplemental source contracts for BasketDto/ItemDto, separate from PHP originals.
use jwallet::{
    Error, ErrorKind, MinorAmount,
    basket::{BasketContract, BasketDto, BasketKey, ItemDto, ItemDtoContract},
    models::{Wallet, WalletTarget},
    product::Product,
};
use serde_json::json;
use std::sync::{Arc, Mutex};

type Visits = Arc<Mutex<Vec<&'static str>>>;

struct Entry<'a> {
    product: &'a dyn Product,
    products: Vec<&'a dyn Product>,
    quantity: i64,
    name: &'static str,
    visits: Visits,
    failure: Option<Error>,
}
impl ItemDtoContract for Entry<'_> {
    fn get_items(&self) -> Result<Vec<&dyn Product>, Error> {
        self.visits.lock().unwrap().push(self.name);
        match &self.failure {
            Some(error) => Err(error.clone()),
            None => Ok(self.products.clone()),
        }
    }
    fn count(&self) -> i64 {
        self.quantity
    }
    fn product(&self) -> &dyn Product {
        self.product
    }
    fn price_per_item(&self) -> Option<MinorAmount> {
        None
    }
    fn receiving(&self) -> Option<&WalletTarget<'_>> {
        None
    }
}

#[test]
fn empty_basket_is_operational() {
    let basket = BasketDto::new(vec![], json!([]), None);
    assert_eq!(BasketContract::total(&basket).unwrap(), 0);
    assert!(BasketContract::cursor(&basket).next().is_none());
}

#[test]
fn item_expansion_repeats_the_actual_product_referent() {
    let product = crate::support::items::Item::new();
    let expected: &dyn Product = &product;
    for quantity in [0, 1, 3] {
        let dto = ItemDto::new(expected, quantity, None, None);
        let actual = dto.get_items().unwrap();
        assert_eq!(actual.len(), usize::try_from(quantity).unwrap());
        assert!(actual.into_iter().all(|item| std::ptr::eq(item, expected)));
        assert!(std::ptr::eq(dto.product(), expected));
    }
}

#[test]
fn item_price_retains_null_integer_and_exact_text() {
    let product = crate::support::items::Item::new();
    for price in [
        None,
        Some(MinorAmount::Integer(-7)),
        Some(MinorAmount::Text("+00012".into())),
    ] {
        let dto = ItemDto::new(&product, 1, price.clone(), None);
        assert_eq!(dto.price_per_item(), price);
    }
}

#[test]
fn item_receiving_retains_the_selected_holder_and_wallet_referents() {
    let product = crate::support::items::Item::new();
    let holder = crate::support::items::Item::new();
    let dto = ItemDto::new(&product, 1, None, Some(WalletTarget::Holder(&holder)));
    match dto.receiving() {
        Some(WalletTarget::Holder(actual)) => {
            let expected: &dyn jwallet::models::WalletOwner = &holder;
            assert!(std::ptr::eq(*actual, expected));
        }
        _ => panic!("source retains the supplied holder"),
    }
    let wallet = Wallet::default();
    let dto = ItemDto::new(&product, 1, None, Some(WalletTarget::Wallet(&wallet)));
    match dto.receiving() {
        Some(WalletTarget::Wallet(actual)) => assert!(std::ptr::eq(*actual, &wallet)),
        _ => panic!("source retains the supplied wallet"),
    }
    assert!(ItemDto::new(&product, 1, None, None).receiving().is_none());
}

#[test]
fn negative_item_quantity_is_rejected() {
    let product = crate::support::items::Item::new();
    for quantity in [-1, i64::MIN] {
        let error = ItemDto::new(&product, quantity, None, None)
            .get_items()
            .err()
            .expect("negative expansion quantity must fail");
        assert_eq!(error.kind(), ErrorKind::InvalidQuantity);
    }
}

#[test]
fn cursor_is_lazy_and_keeps_entry_and_expansion_order() {
    let first = crate::support::items::Item::new();
    let second = crate::support::items::Item::new();
    let a: &dyn Product = &first;
    let b: &dyn Product = &second;
    let visits = Visits::default();
    let entry = |name, products| {
        Arc::new(Entry {
            product: a,
            products,
            quantity: 999,
            name,
            visits: visits.clone(),
            failure: None,
        }) as Arc<dyn ItemDtoContract + '_>
    };
    let basket = BasketDto::new(
        vec![
            (BasketKey::Integer(7), entry("empty", vec![])),
            (BasketKey::Text("sku".into()), entry("first", vec![a, b])),
            (BasketKey::Integer(2), entry("last", vec![a])),
        ],
        json!([]),
        None,
    );
    let mut cursor = BasketContract::cursor(&basket);
    assert!(visits.lock().unwrap().is_empty());
    let actual = cursor.next();
    assert!(
        actual.is_some(),
        "source cursor yields the first nonempty expansion"
    );
    assert!(std::ptr::eq(actual.unwrap().unwrap(), a));
    assert_eq!(*visits.lock().unwrap(), vec!["empty", "first"]);
    assert!(std::ptr::eq(cursor.next().unwrap().unwrap(), b));
    assert_eq!(*visits.lock().unwrap(), vec!["empty", "first"]);
    assert!(std::ptr::eq(cursor.next().unwrap().unwrap(), a));
    assert_eq!(*visits.lock().unwrap(), vec!["empty", "first", "last"]);
    assert!(cursor.next().is_none());
    assert!(cursor.next().is_none());
}

#[test]
fn cursor_preserves_the_first_error_and_stops_before_later_entries() {
    let product = crate::support::items::Item::new();
    let prior = Error::runtime("prior");
    let failure = Error::runtime("getItems failure").with_previous(prior.clone());
    let visits = Visits::default();
    let failing: Arc<dyn ItemDtoContract + '_> = Arc::new(Entry {
        product: &product,
        products: vec![],
        quantity: 1,
        name: "failure",
        visits: visits.clone(),
        failure: Some(failure.clone()),
    });
    let later: Arc<dyn ItemDtoContract + '_> = Arc::new(Entry {
        product: &product,
        products: vec![&product],
        quantity: 1,
        name: "unreached",
        visits: visits.clone(),
        failure: None,
    });
    let basket = BasketDto::new(
        vec![
            (BasketKey::Integer(0), failing),
            (BasketKey::Integer(1), later),
        ],
        json!([]),
        None,
    );
    let mut cursor = BasketContract::cursor(&basket);
    assert!(visits.lock().unwrap().is_empty());
    let actual = cursor.next();
    assert!(
        actual.is_some(),
        "source getItems error reaches cursor consumer"
    );
    let error = actual.unwrap().err().expect("source callback error");
    assert!(error.same_instance(&failure));
    assert!(error.previous().unwrap().same_instance(&prior));
    assert!(cursor.next().is_none());
    assert_eq!(*visits.lock().unwrap(), vec!["failure"]);
}

#[test]
fn total_counts_actual_yields_instead_of_dto_counts_and_restarts_each_call() {
    let product = crate::support::items::Item::new();
    let visits = Visits::default();
    let mut entries = Vec::new();
    for (name, quantity, products) in [
        (
            "first",
            900,
            vec![&product as &dyn Product, &product as &dyn Product],
        ),
        ("empty", 50, vec![]),
        ("last", -1, vec![&product as &dyn Product]),
    ] {
        let dto: Arc<dyn ItemDtoContract + '_> = Arc::new(Entry {
            product: &product,
            products,
            quantity,
            name,
            visits: visits.clone(),
            failure: None,
        });
        entries.push((BasketKey::Text(name.into()), dto));
    }
    let basket = BasketDto::new(entries, json!([]), None);
    assert_eq!(BasketContract::total(&basket).unwrap(), 3);
    assert_eq!(*visits.lock().unwrap(), vec!["first", "empty", "last"]);
    assert_eq!(BasketContract::total(&basket).unwrap(), 3);
    assert_eq!(
        *visits.lock().unwrap(),
        vec!["first", "empty", "last", "first", "empty", "last"]
    );
}

#[test]
fn total_preserves_callback_error_identity_and_does_not_read_later_entries() {
    let product = crate::support::items::Item::new();
    let failure = Error::runtime("total getItems failure");
    let visits = Visits::default();
    let first: Arc<dyn ItemDtoContract + '_> = Arc::new(Entry {
        product: &product,
        products: vec![],
        quantity: 0,
        name: "failure",
        visits: visits.clone(),
        failure: Some(failure.clone()),
    });
    let later: Arc<dyn ItemDtoContract + '_> = Arc::new(Entry {
        product: &product,
        products: vec![&product],
        quantity: 1,
        name: "unreached",
        visits: visits.clone(),
        failure: None,
    });
    let basket = BasketDto::new(
        vec![
            (BasketKey::Integer(0), first),
            (BasketKey::Integer(1), later),
        ],
        json!([]),
        None,
    );
    let error = BasketContract::total(&basket)
        .expect_err("source iterator_count propagates getItems failure");
    assert!(error.same_instance(&failure));
    assert_eq!(*visits.lock().unwrap(), vec!["failure"]);
}
