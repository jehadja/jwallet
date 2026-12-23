//! Replaceable named-wallet creation before identifiers or persistence are invoked.
use crate::{
    Error,
    models::{ModelOwner, Wallet},
    records::Attributes,
    wallet::WalletService,
};
use std::sync::Arc;

/// The actual caller's model and original attributes at the service boundary.
pub struct WalletCreationRequest<'a> {
    pub owner: &'a dyn ModelOwner,
    pub attributes: Attributes,
}

/// Explicit access to the native default without resolving the selected policy again.
pub struct WalletCreationContext<'a> {
    service: &'a WalletService,
}
impl<'a> WalletCreationContext<'a> {
    pub fn new(service: &'a WalletService) -> Self {
        Self { service }
    }
    pub async fn default_create(
        &self,
        request: WalletCreationRequest<'_>,
    ) -> Result<Arc<Wallet>, Error> {
        self.service
            .create_wallet_default(request.owner, request.attributes)
            .await
    }
}

/// Named creation is independent of default-wallet property construction and saves.
#[async_trait::async_trait]
pub trait WalletCreationPolicy: Send + Sync {
    async fn create(
        &self,
        context: &WalletCreationContext<'_>,
        request: WalletCreationRequest<'_>,
    ) -> Result<Arc<Wallet>, Error> {
        context.default_create(request).await
    }
}
#[derive(Default)]
pub struct DefaultWalletCreation;
#[async_trait::async_trait]
impl WalletCreationPolicy for DefaultWalletCreation {}

/// Borrow an unsized host adapter while retaining every capability on the actual model.
pub(super) struct BorrowedOwner<'a, T: ModelOwner + ?Sized>(pub(super) &'a T);
impl<T: ModelOwner + ?Sized> ModelOwner for BorrowedOwner<'_, T> {
    fn model_object(&self) -> Option<&crate::cast::ModelObject> {
        self.0.model_object()
    }
    fn owned_model(&self) -> Option<Arc<dyn crate::models::PayableModel>> {
        self.0.owned_model()
    }
    fn holder_ref(&self) -> &crate::models::HolderRef {
        self.0.holder_ref()
    }
    fn model_key(&self) -> Option<crate::state::WalletKey> {
        self.0.model_key()
    }
    fn model_exists(&self) -> bool {
        self.0.model_exists()
    }
    fn model_connection(&self) -> Option<String> {
        self.0.model_connection()
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        self.0.dynamic_default_slug()
    }
}
