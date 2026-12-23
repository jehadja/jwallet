// Proposed tests; compile only after operational new timestamp/default-method API exists.
use jwallet::{
    Error,
    clock::{ClockService, UuidTimestamp},
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct WideClock {
    now_calls: AtomicUsize,
    timestamp_calls: AtomicUsize,
}
impl ClockService for WideClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        self.now_calls.fetch_add(1, Ordering::SeqCst);
        Ok("1970-01-01T00:00:00+00:00[UTC]".parse().unwrap())
    }
    fn uuid_timestamp(&self) -> Result<UuidTimestamp, Error> {
        self.timestamp_calls.fetch_add(1, Ordering::SeqCst);
        UuidTimestamp::new(253_402_300_800, 0)
    }
}
#[test]
fn actual_year10000_source_timestamp_reaches_uuid_instead_of_sdk_now_fallback() {
    let clock = Arc::new(WideClock {
        now_calls: AtomicUsize::new(0),
        timestamp_calls: AtomicUsize::new(0),
    });
    // Operational readiness of the real selected value before exercising Identifier.
    assert_eq!(
        clock.uuid_timestamp().unwrap().milliseconds().unwrap(),
        253_402_300_800_000
    );
    clock.timestamp_calls.store(0, Ordering::SeqCst);
    let identifier = IdentifierFactory::new(clock.clone(), Arc::new(IdentifierSequence::default()));
    let actual = identifier.generate().unwrap();
    let uuid = laravel::str::Uuid::parse_str(&actual).unwrap();
    assert_eq!(
        u64::try_from(uuid.as_u128() >> 80).unwrap(),
        253_402_300_800_000
    );
    assert_eq!(uuid.get_version_num(), 7);
    assert_eq!(clock.timestamp_calls.load(Ordering::SeqCst), 1);
    assert_eq!(clock.now_calls.load(Ordering::SeqCst), 0);
}
#[test]
fn native_timestamp_checks_actual_48bit_edges_without_calendar_carrier() {
    assert_eq!(UuidTimestamp::new(0, 0).unwrap().milliseconds().unwrap(), 0);
    assert_eq!(
        UuidTimestamp::new(281_474_976_710, 655_999_000)
            .unwrap()
            .milliseconds()
            .unwrap(),
        281_474_976_710_655
    );
    assert!(
        UuidTimestamp::new(281_474_976_710, 656_000_000)
            .unwrap()
            .milliseconds()
            .is_err()
    );
    assert!(
        UuidTimestamp::new(i64::MAX, 0)
            .unwrap()
            .milliseconds()
            .is_err()
    );
    assert!(
        UuidTimestamp::new(-1, 999_999_000)
            .unwrap()
            .milliseconds()
            .is_err()
    );
    assert!(UuidTimestamp::new(0, 1_000_000_000).is_err());
}
struct OrdinaryClock(AtomicUsize);
impl ClockService for OrdinaryClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok("1970-01-01T00:00:01.234567+00:00[UTC]".parse().unwrap())
    }
}
#[test]
fn default_uuid_timestamp_uses_exactly_one_existing_clock_sample() {
    let clock = OrdinaryClock(AtomicUsize::new(0));
    assert_eq!(
        clock.uuid_timestamp().unwrap().milliseconds().unwrap(),
        1234
    );
    assert_eq!(clock.0.load(Ordering::SeqCst), 1);
}
struct NegativeClock;
impl ClockService for NegativeClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        Ok("1969-12-31T23:59:59.999999+00:00[UTC]".parse().unwrap())
    }
}
#[test]
fn negative_fraction_is_rejected_before_millisecond_truncation_to_epoch() {
    assert!(
        NegativeClock
            .uuid_timestamp()
            .unwrap()
            .milliseconds()
            .is_err()
    );
    let identifier = IdentifierFactory::new(
        Arc::new(NegativeClock),
        Arc::new(IdentifierSequence::default()),
    );
    identifier
        .generate()
        .expect_err("an actual negative instant must not become UUID epoch0");
}
struct FailingClock(Error);
impl ClockService for FailingClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        Err(self.0.clone())
    }
}
#[test]
fn default_timestamp_and_identifier_preserve_actual_clock_error_identity() {
    let expected = Error::runtime("actual selected clock failure");
    let clock = Arc::new(FailingClock(expected.clone()));
    let error = clock.uuid_timestamp().unwrap_err();
    assert!(error.same_instance(&expected));
    let identifier = IdentifierFactory::new(clock, Arc::new(IdentifierSequence::default()));
    assert!(identifier.generate().unwrap_err().same_instance(&expected));
}
