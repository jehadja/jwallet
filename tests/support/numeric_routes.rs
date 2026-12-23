//! Source numeric interface identity/input/capture controls; no numeric answers.
use jwallet::{
    Error, NumberInput,
    formatter::{Formatter, FormatterOperations, FormatterService},
    math::{Math, MathOperations, MathService},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
#[derive(Debug)]
struct Call {
    operation: &'static str,
    inputs: Vec<NumberInput>,
    scale: Option<i64>,
}
struct MarkerMath {
    label: &'static str,
    calls: Mutex<Vec<Call>>,
}
impl MarkerMath {
    fn new(label: &'static str) -> Self {
        Self {
            label,
            calls: Mutex::new(vec![]),
        }
    }
    fn error<T>(
        &self,
        operation: &'static str,
        inputs: Vec<NumberInput>,
        scale: Option<i64>,
    ) -> Result<T, Error> {
        self.calls.lock().unwrap().push(Call {
            operation,
            inputs,
            scale,
        });
        Err(Error::runtime(format!("{}:{operation}", self.label)))
    }
}
macro_rules! binary {
    ($name:ident) => {
        fn $name(
            &self,
            first: NumberInput,
            second: NumberInput,
            scale: Option<i64>,
        ) -> Result<String, Error> {
            self.error(stringify!($name), vec![first, second], scale)
        }
    };
}
macro_rules! unary {
    ($name:ident) => {
        fn $name(&self, value: NumberInput) -> Result<String, Error> {
            self.error(stringify!($name), vec![value], None)
        }
    };
}
impl MathOperations for MarkerMath {
    binary!(add);
    binary!(sub);
    binary!(div);
    binary!(mul);
    binary!(pow);
    unary!(pow_ten);
    unary!(floor);
    unary!(ceil);
    unary!(abs);
    unary!(negative);
    fn round(&self, value: NumberInput, precision: i64) -> Result<String, Error> {
        self.error("round", vec![value], Some(precision))
    }
    fn compare(&self, first: NumberInput, second: NumberInput) -> Result<i64, Error> {
        self.error("compare", vec![first, second], None)
    }
}
struct MarkerFormatter {
    calls: Mutex<Vec<Call>>,
}
impl FormatterOperations for MarkerFormatter {
    fn int_value(&self, value: NumberInput, places: i64) -> Result<String, Error> {
        self.calls.lock().unwrap().push(Call {
            operation: "int_value",
            inputs: vec![value],
            scale: Some(places),
        });
        Err(Error::runtime("formatter-marker"))
    }
    fn float_value(&self, value: NumberInput, places: i64) -> Result<String, Error> {
        self.calls.lock().unwrap().push(Call {
            operation: "float_value",
            inputs: vec![value],
            scale: Some(places),
        });
        Err(Error::runtime("formatter-marker"))
    }
}
#[derive(Debug)]
struct MathRouteBlocked;
impl std::fmt::Display for MathRouteBlocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("math-interface-resolution-marker")
    }
}
impl std::error::Error for MathRouteBlocked {}
#[derive(Default)]
struct ResolutionCount(AtomicUsize);
fn blocked_math_app() -> laravel::Application {
    let count = Arc::new(ResolutionCount::default());
    let stored = count.clone();
    crate::support::app_builder().with_services(move |services| {
        let stored=stored.clone();services.singleton_as(move |_| {let stored=stored.clone();async move{Ok(stored)}});
        let count=count.clone();services.singleton_as(move |_| {count.0.fetch_add(1,Ordering::SeqCst);async move{Err::<Arc<dyn MathOperations>,laravel::Error>(MathRouteBlocked.into())}});
    }).create()
}
#[laravel::test(app=crate::support::create_app)]
async fn math_and_formatter_scopes_match_real_php_concrete_and_interface_identities(
    _app: laravel::Application,
) {
    let a: Arc<MathService> = laravel::resolve::<MathService>().await.unwrap().into();
    let b: Arc<MathService> = laravel::resolve::<MathService>().await.unwrap().into();
    assert!(!Arc::ptr_eq(&a, &b));
    let interface: Arc<dyn MathOperations> = laravel::resolve::<dyn MathOperations>()
        .await
        .unwrap()
        .into();
    let same: Arc<dyn MathOperations> = laravel::resolve::<dyn MathOperations>()
        .await
        .unwrap()
        .into();
    assert!(Arc::ptr_eq(&interface, &same));
    let a: Arc<dyn MathOperations> = a;
    assert!(!Arc::ptr_eq(&a, &interface));
    let a: Arc<FormatterService> = laravel::resolve::<FormatterService>().await.unwrap().into();
    let b: Arc<FormatterService> = laravel::resolve::<FormatterService>().await.unwrap().into();
    assert!(!Arc::ptr_eq(&a, &b));
    let interface: Arc<dyn FormatterOperations> = laravel::resolve::<dyn FormatterOperations>()
        .await
        .unwrap()
        .into();
    let same: Arc<dyn FormatterOperations> = laravel::resolve::<dyn FormatterOperations>()
        .await
        .unwrap()
        .into();
    assert!(Arc::ptr_eq(&interface, &same));
    let a: Arc<dyn FormatterOperations> = a;
    assert!(!Arc::ptr_eq(&a, &interface));
}
#[laravel::test(app=blocked_math_app)]
async fn cart_requests_math_interface_while_default_formatter_does_not(_app: laravel::Application) {
    let count = laravel::resolve::<ResolutionCount>().await.unwrap();
    laravel::resolve::<dyn FormatterOperations>().await.unwrap();
    assert_eq!(count.0.load(Ordering::SeqCst), 0);
    let error = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .err()
        .expect("actual blocked math interface dependency");
    assert!(error.downcast_ref::<MathRouteBlocked>().is_some());
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
}
#[test]
fn numeric_handles_capture_actual_services_and_preserve_original_input_tags() {
    let first = Arc::new(MarkerMath::new("first"));
    let second = Arc::new(MarkerMath::new("second"));
    let first_service: Arc<dyn MathOperations> = first.clone();
    let first_handle = Math::from(first_service);
    let second_handle = Math::from(second.clone() as Arc<dyn MathOperations>);
    assert_eq!(
        first_handle.add(1, "2", Some(9)).unwrap_err().message(),
        "first:add"
    );
    assert_eq!(
        second_handle.compare("1", 1).unwrap_err().message(),
        "second:compare"
    );
    let calls = first.calls.lock().unwrap();
    assert_eq!(calls[0].operation, "add");
    assert!(matches!(calls[0].inputs[0], NumberInput::Integer(1)));
    assert!(matches!(&calls[0].inputs[1],NumberInput::Text(value) if value=="2"));
    assert_eq!(calls[0].scale, Some(9));
    drop(calls);
    let formatter = Arc::new(MarkerFormatter {
        calls: Mutex::new(vec![]),
    });
    let handle = Formatter::from(formatter.clone() as Arc<dyn FormatterOperations>);
    assert_eq!(
        handle.int_value("0001.00", 2).unwrap_err().message(),
        "formatter-marker"
    );
    let calls = formatter.calls.lock().unwrap();
    assert!(matches!(&calls[0].inputs[0],NumberInput::Text(value) if value=="0001.00"));
    assert_eq!(calls[0].scale, Some(2));
}
#[test]
fn exchange_fixtures_use_injected_interface_and_cart_retains_its_actual_arc() {
    let math = Arc::new(MarkerMath::new("injected"));
    let ops: Arc<dyn MathOperations> = math.clone();
    let error = crate::support::exchange::MyExchange::new(ops.clone())
        .err()
        .expect("actual constructor division marker");
    assert_eq!(error.message(), "injected:div");
    let calls = math.calls.lock().unwrap();
    assert_eq!(calls[0].operation, "div");
    assert!(matches!(calls[0].inputs[0], NumberInput::Integer(1)));
    assert!(
        matches!(calls[0].inputs[1],NumberInput::LegacyFloat(value) if value.to_bits()==67.61_f64.to_bits())
    );
    assert_eq!(calls[0].scale, None);
    drop(calls);
    let cast: Arc<dyn jwallet::cast::WalletCast> = Arc::new(jwallet::cast::CastService);
    let before = Arc::strong_count(&math);
    let cart = jwallet::cart::Cart::new(cast, ops);
    assert_eq!(Arc::strong_count(&math), before);
    let cloned = cart.clone();
    assert_eq!(Arc::strong_count(&math), before + 1);
    drop(cloned);
    drop(cart);
    assert_eq!(Arc::strong_count(&math), before - 1);
}

// Actual Formatter operation-level Math-override independence regression.
// Actual architecture regression after reviewed Formatter implementation; no new wallet red.
#[laravel::test(app=blocked_math_app)]
async fn formatter_operations_do_not_resolve_math_interface(_app: laravel::Application) {
    let count = laravel::resolve::<ResolutionCount>().await.unwrap();
    let formatter = Formatter::from(laravel::resolve::<dyn FormatterOperations>().await.unwrap());
    assert_eq!(formatter.int_value("123.45", 2).unwrap(), "12345");
    assert_eq!(formatter.float_value("12345", 3).unwrap(), "12.345");
    assert_eq!(count.0.load(Ordering::SeqCst), 0);
    // Prove this run's trap is live using its actual typed factory error.
    let error = laravel::resolve::<dyn MathOperations>()
        .await
        .err()
        .expect("actual blocked Math interface factory");
    assert!(error.downcast_ref::<MathRouteBlocked>().is_some());
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
}
