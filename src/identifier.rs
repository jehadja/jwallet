//! Injectable UUID version 7 identifier generation.
use crate::Error;
use std::sync::{Arc, Mutex};
pub trait IdentifierFactoryService: Send + Sync {
    fn generate(&self) -> Result<String, Error>;
}
#[derive(Default)]
pub struct IdentifierSequence {
    state: Mutex<Option<(u64, u128)>>,
}

pub struct IdentifierFactory {
    clock: Arc<dyn crate::clock::ClockService>,
    sequence: Arc<IdentifierSequence>,
}
impl IdentifierFactory {
    pub fn new(
        clock: Arc<dyn crate::clock::ClockService>,
        sequence: Arc<IdentifierSequence>,
    ) -> Self {
        Self { clock, sequence }
    }
}
impl IdentifierFactoryService for IdentifierFactory {
    fn generate(&self) -> Result<String, Error> {
        let milliseconds = self.clock.uuid_timestamp()?.milliseconds()?;
        const MASK: u128 = (1_u128 << 74) - 1;
        const LOW: u128 = (1_u128 << 62) - 1;
        let mut state = self
            .sequence
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let counter = match *state {
            Some((previous, counter)) if previous == milliseconds => counter
                .checked_add(1)
                .filter(|counter| *counter <= MASK)
                .ok_or_else(|| Error::runtime("UUIDv7 sequence exhausted for this timestamp"))?,
            _ => {
                let random = laravel::str::uuid();
                let bytes = random.as_bytes();
                let high = u128::from(u16::from_be_bytes([bytes[6] & 0x0f, bytes[7]]));
                (high << 62) | (random.as_u128() & LOW)
            }
        };
        *state = Some((milliseconds, counter));
        let value = (u128::from(milliseconds) << 80)
            | (7_u128 << 76)
            | ((counter >> 62) << 64)
            | (2_u128 << 62)
            | (counter & LOW);
        Ok(laravel::str::Uuid::from_u128(value).to_string())
    }
}
