//! Real numeric forwarding/chronological observation, never arithmetic implementation.
use jwallet::{
    Error, ErrorKind, NumberInput, formatter::FormatterOperations, math::MathOperations,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub struct Recorder {
    case: Value,
    state: Mutex<State>,
}
#[derive(Default)]
struct State {
    events: Vec<Value>,
    violations: Vec<String>,
    operation: u64,
    last_error: Option<Error>,
    raw_errors: Vec<Value>,
    math_configured_scale: Option<i64>,
}
impl Recorder {
    pub fn new(case_id: &str) -> Arc<Self> {
        let plan: Value = serde_json::from_str(include_str!(
            "../../../tests/parity/discovery/numeric-observation-plan.json"
        ))
        .unwrap();
        let case = plan["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["case_id"] == case_id)
            .expect("explicit reviewed numeric case")
            .clone();
        Arc::new(Self {
            case,
            state: Mutex::new(State::default()),
        })
    }
    fn append(&self, label: String, kind: &str, actual: Value) {
        let mut state = self.state.lock().unwrap();
        let expected = &self.case["stages"][state.events.len()];
        if expected["label"] != label || expected["kind"] != kind {
            state
                .violations
                .push(format!("unexpected stage {label} ({kind})"));
        }
        if kind == "interaction"
            && (expected["service"] != actual["value"]["service"]["value"]
                || expected["rust_method"] != actual["value"]["method"]["value"])
        {
            state
                .violations
                .push("numeric method/service order mismatch".into());
        }
        state
            .events
            .push(json!({"label":label,"kind":kind,"actual":actual}));
    }
    fn call<T: ActualValue>(
        &self,
        service: &str,
        method: &str,
        arguments: Vec<Value>,
        invoke: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let prefix = {
            let mut state = self.state.lock().unwrap();
            state.operation += 1;
            format!(
                "{}::operation:{}",
                self.case["case_id"].as_str().unwrap(),
                state.operation
            )
        };
        self.append(prefix.clone()+":input","interaction",json!({"type":"object","value":{"service":{"type":"string","value":service},"method":{"type":"string","value":method},"arguments":{"type":"array","value":arguments}}}));
        let result = invoke();
        match &result {
            Ok(actual) => self.append(prefix + ":outcome", "return", actual.observed(self)),
            Err(error) => {
                let observed = observed_error(error);
                {
                    let mut state = self.state.lock().unwrap();
                    state.last_error = Some(error.clone());
                    state.raw_errors.push(json!({"kind":format!("{:?}",error.kind()),"origin":format!("{:?}",error.origin()),"debug":format!("{error:?}")}));
                }
                self.append(prefix + ":outcome", "exception", observed);
            }
        }
        result
    }
    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        json!({"case_id":self.case["case_id"],"events":state.events,"violations":state.violations,"raw_errors":state.raw_errors,"runtime":{"math_configured_scale":state.math_configured_scale},"integrity_passed":state.violations.is_empty()&&state.events.len()==self.case["stages"].as_array().unwrap().len()})
    }
}
fn number(value: &NumberInput) -> Value {
    match value {
        NumberInput::Integer(value) => json!({"type":"int","value":value.to_string()}),
        NumberInput::Text(value) => json!({"type":"string","value":value}),
        NumberInput::LegacyFloat(value) => {
            json!({"type":"float64_bits","value":format!("{:016x}",value.to_bits())})
        }
    }
}
fn scale(value: Option<i64>) -> Value {
    match value {
        None => json!({"type":"null"}),
        Some(value) => json!({"type":"int","value":value.to_string()}),
    }
}
fn observed_error(error: &Error) -> Value {
    let class = match error.kind() {
        ErrorKind::NumberFormat if error.origin() == jwallet::ErrorOrigin::External => {
            "Brick\\Math\\Exception\\NumberFormatException".into()
        }
        ErrorKind::RoundingNecessary if error.origin() == jwallet::ErrorOrigin::External => {
            r"Brick\Math\Exception\RoundingNecessaryException".into()
        }
        ErrorKind::IntegerOverflow if error.origin() == jwallet::ErrorOrigin::External => {
            r"Brick\Math\Exception\IntegerOverflowException".into()
        }
        ErrorKind::DivisionByZero if error.origin() == jwallet::ErrorOrigin::External => {
            r"Brick\Math\Exception\DivisionByZeroException".into()
        }
        ErrorKind::Type if error.origin() == jwallet::ErrorOrigin::External => "TypeError".into(),
        ErrorKind::NumericInvalidArgument if error.origin() == jwallet::ErrorOrigin::External => {
            r"Brick\Math\Exception\InvalidArgumentException".into()
        }
        other => format!("jwallet::{other:?}/{:?}", error.origin()),
    };
    json!({"type":"error","value":{"class":class,"code":error.code(),"message":error.message(),"previous":error.previous().map(observed_error)}})
}
pub struct ObservedMath {
    pub inner: Arc<dyn MathOperations>,
    pub recorder: Arc<Recorder>,
}
pub struct ObservedFormatter {
    pub inner: Arc<dyn FormatterOperations>,
    pub recorder: Arc<Recorder>,
}
macro_rules! binary {
    ($name:ident) => {
        fn $name(
            &self,
            a: NumberInput,
            b: NumberInput,
            precision: Option<i64>,
        ) -> Result<String, Error> {
            self.recorder.call(
                "math",
                stringify!($name),
                vec![number(&a), number(&b), scale(precision)],
                || self.inner.$name(a, b, precision),
            )
        }
    };
}
macro_rules! unary {
    ($name:ident) => {
        fn $name(&self, a: NumberInput) -> Result<String, Error> {
            self.recorder
                .call("math", stringify!($name), vec![number(&a)], || {
                    self.inner.$name(a)
                })
        }
    };
}
impl MathOperations for ObservedMath {
    binary!(add);
    binary!(sub);
    binary!(div);
    binary!(mul);
    binary!(pow);
    unary!(abs);
    unary!(negative);
    unary!(pow_ten);
    unary!(ceil);
    unary!(floor);
    fn compare(&self, a: NumberInput, b: NumberInput) -> Result<i64, Error> {
        self.recorder
            .call("math", "compare", vec![number(&a), number(&b)], || {
                self.inner.compare(a, b)
            })
    }
    fn round(&self, a: NumberInput, precision: i64) -> Result<String, Error> {
        self.recorder.call(
            "math",
            "round",
            vec![number(&a), scale(Some(precision))],
            || self.inner.round(a, precision),
        )
    }
}
impl FormatterOperations for ObservedFormatter {
    fn int_value(&self, a: NumberInput, places: i64) -> Result<String, Error> {
        self.recorder.call(
            "formatter",
            "int_value",
            vec![number(&a), scale(Some(places))],
            || self.inner.int_value(a, places),
        )
    }
    fn float_value(&self, a: NumberInput, places: i64) -> Result<String, Error> {
        self.recorder.call(
            "formatter",
            "float_value",
            vec![number(&a), scale(Some(places))],
            || self.inner.float_value(a, places),
        )
    }
}
pub trait ActualValue {
    fn observed(&self, recorder: &Recorder) -> Value;
}
impl ActualValue for i64 {
    fn observed(&self, _: &Recorder) -> Value {
        json!({"type":"int","value":self.to_string()})
    }
}
impl ActualValue for f64 {
    fn observed(&self, _: &Recorder) -> Value {
        json!({"type":"float64_bits","value":format!("{:016x}",self.to_bits())})
    }
}
impl ActualValue for String {
    fn observed(&self, _: &Recorder) -> Value {
        json!({"type":"string","value":self})
    }
}
impl ActualValue for ErrorKind {
    fn observed(&self, recorder: &Recorder) -> Value {
        let state = recorder.state.lock().unwrap();
        match &state.last_error {
            Some(error) => observed_error(error),
            None => json!({"type":"string","value":format!("unobserved {self:?}")}),
        }
    }
}
pub fn assertion<T: ActualValue>(recorder: &Recorder, label: &str, actual: &T) {
    let value = actual.observed(recorder);
    let kind = if value["type"] == "error" {
        "exception"
    } else {
        "assertion"
    };
    recorder.append(label.into(), kind, value);
}
macro_rules! observed_assert_eq {
    ($recorder:expr,$label:expr,$actual:expr,$expected:expr $(,)?) => {{
        match (&$actual, &$expected) {
            (actual, expected) => {
                crate::observer::assertion($recorder, $label, actual);
                assert_eq!(actual, expected);
            }
        }
    }};
}
pub(crate) use observed_assert_eq;

pub fn create_app(case_id: &'static str) -> laravel::Application {
    instrument_builder(crate::support::app_builder(), case_id)
}
fn instrument_builder(
    builder: laravel::foundation::ApplicationBuilder,
    case_id: &'static str,
) -> laravel::Application {
    let recorder = Recorder::new(case_id);
    builder
        .with_services(move |services| {
            let recorder = recorder.clone();
            services.singleton_as(move |_| {
                let recorder = recorder.clone();
                async move { Ok(recorder) }
            });
        })
        .create()
}
fn write_trace(path: &std::path::Path, value: &Value) -> std::io::Result<()> {
    std::fs::write(path, serde_json::to_vec(value)?)
}
pub fn observe_math(
    inner: laravel::container::Inject<dyn MathOperations>,
    recorder: Arc<Recorder>,
) -> Arc<dyn MathOperations> {
    Arc::new(ObservedMath {
        inner: inner.into(),
        recorder,
    })
}
pub fn observe_formatter(
    inner: laravel::container::Inject<dyn FormatterOperations>,
    recorder: Arc<Recorder>,
) -> Arc<dyn FormatterOperations> {
    Arc::new(ObservedFormatter {
        inner: inner.into(),
        recorder,
    })
}
pub struct CaseGuard {
    recorder: Arc<Recorder>,
}
impl CaseGuard {
    pub async fn enter() -> Self {
        {
            let recorder: Arc<Recorder> = laravel::resolve::<Recorder>()
                .await
                .expect("actual numeric recorder binding")
                .into();
            let config = laravel::resolve::<jwallet::config::WalletMathConfig>()
                .await
                .expect("actual math config");
            recorder.state.lock().unwrap().math_configured_scale = Some(config.scale);
            Self { recorder }
        }
    }
    pub fn recorder(&self) -> Arc<Recorder> {
        self.recorder.clone()
    }
}
impl Drop for CaseGuard {
    fn drop(&mut self) {
        let Ok(path) = std::env::var("JWALLET_NUMERIC_TRACE_PATH") else {
            return;
        };
        let already_panicking = std::thread::panicking();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            write_trace(std::path::Path::new(&path), &self.recorder.snapshot())
        }));
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(_) => "numeric trace snapshot/serialization panicked".into(),
        };
        if already_panicking {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr().lock(),
                format!("numeric observation output integrity failure: {error}\n").as_bytes(),
            );
        } else {
            panic!("numeric observation output integrity failure: {error}");
        }
    }
}

