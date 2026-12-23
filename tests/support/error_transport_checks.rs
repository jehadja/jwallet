//! Native transport unwrap is typed and never searches arbitrary causal chains.
use jwallet::{Error, ErrorKind, ErrorOrigin};
use std::error::Error as _;

#[test]
fn actual_crate_error_survives_direct_and_native_context_transport() {
    for context in [false, true] {
        let input = Error::runtime("original package runtime message");
        let native = laravel::Error::from(input);
        let native = if context {
            native
                .context("native transport context")
                .context("outer context")
        } else {
            native
        };
        assert!(native.downcast_ref::<Error>().is_some());
        let result = Error::from_framework_transport(native);
        assert_eq!(result.kind(), ErrorKind::Runtime);
        assert_eq!(result.message(), "original package runtime message");
        assert_eq!(result.code(), "0");
    }
}

#[test]
fn first_logical_runtime_with_insufficient_previous_stays_runtime() {
    let previous = Error::from_parts(
        ErrorKind::InsufficientFunds,
        "actual insufficient cause",
        "16",
        ErrorOrigin::Package,
        None,
    );
    let outer = Error::runtime("outer runtime").with_previous(previous);
    let result =
        Error::from_framework_transport(laravel::Error::from(outer).context("native context"));
    assert_eq!(result.kind(), ErrorKind::Runtime);
    assert_eq!(result.message(), "outer runtime");
    assert_eq!(
        result.previous().unwrap().kind(),
        ErrorKind::InsufficientFunds
    );
    assert_eq!(result.previous().unwrap().code(), "16");
}

#[derive(Debug)]
struct ExternalWithCrateSource {
    source: Error,
}
impl std::fmt::Display for ExternalWithCrateSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("external outer error")
    }
}
impl std::error::Error for ExternalWithCrateSource {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
#[test]
fn external_std_error_with_crate_cause_remains_external() {
    let native = laravel::Error::from(ExternalWithCrateSource {
        source: Error::runtime("nested crate cause"),
    });
    assert!(native.downcast_ref::<Error>().is_none());
    let result = Error::from_framework_transport(native);
    assert_eq!(result.kind(), ErrorKind::External);
    assert_eq!(result.origin(), ErrorOrigin::External);
    assert!(result.message().contains("external outer error"));
    assert!(result.source().is_some());
}

#[laravel::test(app=crate::support::create_app)]
async fn actual_native_database_error_retains_external_envelope_and_source(
    _app: laravel::Application,
) {
    let native = laravel::db::query!("SELECT * FROM qa_missing_transport_table")
        .select()
        .await
        .unwrap_err();
    assert!(native.downcast_ref::<Error>().is_none());
    let result = Error::from_framework_transport(native);
    assert_eq!(result.kind(), ErrorKind::External);
    assert_eq!(result.origin(), ErrorOrigin::External);
    assert!(result.message().contains("qa_missing_transport_table"));
    assert!(result.source().is_some());
}
