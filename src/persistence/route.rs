//! Native handles selected from record metadata without constructing phantom records.
use super::*;
use crate::records::RecordRoute;

pub(crate) struct NativeRoute {
    pub(crate) connection: db::AnyConnection,
    pub(crate) metadata: RecordRoute,
    pub(crate) table: String,
}
impl NativeRoute {
    pub(crate) fn new(metadata: RecordRoute, fallback: String) -> Result<Self, Error> {
        let connection = match metadata.connection.as_deref() {
            Some(name) => db::connection(name),
            None => db::default_connection(),
        }
        .map_err(Error::from_framework_transport)?;
        let table = metadata.table.clone().unwrap_or(fallback);
        Ok(Self {
            connection,
            metadata,
            table,
        })
    }
    // A model factory can change its connection even after route selection.
    // Check the final write handle, including in caller-owned native transactions.
    pub(super) async fn ledger_write(&self) -> Result<db::Builder, Error> {
        let selected = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        if selected.get().in_transaction() && selected.get().name() != self.connection.name() {
            return Err(Error::connection_mismatch());
        }
        Ok(self.query())
    }
    pub(crate) fn query(&self) -> db::Builder {
        self.connection.table(physical(&self.table))
    }
}
pub(crate) fn wallet_route(wallet: &Wallet) -> Result<NativeRoute, Error> {
    NativeRoute::new(
        RecordRoute {
            model_identity: None,
            table: Some(wallet.get_table()),
            connection: wallet
                .record_state()
                .expect("wallet state")
                .configured_connection(),
        },
        wallet_table(),
    )
}
pub(crate) fn transaction_route(transaction: &Transaction) -> Result<NativeRoute, Error> {
    NativeRoute::new(
        RecordRoute {
            model_identity: Some(transaction.model_identity()),
            table: Some(transaction.get_table()),
            connection: transaction
                .record_state()
                .expect("transaction state")
                .configured_connection(),
        },
        transaction_table(),
    )
}
pub(crate) fn transfer_route(transfer: &crate::models::Transfer) -> Result<NativeRoute, Error> {
    NativeRoute::new(
        RecordRoute {
            model_identity: None,
            table: Some(transfer.get_table()),
            connection: transfer
                .record_state()
                .expect("transfer state")
                .configured_connection(),
        },
        transfer_table(),
    )
}
pub(crate) async fn configured_wallet_route() -> Result<NativeRoute, Error> {
    configured_wallet_route_on(None).await
}
pub(crate) async fn configured_wallet_route_on(parent: Option<&str>) -> Result<NativeRoute, Error> {
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut metadata = factories.wallet_factory().route();
    if metadata.connection.is_none() {
        metadata.connection = parent.map(str::to_owned);
    }
    NativeRoute::new(metadata, wallet_table())
}
pub(crate) async fn configured_transaction_route() -> Result<NativeRoute, Error> {
    configured_transaction_route_on(None).await
}
pub(crate) async fn configured_transaction_route_on(
    parent: Option<&str>,
) -> Result<NativeRoute, Error> {
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut metadata = factories.transaction_factory().route();
    if metadata.connection.is_none() {
        metadata.connection = parent.map(str::to_owned);
    }
    NativeRoute::new(metadata, transaction_table())
}
pub(crate) async fn configured_transfer_route() -> Result<NativeRoute, Error> {
    configured_transfer_route_on(None).await
}
pub(crate) async fn configured_transfer_route_on(
    parent: Option<&str>,
) -> Result<NativeRoute, Error> {
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut metadata = factories.transfer_factory().route();
    if metadata.connection.is_none() {
        metadata.connection = parent.map(str::to_owned);
    }
    NativeRoute::new(metadata, transfer_table())
}
pub(super) fn apply_metadata(seed: &mut RecordSeed, metadata: crate::records::RecordRoute) {
    if metadata.table.is_some() {
        seed.table = metadata.table;
    }
    if metadata.connection.is_some() {
        seed.connection = metadata.connection;
    }
}
