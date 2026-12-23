//! Configurable event construction with the native payload type retained.
use super::{BalanceUpdatedEvent, TransactionCreatedEvent, WalletCreatedEvent};
use crate::{
    Error, NumberInput,
    clock::ClockService,
    models::{Transaction, Wallet},
};
use std::{
    any::{Any, TypeId},
    future::Future,
    pin::Pin,
    sync::Arc,
};
type ErasedPayload = Box<dyn Any + Send + Sync>;
type DispatchFuture = Pin<Box<dyn Future<Output = Result<(), Error>> + Send>>;

/// A concrete native event prepared by a configurable wallet assembler.
pub struct AssembledEvent {
    pub(super) id: TypeId,
    payload: ErasedPayload,
    dispatch: fn(ErasedPayload) -> DispatchFuture,
}
impl AssembledEvent {
    pub fn new<T: Send + Sync + 'static>(event: T) -> Self {
        fn dispatch<T: Send + Sync + 'static>(payload: ErasedPayload) -> DispatchFuture {
            Box::pin(async move {
                let event = payload
                    .downcast::<T>()
                    .map_err(|_| Error::runtime("Assembled event payload type changed"))?;
                laravel::event::dispatch(*event)
                    .await
                    .map_err(Error::from_framework_transport)
            })
        }
        Self {
            id: TypeId::of::<T>(),
            payload: Box::new(event),
            dispatch: dispatch::<T>,
        }
    }
    pub fn event_type_id(&self) -> TypeId {
        self.id
    }
    pub fn payload<T: Any>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }
    pub(super) async fn dispatch(self) -> Result<(), Error> {
        (self.dispatch)(self.payload).await
    }
}
pub trait WalletCreatedEventAssembler: Send + Sync {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error>;
}
pub trait TransactionCreatedEventAssembler: Send + Sync {
    fn create(&self, transaction: &Transaction) -> Result<AssembledEvent, Error>;
}
pub trait BalanceUpdatedEventAssembler: Send + Sync {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error>;
}

/// Default construction shared by three independently replaceable bindings.
pub struct DefaultEventAssembler {
    clock: Arc<dyn ClockService>,
}
impl DefaultEventAssembler {
    pub fn new(clock: Arc<dyn ClockService>) -> Self {
        Self { clock }
    }
}
impl WalletCreatedEventAssembler for DefaultEventAssembler {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error> {
        Ok(AssembledEvent::new(WalletCreatedEvent {
            holder_type: wallet.holder_type(),
            holder_id: wallet
                .holder_key()
                .ok_or_else(|| Error::runtime("Missing wallet holder"))?,
            wallet_id: crate::persistence::integer_key(wallet.key().as_ref())?,
            wallet_uuid: wallet.uuid(),
            created_at: self.clock.now()?,
        }))
    }
}
impl TransactionCreatedEventAssembler for DefaultEventAssembler {
    fn create(&self, transaction: &Transaction) -> Result<AssembledEvent, Error> {
        Ok(AssembledEvent::new(TransactionCreatedEvent {
            id: crate::persistence::integer_key(transaction.key().as_ref())?,
            wallet_id: crate::persistence::integer_key(transaction.wallet_key().as_ref())?,
            transaction_type: transaction.transaction_type(),
            created_at: self.clock.now()?,
        }))
    }
}
impl BalanceUpdatedEventAssembler for DefaultEventAssembler {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error> {
        let balance = match wallet.raw_original_balance() {
            NumberInput::Text(value) => value,
            NumberInput::Integer(value) => value.to_string(),
            NumberInput::LegacyFloat(value) => crate::math::legacy_float_text(value),
        };
        Ok(AssembledEvent::new(BalanceUpdatedEvent {
            wallet_id: crate::persistence::integer_key(wallet.key().as_ref())?,
            wallet_uuid: wallet.uuid(),
            balance,
            updated_at: self.clock.now()?,
        }))
    }
}