#[cfg(test)]
mod controls {
    use super::*;
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<String>>,
        error: bool,
    }
    macro_rules! probe_binary {
        ($name:ident) => {
            fn $name(
                &self,
                _a: NumberInput,
                _b: NumberInput,
                _s: Option<i64>,
            ) -> Result<String, Error> {
                self.calls.lock().unwrap().push(stringify!($name).into());
                Ok("inner-marker".into())
            }
        };
    }
    macro_rules! probe_unary {
        ($name:ident) => {
            fn $name(&self, _a: NumberInput) -> Result<String, Error> {
                self.calls.lock().unwrap().push(stringify!($name).into());
                if self.error {
                    Err(Error::runtime("actual-inner")
                        .with_previous(Error::exception("actual-cause")))
                } else {
                    Ok("inner-marker".into())
                }
            }
        };
    }
    impl MathOperations for Probe {
        probe_binary!(add);
        probe_binary!(sub);
        probe_binary!(div);
        probe_binary!(mul);
        probe_binary!(pow);
        probe_unary!(abs);
        probe_unary!(negative);
        probe_unary!(pow_ten);
        probe_unary!(ceil);
        probe_unary!(floor);
        fn compare(&self, _a: NumberInput, _b: NumberInput) -> Result<i64, Error> {
            self.calls.lock().unwrap().push("compare".into());
            Ok(0)
        }
        fn round(&self, _a: NumberInput, _p: i64) -> Result<String, Error> {
            Ok("actual-round".into())
        }
    }
    impl FormatterOperations for Probe {
        fn int_value(&self, _a: NumberInput, _p: i64) -> Result<String, Error> {
            self.calls.lock().unwrap().push("int_value".into());
            Ok("actual-int-value".into())
        }
        fn float_value(&self, _a: NumberInput, _p: i64) -> Result<String, Error> {
            self.calls.lock().unwrap().push("float_value".into());
            Ok("actual-float-value".into())
        }
    }
    fn recorder(method: &str) -> Arc<Recorder> {
        Recorder::new(&format!(
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::{method}"
        ))
    }
    #[test]
    fn real_math_forwarding_records_tagged_input_and_actual_return_once() {
        let inner = Arc::new(Probe::default());
        let recorder = recorder("test_abs");
        let proxy = ObservedMath {
            inner: inner.clone(),
            recorder: recorder.clone(),
        };
        assert_eq!(
            proxy.abs(NumberInput::Text("001.00".into())).unwrap(),
            "inner-marker"
        );
        assert_eq!(inner.calls.lock().unwrap().len(), 1);
        let trace = recorder.snapshot();
        assert_eq!(
            trace["events"][0]["actual"]["value"]["arguments"]["value"][0],
            json!({"type":"string","value":"001.00"})
        );
        assert_eq!(
            trace["events"][1]["actual"],
            json!({"type":"string","value":"inner-marker"})
        );
    }
    #[test]
    fn actual_error_chain_is_returned_and_observed_without_reclassification() {
        let recorder = recorder("test_abs");
        let proxy = ObservedMath {
            inner: Arc::new(Probe {
                error: true,
                ..Probe::default()
            }),
            recorder: recorder.clone(),
        };
        let error = proxy.abs(NumberInput::Integer(123)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Runtime);
        assert_eq!(error.previous().unwrap().message(), "actual-cause");
        let trace = recorder.snapshot();
        assert_eq!(
            trace["events"][1]["actual"]["value"]["message"],
            "actual-inner"
        );
        assert_eq!(
            trace["events"][1]["actual"]["value"]["previous"]["value"]["message"],
            "actual-cause"
        );
        assert_eq!(trace["integrity_passed"], false);
    }
    #[test]
    fn inner_outer_assertion_timeline_preserves_real_execution_order() {
        let recorder = recorder("test_add");
        let proxy = ObservedMath {
            inner: Arc::new(Probe::default()),
            recorder: recorder.clone(),
        };
        let inner = proxy
            .add(NumberInput::Integer(1), NumberInput::Integer(5), None)
            .unwrap();
        let actual = proxy
            .compare(NumberInput::Text(inner), NumberInput::Integer(6))
            .unwrap();
        observed_assert_eq!(
            &*recorder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_add::checkpoint:1",
            actual,
            0
        );
        let trace = recorder.snapshot();
        let kinds: Vec<_> = trace["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            [
                "interaction",
                "return",
                "interaction",
                "return",
                "assertion"
            ]
        );
        assert_eq!(
            trace["events"][2]["actual"]["value"]["arguments"]["value"][0],
            json!({"type":"string","value":"inner-marker"})
        );
    }
    #[test]
    fn formatter_forwards_once_and_failed_real_assertion_records_actual() {
        let recorder = Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p3",
        );
        let inner = Arc::new(Probe::default());
        let proxy = ObservedFormatter {
            inner: inner.clone(),
            recorder: recorder.clone(),
        };
        let value = proxy
            .int_value(NumberInput::Text("12.345".into()), 3)
            .unwrap();
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            observed_assert_eq!(
                &*recorder,
                "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p3::checkpoint:1",
                value,
                "12345"
            )
        }));
        assert!(panic.is_err());
        assert_eq!(inner.calls.lock().unwrap().len(), 1);
        assert_eq!(
            recorder.snapshot()["events"][2]["actual"],
            json!({"type":"string","value":"actual-int-value"})
        );
    }
    #[test]
    fn number_format_from_package_origin_cannot_be_relabelled_external_brick_error() {
        let error = Error::from_parts(
            ErrorKind::NumberFormat,
            "same words",
            "0",
            jwallet::ErrorOrigin::Package,
            None,
        );
        assert_ne!(
            observed_error(&error)["value"]["class"],
            "Brick\\Math\\Exception\\NumberFormatException"
        );
    }

    fn numeric_error_projection_input(
        kind: ErrorKind,
        origin: jwallet::ErrorOrigin,
        previous_kind: ErrorKind,
    ) -> Error {
        let leaf = Error::from_parts(
            ErrorKind::NumberFormat,
            "raw leaf",
            "-9",
            jwallet::ErrorOrigin::External,
            None,
        );
        let previous = Error::from_parts(
            previous_kind,
            "raw previous π\n",
            "13",
            jwallet::ErrorOrigin::External,
            Some(leaf),
        );
        Error::from_parts(kind, "raw top \0\n", "2718", origin, Some(previous))
    }
    fn expected_numeric_error_projection(class: &str, previous_class: &str) -> Value {
        json!({"type":"error","value":{
            "class":class,"code":"2718","message":"raw top \0\n",
            "previous":{"type":"error","value":{
                "class":previous_class,"code":"13","message":"raw previous π\n",
                "previous":{"type":"error","value":{
                    "class":r"Brick\Math\Exception\NumberFormatException",
                    "code":"-9","message":"raw leaf","previous":null
                }}
            }}
        }})
    }
    fn assert_external_numeric_error_projection(kind: ErrorKind, canonical: &str) {
        let error = numeric_error_projection_input(kind, jwallet::ErrorOrigin::External, kind);
        let previous = error.previous().unwrap().clone();
        let actual = observed_error(&error);
        assert_eq!(
            actual,
            expected_numeric_error_projection(canonical, canonical)
        );
        assert!(error.previous().unwrap().same_instance(&previous));
    }
    #[test]
    fn numeric_error_projection_external_rounding_necessary() {
        assert_external_numeric_error_projection(
            ErrorKind::RoundingNecessary,
            r"Brick\Math\Exception\RoundingNecessaryException",
        );
    }
    #[test]
    fn numeric_error_projection_external_integer_overflow() {
        assert_external_numeric_error_projection(
            ErrorKind::IntegerOverflow,
            r"Brick\Math\Exception\IntegerOverflowException",
        );
    }
    #[test]
    fn numeric_error_projection_external_division_by_zero() {
        assert_external_numeric_error_projection(
            ErrorKind::DivisionByZero,
            r"Brick\Math\Exception\DivisionByZeroException",
        );
    }
    #[test]
    fn numeric_error_projection_external_type_error() {
        assert_external_numeric_error_projection(ErrorKind::Type, "TypeError");
    }
    #[test]
    fn numeric_error_projection_external_numeric_invalid_argument() {
        assert_external_numeric_error_projection(
            ErrorKind::NumericInvalidArgument,
            r"Brick\Math\Exception\InvalidArgumentException",
        );
    }
    #[test]
    fn numeric_error_projection_wrong_origins_preserve_tags_and_actual_chain() {
        let cases = [
            (ErrorKind::NumberFormat, "NumberFormat"),
            (ErrorKind::RoundingNecessary, "RoundingNecessary"),
            (ErrorKind::IntegerOverflow, "IntegerOverflow"),
            (ErrorKind::DivisionByZero, "DivisionByZero"),
            (ErrorKind::Type, "Type"),
            (ErrorKind::NumericInvalidArgument, "NumericInvalidArgument"),
        ];
        for (kind, declared_kind) in cases {
            for (origin, declared_origin) in [
                (jwallet::ErrorOrigin::Package, "Package"),
                (jwallet::ErrorOrigin::Infrastructure, "Infrastructure"),
            ] {
                let error = numeric_error_projection_input(kind, origin, ErrorKind::NumberFormat);
                let class = format!("jwallet::{declared_kind}/{declared_origin}");
                let actual = observed_error(&error);
                assert_eq!(
                    actual,
                    expected_numeric_error_projection(
                        &class,
                        r"Brick\Math\Exception\NumberFormatException"
                    ),
                    "declared {declared_kind}/{declared_origin}"
                );
            }
        }
    }

    #[test]
    fn trace_write_failure_is_explicit_not_success() {
        let directory =
            std::env::temp_dir().join(format!("jwallet-numeric-write-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let result = write_trace(&directory, &json!({"actual":"payload"}));
        std::fs::remove_dir(&directory).unwrap();
        assert!(result.is_err());
    }
    fn marker_interface_app() -> laravel::Application {
        let builder = crate::support::app_builder().with_services(|services| {
            services.singleton_as(async |_| Ok(Arc::new(Probe::default())));
            services.singleton_as(async |container| {
                Ok(container.resolve::<Probe>().await? as Arc<dyn MathOperations>)
            });
            services.singleton_as(async |container| {
                Ok(container.resolve::<Probe>().await? as Arc<dyn FormatterOperations>)
            });
        });
        instrument_builder(
            builder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs",
        )
    }
    #[derive(Debug)]
    struct InterfaceFactoryMarkerFailure;
    impl std::fmt::Display for InterfaceFactoryMarkerFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("actual-interface-factory-error")
        }
    }
    impl std::error::Error for InterfaceFactoryMarkerFailure {}
    fn failed_interface_app() -> laravel::Application {
        let builder = crate::support::app_builder().with_services(|services| {
            services.singleton_as(async |_| {
                Err::<Arc<dyn MathOperations>, laravel::Error>(InterfaceFactoryMarkerFailure.into())
            });
        });
        instrument_builder(
            builder,
            "Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs",
        )
    }
    #[laravel::test(app=marker_interface_app)]
    async fn actual_interface_marker_factory_is_wrapped_not_concrete(_app: laravel::Application) {
        let source = laravel::resolve::<dyn MathOperations>().await.unwrap();
        let same = laravel::resolve::<dyn MathOperations>().await.unwrap();
        assert!(std::ptr::eq(&*source, &*same));
        let recorder = laravel::resolve::<Recorder>().await.unwrap();
        let math = jwallet::math::Math::from(observe_math(source, recorder.into()));
        assert_eq!(math.abs(123).unwrap(), "inner-marker");
        let source = laravel::resolve::<dyn FormatterOperations>().await.unwrap();
        let formatter = jwallet::formatter::Formatter::from(observe_formatter(
            source,
            Recorder::new(
                "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_int_value_d_p3",
            ),
        ));
        assert_eq!(
            formatter.int_value("12.345", 3).unwrap(),
            "actual-int-value"
        );
        let probe = laravel::resolve::<Probe>().await.unwrap();
        assert_eq!(*probe.calls.lock().unwrap(), ["abs", "int_value"]);
    }
    #[laravel::test(app=failed_interface_app)]
    async fn actual_interface_factory_failure_is_not_bypassed(_app: laravel::Application) {
        let error = laravel::resolve::<dyn MathOperations>()
            .await
            .err()
            .expect("source interface factory actually failed");
        assert!(
            error
                .downcast_ref::<InterfaceFactoryMarkerFailure>()
                .is_some()
        );
    }
    // Activated comparison-infrastructure controls; no original-case or wallet credit.
    // Execute the two parent tests first against the OLD helper if SA authorizes.
    // Child-isolated process environments avoid unsafe/shared set_var in parallel tests.
    #[test]
    fn numeric_guard_child() {
        let Ok(mode) = std::env::var("JWALLET_QA_GUARD_CHILD_MODE") else {
            return;
        };
        let recorder = Recorder::new("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs");
        if mode.contains("poison") {
            let poison = recorder.clone();
            let joined = std::thread::spawn(move || {
                let _held = poison.state.lock().unwrap();
                panic!("deliberately poison actual numeric recorder");
            })
            .join();
            assert!(joined.is_err());
        }
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = CaseGuard { recorder };
            if mode.starts_with("existing-panic") {
                panic!("original numeric panic sentinel");
            }
        }));
        match mode.as_str() {
            "existing-panic-poison" | "existing-panic-write" => {
                let payload = failure.expect_err("actual original panic retained");
                assert_eq!(
                    payload.downcast_ref::<&str>(),
                    Some(&"original numeric panic sentinel")
                );
            }
            "normal-write" | "normal-poison" => assert!(failure.is_err()),
            "missing-path" => assert!(failure.is_ok()),
            other => panic!("undeclared child control mode {other}"),
        }
    }
    fn run_numeric_guard_child(mode: &str, explicit_output: bool) {
        let directory = std::env::temp_dir().join(format!(
            "jwallet-numeric-guard-{}-{}-{}",
            std::process::id(),
            mode,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        // A real existing directory cannot serve as a JSON output file.
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "observer::controls::numeric_guard_child",
                "--exact",
                "--nocapture",
            ])
            .env("JWALLET_QA_GUARD_CHILD_MODE", mode)
            .env_remove("JWALLET_NUMERIC_TRACE_PATH");
        if explicit_output {
            command.env("JWALLET_NUMERIC_TRACE_PATH", &directory);
        }
        let output = command.output().unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        let remains_directory = directory.is_dir();
        std::fs::remove_dir(&directory).unwrap();
        assert!(remains_directory, "failed output never replaced by a trace");
        assert!(
            output.status.success(),
            "actual child failed/aborted: {stdout}\n{stderr}"
        );
        assert!(stdout.contains("1 passed; 0 failed; 0 ignored;"));
    }
    #[test]
    fn numeric_guard_existing_panic_survives_snapshot_poison_without_abort() {
        // OLD Drop reaches actual snapshot unwrap during an existing panic -> child abort.
        // This is a meaningful infrastructure failure, never wallet behavior red.
        run_numeric_guard_child("existing-panic-poison", true);
    }
    #[test]
    fn numeric_guard_preserves_known_failure_and_missing_path_contracts() {
        for mode in ["normal-write", "normal-poison", "existing-panic-write"] {
            run_numeric_guard_child(mode, true);
        }
        run_numeric_guard_child("missing-path", false);
    }
    fn failed_formatter_interface_app() -> laravel::Application {
        let builder = crate::support::app_builder().with_services(|services| {
            services.singleton_as(async |_| {
                Err::<Arc<dyn FormatterOperations>, laravel::Error>(
                    InterfaceFactoryMarkerFailure.into(),
                )
            });
        });
        instrument_builder(
            builder,
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p3",
        )
    }
    #[laravel::test(app=failed_formatter_interface_app)]
    async fn actual_formatter_interface_failure_is_not_bypassed(_app: laravel::Application) {
        let error = laravel::resolve::<dyn FormatterOperations>()
            .await
            .err()
            .expect("actual source Formatter interface factory failed");
        assert!(
            error
                .downcast_ref::<InterfaceFactoryMarkerFailure>()
                .is_some()
        );
        // No wrapper/outcome is manufactured when the original resolution failed.
        let recorder = laravel::resolve::<Recorder>().await.unwrap();
        assert!(recorder.snapshot()["events"].as_array().unwrap().is_empty());
    }
    #[laravel::test(app=marker_interface_app)]
    async fn actual_float_formatter_marker_is_forwarded_once(_app: laravel::Application) {
        let recorder = Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Service\\FormatterTest::test_float_value_d_p3",
        );
        let original = laravel::resolve::<dyn FormatterOperations>().await.unwrap();
        let formatter =
            jwallet::formatter::Formatter::from(observe_formatter(original, recorder.clone()));
        let actual = formatter.float_value("12345", 3).unwrap();
        // Existing real Probe returns its own marker; no expected answer is supplied to it.
        assert_eq!(actual, "actual-float-value");
        let probe = laravel::resolve::<Probe>().await.unwrap();
        assert_eq!(*probe.calls.lock().unwrap(), ["float_value"]);
        assert_eq!(
            recorder.snapshot()["events"][1]["actual"],
            json!({"type":"string","value":"actual-float-value"})
        );
    }
}
