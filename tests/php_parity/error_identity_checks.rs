//! Source exception instance mapping; original wallet cases remain separately accounted.
use jwallet::Error;

#[test]
fn identity_readiness_distinguishes_same_reference_and_equal_fields() {
    let first = Error::runtime("same fields");
    let second = Error::runtime("same fields");
    assert!(first.same_instance(&first));
    assert!(!first.same_instance(&second));
}

#[test]
fn cloned_error_carrier_keeps_the_same_source_exception_identity() {
    let original = Error::runtime("actual source exception");
    let retained_handle = original.clone();
    assert!(original.same_instance(&retained_handle));
}

#[test]
fn real_framework_transport_keeps_logical_error_identity() {
    let original = Error::runtime("actual source exception");
    let retained_handle = original.clone();
    let transported = Error::from_framework_transport(laravel::Error::from(original));
    assert!(retained_handle.same_instance(&transported));
}

#[test]
fn new_wrapper_has_its_own_identity_and_retains_actual_previous() {
    let original = Error::runtime("actual source exception");
    let retained_handle = original.clone();
    let wrapper = Error::exception("wrapper").with_previous(original);
    assert!(!wrapper.same_instance(&retained_handle));
    assert!(wrapper.previous().unwrap().same_instance(&retained_handle));
}

#[test]
fn adding_previous_constructs_new_identity_without_diverging_existing_handles() {
    let base = Error::runtime("same outer category");
    let unchanged_handle = base.clone();
    let previous = Error::exception("actual previous");
    let retained_previous = previous.clone();
    let built = base.with_previous(previous);
    assert!(!built.same_instance(&unchanged_handle));
    assert_eq!(built.kind(), unchanged_handle.kind());
    assert_eq!(built.message(), unchanged_handle.message());
    assert!(unchanged_handle.previous().is_none());
    assert!(built.previous().unwrap().same_instance(&retained_previous));
}
