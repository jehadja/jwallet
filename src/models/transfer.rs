use super::*;
use crate::{
    Error, NumberInput, records::AttributeValue as A, state::WalletKey, transfer::TransferStatus,
};
use std::sync::Arc;
#[derive(Default)]
pub(super) struct TransferRelations {
    from: Option<Option<Arc<Wallet>>>,
    to: Option<Option<Arc<Wallet>>>,
    deposit: Option<Option<Arc<Transaction>>>,
    withdraw: Option<Option<Arc<Transaction>>>,
}

impl Transfer {
    fn attribute(&self, name: &str) -> Option<A> {
        self._record.state().attribute(name)
    }
    pub(crate) fn linked_key(&self, name: &str) -> Option<WalletKey> {
        match self.attribute(name) {
            Some(A::Integer(n)) => Some(WalletKey::Integer(n)),
            Some(A::Text(s)) => Some(WalletKey::Text(s)),
            _ => None,
        }
    }
    fn text(&self, name: &str) -> String {
        match self.attribute(name) {
            Some(A::Text(s)) => s,
            Some(A::Integer(n)) => n.to_string(),
            _ => String::new(),
        }
    }
    pub fn discount(&self) -> NumberInput {
        self.text("discount").into()
    }
    pub fn fee(&self) -> NumberInput {
        self.text("fee").into()
    }
    pub fn key(&self) -> Option<WalletKey> {
        self._record.state().key()
    }
    pub fn from_key(&self) -> Option<WalletKey> {
        self.linked_key("from_id")
    }
    pub fn to_key(&self) -> Option<WalletKey> {
        self.linked_key("to_id")
    }
    pub fn uuid(&self) -> String {
        self.text("uuid")
    }
    pub fn get_table(&self) -> String {
        self._record
            .state()
            .stored_table()
            .unwrap_or_else(crate::persistence::transfer_table)
    }
    pub fn status(&self) -> TransferStatus {
        TransferStatus::from_name(&self.text("status")).expect("persisted transfer status")
    }
    pub fn status_last(&self) -> Option<TransferStatus> {
        TransferStatus::from_name(&self.text("status_last"))
    }
    pub fn extra(&self) -> Option<crate::Metadata> {
        match self.attribute("extra") {
            Some(A::Json(v)) => Some(v),
            _ => None,
        }
    }
    pub fn deleted_at(&self) -> Option<laravel::time::ZonedDateTime> {
        match self.attribute("deleted_at") {
            Some(A::DateTime(v)) => Some(v),
            _ => None,
        }
    }
    pub fn from_record(record: Arc<dyn crate::records::TransferRecord>) -> Self {
        Self {
            _record: record,
            relations: std::sync::Mutex::default(),
        }
    }
    pub fn record<T: std::any::Any>(&self) -> Option<&T> {
        self._record.as_any().downcast_ref::<T>()
    }
    pub fn record_state(&self) -> Option<&Arc<crate::records::TransferRecordState>> {
        Some(self._record.state())
    }
    pub fn relation_loaded(&self, relation: &str) -> bool {
        let relations = self.relations.lock().expect("transfer relation cache");
        match relation {
            "from" => relations.from.is_some(),
            "to" => relations.to.is_some(),
            "deposit" => relations.deposit.is_some(),
            "withdraw" => relations.withdraw.is_some(),
            _ => false,
        }
    }
    pub(crate) fn set_transaction_relations(
        &self,
        withdraw: Option<Arc<Transaction>>,
        deposit: Option<Arc<Transaction>>,
    ) {
        let mut relations = self.relations.lock().expect("transfer relation cache");
        relations.withdraw = Some(withdraw);
        relations.deposit = Some(deposit);
    }
    pub(crate) fn set_relations(
        &self,
        from: Arc<Wallet>,
        to: Arc<Wallet>,
        withdraw: Arc<Transaction>,
        deposit: Arc<Transaction>,
    ) {
        *self.relations.lock().expect("transfer relation cache") = TransferRelations {
            from: Some(Some(from)),
            to: Some(Some(to)),
            withdraw: Some(Some(withdraw)),
            deposit: Some(Some(deposit)),
        };
    }
    pub async fn from_wallet(&self) -> Result<Option<Arc<Wallet>>, Error> {
        if let Some(value) = self
            .relations
            .lock()
            .expect("transfer relation cache")
            .from
            .clone()
        {
            return Ok(value);
        }
        let value = crate::persistence::find_wallet_by_id_on(
            self.from_key().as_ref(),
            self._record.state().configured_connection().as_deref(),
        )
        .await?;
        let mut relations = self.relations.lock().expect("transfer relation cache");
        Ok(relations.from.get_or_insert(value).clone())
    }
    pub async fn to_wallet(&self) -> Result<Option<Arc<Wallet>>, Error> {
        if let Some(value) = self
            .relations
            .lock()
            .expect("transfer relation cache")
            .to
            .clone()
        {
            return Ok(value);
        }
        let value = crate::persistence::find_wallet_by_id_on(
            self.to_key().as_ref(),
            self._record.state().configured_connection().as_deref(),
        )
        .await?;
        let mut relations = self.relations.lock().expect("transfer relation cache");
        Ok(relations.to.get_or_insert(value).clone())
    }
    pub async fn deposit(&self) -> Result<Option<Arc<Transaction>>, Error> {
        if let Some(value) = self
            .relations
            .lock()
            .expect("transfer relation cache")
            .deposit
            .clone()
        {
            return Ok(value);
        }
        let value = crate::persistence::transaction_by_id_on(
            self.linked_key("deposit_id").as_ref(),
            self._record.state().configured_connection().as_deref(),
        )
        .await?;
        let mut relations = self.relations.lock().expect("transfer relation cache");
        Ok(relations.deposit.get_or_insert(value).clone())
    }
    pub async fn withdraw(&self) -> Result<Option<Arc<Transaction>>, Error> {
        if let Some(value) = self
            .relations
            .lock()
            .expect("transfer relation cache")
            .withdraw
            .clone()
        {
            return Ok(value);
        }
        let value = crate::persistence::transaction_by_id_on(
            self.linked_key("withdraw_id").as_ref(),
            self._record.state().configured_connection().as_deref(),
        )
        .await?;
        let mut relations = self.relations.lock().expect("transfer relation cache");
        Ok(relations.withdraw.get_or_insert(value).clone())
    }
    pub async fn refresh(self: &Arc<Self>) -> Result<Arc<Self>, Error> {
        crate::persistence::lifecycle::reload_transfer(self).await?;
        let (from, to, deposit, withdraw) = {
            let mut relations = self.relations.lock().expect("transfer relation cache");
            let loaded = (
                relations.from.is_some(),
                relations.to.is_some(),
                relations.deposit.is_some(),
                relations.withdraw.is_some(),
            );
            *relations = TransferRelations::default();
            loaded
        };
        if from {
            self.from_wallet().await?;
        }
        if to {
            self.to_wallet().await?;
        }
        if deposit {
            self.deposit().await?;
        }
        if withdraw {
            self.withdraw().await?;
        }
        Ok(self.clone())
    }
    pub async fn delete(&self) -> Result<bool, Error> {
        crate::persistence::delete_transfer(self).await
    }
    /// Serialize actual attributes and loaded relations without lazy-loading relations.
    /// Loaded wallet balances use their async accessor and can access the cache or SQL.
    pub async fn to_array(&self) -> Result<crate::Metadata, Error> {
        let mut map = serialize_attributes(self._record.state().snapshot().attributes);
        let (from, to, deposit, withdraw) = {
            let relations = self.relations.lock().expect("transfer relation cache");
            (
                relations.from.clone(),
                relations.to.clone(),
                relations.deposit.clone(),
                relations.withdraw.clone(),
            )
        };
        for (name, relation) in [("from", from), ("to", to)] {
            if let Some(relation) = relation {
                let value = if let Some(wallet) = relation {
                    let mut values = serialize_attributes(
                        wallet
                            .record_state()
                            .expect("wallet state")
                            .snapshot()
                            .attributes,
                    );
                    if values.contains_key("balance") {
                        values.insert("balance".into(), wallet.balance().await?.into());
                    }
                    if values.contains_key("meta") {
                        values.insert(
                            "meta".into(),
                            wallet.meta().unwrap_or(serde_json::Value::Null),
                        );
                    }
                    values.into()
                } else {
                    serde_json::Value::Null
                };
                map.insert(name.into(), value);
            }
        }
        for (name, relation) in [("deposit", deposit), ("withdraw", withdraw)] {
            if let Some(relation) = relation {
                map.insert(
                    name.into(),
                    relation
                        .map(|transaction| {
                            let mut values = serialize_attributes(
                                transaction
                                    .record_state()
                                    .expect("transaction state")
                                    .snapshot()
                                    .attributes,
                            );
                            if values.contains_key("meta") {
                                values.insert(
                                    "meta".into(),
                                    transaction.meta().unwrap_or(serde_json::Value::Null),
                                );
                            }
                            values.into()
                        })
                        .unwrap_or(serde_json::Value::Null),
                );
            }
        }
        Ok(map.into())
    }
    pub fn query() -> TransferQuery {
        TransferQuery::default()
    }
}
#[derive(Clone, Default)]
pub struct TransferQuery {
    pub(crate) from_ids: Option<Vec<Option<WalletKey>>>,
    pub(crate) to_id: Option<Option<WalletKey>>,
    pub(crate) status: Option<TransferStatus>,
    pub(crate) parent_connection: Option<String>,
}
impl TransferQuery {
    pub fn with_parent_connection(mut self, connection: Option<String>) -> Self {
        self.parent_connection = connection;
        self
    }
    pub fn where_to_id(mut self, key: Option<WalletKey>) -> Self {
        self.to_id = Some(key);
        self
    }
    pub fn where_status(mut self, status: TransferStatus) -> Self {
        self.status = Some(status);
        self
    }
    pub fn where_in_from_ids(mut self, ids: &[Option<WalletKey>]) -> Self {
        self.from_ids = Some(ids.to_vec());
        self
    }
    pub async fn count(&self) -> Result<u64, Error> {
        crate::persistence::transfer_count(self).await
    }
    pub async fn get(&self) -> Result<Vec<Arc<Transfer>>, Error> {
        crate::persistence::transfer_query_get(self).await
    }
    pub async fn first(&self) -> Result<Option<Arc<Transfer>>, Error> {
        crate::persistence::transfer_query_first(self).await
    }
}

fn serialize_attributes(
    attributes: crate::records::Attributes,
) -> serde_json::Map<String, serde_json::Value> {
    attributes
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                A::Null => serde_json::Value::Null,
                A::Bool(value) => value.into(),
                A::Integer(value) => value.into(),
                A::Text(value) => value.into(),
                A::Json(value) => value,
                A::LegacyFloat(value) => serde_json::json!(value),
                A::DateTime(value) => format!("{:.6}", value.timestamp()).into(),
            };
            (name, value)
        })
        .collect()
}
