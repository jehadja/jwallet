//! Replaceable clock with an explicit exact UUID timestamp boundary.
use crate::Error;

/// Exact Unix instant for UUID generation, independent of calendar carrier limits.
/// Seconds are floor-normalized; nanoseconds are in0..1_000_000_000.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UuidTimestamp {
    unix_seconds: i64,
    nanosecond: u32,
}
impl UuidTimestamp {
    pub fn new(unix_seconds: i64, nanosecond: u32) -> Result<Self, Error> {
        if nanosecond >= 1_000_000_000 {
            return Err(Error::runtime(
                "UUID timestamp nanoseconds must be below one second",
            ));
        }
        Ok(Self {
            unix_seconds,
            nanosecond,
        })
    }
    pub fn milliseconds(self) -> Result<u64, Error> {
        let seconds = u64::try_from(self.unix_seconds).map_err(|_| uuid_range_error())?;
        seconds
            .checked_mul(1000)
            .and_then(|value| value.checked_add(u64::from(self.nanosecond / 1_000_000)))
            .filter(|value| *value < (1_u64 << 48))
            .ok_or_else(uuid_range_error)
    }
    fn from_sdk(timestamp: laravel::time::Timestamp) -> Result<Self, Error> {
        let mut seconds = timestamp.as_second();
        let mut nanosecond = timestamp.subsec_nanosecond();
        // SDK components truncate toward zero. Normalize before the UUID range check.
        if nanosecond < 0 {
            seconds = seconds.checked_sub(1).ok_or_else(uuid_range_error)?;
            nanosecond += 1_000_000_000;
        }
        Self::new(
            seconds,
            u32::try_from(nanosecond).map_err(|_| uuid_range_error())?,
        )
    }
}
fn uuid_range_error() -> Error {
    Error::runtime("UUIDv7 timestamp is outside its 48-bit range")
}
pub trait ClockService: Send + Sync {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error>;
    /// Default samples now once; wider native clocks may supply their exact Unix instant.
    fn uuid_timestamp(&self) -> Result<UuidTimestamp, Error> {
        UuidTimestamp::from_sdk(self.now()?.timestamp())
    }
}
pub struct SystemClock;
impl ClockService for SystemClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        Ok(laravel::now())
    }
}
