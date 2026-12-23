//! Transfer options, statuses and replaceable status-update repositories.
use crate::Error;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransferStatus {
    Exchange,
    Transfer,
    Paid,
    Refund,
    Gift,
}

impl TransferStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Exchange => "exchange",
            Self::Transfer => "transfer",
            Self::Paid => "paid",
            Self::Refund => "refund",
            Self::Gift => "gift",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "exchange" => Some(Self::Exchange),
            "transfer" => Some(Self::Transfer),
            "paid" => Some(Self::Paid),
            "refund" => Some(Self::Refund),
            "gift" => Some(Self::Gift),
            _ => None,
        }
    }
}

/// Independent options for each leg; source default confirmation is true.
pub struct TransferOption {
    pub meta: Option<crate::Metadata>,
    pub confirmed: bool,
    pub uuid: Option<String>,
}
pub enum TransferLegInput {
    Metadata(crate::Metadata),
    Option(TransferOption),
}
pub struct Extra {
    pub deposit: Option<TransferLegInput>,
    pub withdraw: Option<TransferLegInput>,
    pub uuid: Option<String>,
    pub extra: Option<crate::Metadata>,
}
pub enum TransferExtra {
    Metadata(crate::Metadata),
    Options(Box<Extra>),
}

#[async_trait::async_trait]
pub trait TransferRepository: Send + Sync {
    async fn insert_one(
        &self,
        dto: &dyn crate::transform::TransferDtoContract,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        crate::persistence::repository_insert_transfer(dto).await
    }
    async fn insert(
        &self,
        objects: &[&dyn crate::transform::TransferDtoContract],
    ) -> Result<(), Error> {
        crate::persistence::repository_insert_transfers(objects).await
    }

    async fn find_by_uuids(
        &self,
        uuids: &[String],
    ) -> Result<Vec<Arc<crate::models::Transfer>>, Error> {
        crate::persistence::repository_find_transfers(uuids).await
    }
    async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error>;
}
#[async_trait::async_trait]
pub trait PurchaseRepository: Send + Sync {
    async fn sync_by_transfers(
        &self,
        transfers: &[Arc<crate::models::Transfer>],
    ) -> Result<(), Error> {
        SqlPurchaseRepository.sync_by_transfers(transfers).await
    }
    async fn update_status_by_transfer_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error>;
}

pub struct TransferService {
    _transfer: Arc<dyn TransferRepository>,
    _purchase: Arc<dyn PurchaseRepository>,
}
impl TransferService {
    pub fn new(
        transfer: Arc<dyn TransferRepository>,
        purchase: Arc<dyn PurchaseRepository>,
    ) -> Self {
        Self {
            _transfer: transfer,
            _purchase: purchase,
        }
    }
    pub async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<bool, Error> {
        if ids.is_empty() {
            return Ok(false);
        }
        let updated = self._transfer.update_status_by_ids(status, ids).await?;
        if updated != ids.len() {
            return Ok(false);
        }
        self._purchase
            .update_status_by_transfer_ids(status, ids)
            .await?;
        Ok(updated > 0)
    }
}

/// Default native SQL implementation of the replaceable status-update port.
#[derive(Default)]
pub struct SqlTransferRepository;
#[async_trait::async_trait]
impl TransferRepository for SqlTransferRepository {
    async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        usize::try_from(crate::persistence::update_transfer_status(status, ids).await?).map_err(
            |_| {
                Error::from_parts(
                    crate::ErrorKind::IntegerOverflow,
                    "Updated transfer count does not fit this platform",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            },
        )
    }
}
/// Purchase status counts do not determine TransferService success; errors still propagate.
#[derive(Default)]
pub struct SqlPurchaseRepository;
#[async_trait::async_trait]
impl PurchaseRepository for SqlPurchaseRepository {
    async fn sync_by_transfers(
        &self,
        transfers: &[Arc<crate::models::Transfer>],
    ) -> Result<(), Error> {
        match transfers {
            [] => Ok(()),
            [transfer] => crate::persistence::record_purchase(transfer).await,
            _ => crate::persistence::record_purchases(transfers).await,
        }
    }
    async fn update_status_by_transfer_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        usize::try_from(crate::persistence::update_purchase_status(status, ids).await?).map_err(
            |_| {
                Error::from_parts(
                    crate::ErrorKind::IntegerOverflow,
                    "Updated purchase count does not fit this platform",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            },
        )
    }
}
