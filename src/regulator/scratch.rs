//! Independently configurable, exact pending adjustments, isolated from the balance cache.
use super::{RegulatorService, Scope};
use crate::{Error, NumberInput};

/// Storage operations receive captured ownership; callbacks never guess the current task.
#[derive(Clone)]
pub struct ScratchContext {
    regulator: RegulatorService,
    scope: Scope,
    uuid: String,
}
impl ScratchContext {
    pub(super) fn new(regulator: RegulatorService, scope: Scope, uuid: String) -> Self {
        Self {
            regulator,
            scope,
            uuid,
        }
    }
    pub fn uuid(&self) -> &str {
        &self.uuid
    }
    pub fn default_get(&self) -> Result<String, Error> {
        let pending = self.regulator.pending.lock().expect("pending balance lock");
        let value = pending
            .get(&(self.scope, self.uuid.clone()))
            .filter(|entry| entry.stored)
            .ok_or_else(|| Error::missing_records(vec![self.uuid.clone()]))?;
        self.regulator.math.round(value.total.clone().into(), 0)
    }
    pub fn default_sync(&self, value: NumberInput) -> Result<bool, Error> {
        let rounded = self.regulator.math.round(value, 0)?;
        let mut pending = self.regulator.pending.lock().expect("pending balance lock");
        let entry = pending.entry((self.scope, self.uuid.clone())).or_default();
        entry.total = rounded;
        entry.stored = true;
        Ok(true)
    }
    pub fn default_increase(&self, value: NumberInput) -> Result<String, Error> {
        let mut pending = self.regulator.pending.lock().expect("pending balance lock");
        let entry = pending
            .get_mut(&(self.scope, self.uuid.clone()))
            .filter(|entry| entry.stored)
            .ok_or_else(|| Error::missing_records(vec![self.uuid.clone()]))?;
        let current = self.regulator.math.round(entry.total.clone().into(), 0)?;
        let added = self.regulator.math.add(current.into(), value, None)?;
        let rounded = self.regulator.math.round(added.into(), 0)?;
        // Storage's sync boundary also rounds, independently of the arithmetic step.
        let stored = self.regulator.math.round(rounded.clone().into(), 0)?;
        entry.total = stored;
        Ok(rounded)
    }
    pub fn default_forget(&self) -> Result<bool, Error> {
        let mut pending = self.regulator.pending.lock().expect("pending balance lock");
        let Some(entry) = pending.get_mut(&(self.scope, self.uuid.clone())) else {
            return Ok(false);
        };
        let existed = entry.stored;
        entry.total = "0".into();
        entry.stored = false;
        Ok(existed)
    }
}

/// Synchronous pending storage is separate from asynchronous persisted/cache balances.
/// Defaults can be called explicitly without recursively selecting an override.
pub trait RegulatorScratch: Send + Sync {
    fn get(&self, context: &ScratchContext) -> Result<String, Error> {
        context.default_get()
    }
    fn sync(&self, context: &ScratchContext, value: NumberInput) -> Result<bool, Error> {
        context.default_sync(value)
    }
    fn increase(&self, context: &ScratchContext, value: NumberInput) -> Result<String, Error> {
        context.default_increase(value)
    }
    fn forget(&self, context: &ScratchContext) -> Result<bool, Error> {
        context.default_forget()
    }
}
#[derive(Default)]
pub struct DefaultRegulatorScratch;
impl RegulatorScratch for DefaultRegulatorScratch {}
