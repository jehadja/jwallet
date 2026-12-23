//! Source HasGift boundary. Payer and purchase owner remain independent identities.
use crate::{
    Error,
    models::{Transfer, WalletTarget},
    product::{Customer, Product},
};
use std::sync::Arc;
#[derive(Default)]
pub struct GiftService;
impl GiftService {
    pub async fn gift(
        &self,
        _payer: &dyn Customer,
        _to: WalletTarget<'_>,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<Arc<Transfer>, Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .execute_gift(_payer, _to, _product, _force)
            .await
    }
    pub async fn safe_gift(
        &self,
        _payer: &dyn Customer,
        _to: WalletTarget<'_>,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<Option<Arc<Transfer>>, Error> {
        match self.gift(_payer, _to, _product, _force).await {
            Ok(transfer) => Ok(Some(transfer)),
            Err(error) if error.origin() == crate::ErrorOrigin::Package => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub async fn force_gift(
        &self,
        _payer: &dyn Customer,
        _to: WalletTarget<'_>,
        _product: &dyn Product,
    ) -> Result<Arc<Transfer>, Error> {
        self.gift(_payer, _to, _product, true).await
    }
}
