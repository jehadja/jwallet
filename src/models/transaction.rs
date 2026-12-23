use super::*;
impl Transaction {
    pub fn model_identity(&self) -> crate::records::ModelIdentity {
        self._record.model_identity()
    }

    pub fn wallet_key(&self) -> Option<crate::state::WalletKey> {
        key_attribute(self._record.state().attribute("wallet_id"))
    }
    pub fn amount(&self) -> String {
        self._record.state().amount()
    }
    pub fn with_wallet() -> TransactionQuery {
        TransactionQuery {
            eager_wallet: true,
            ..TransactionQuery::default()
        }
    }
    pub fn uuid(&self) -> String {
        text_attribute(self._record.state().attribute("uuid"))
    }
    pub fn is_same(&self, _other: Option<&Transaction>) -> bool {
        _other.is_some_and(|other| {
            self.key() == other.key()
                && self.get_table() == other.get_table()
                && self._record.state().configured_connection()
                    == other._record.state().configured_connection()
        })
    }
    pub fn get_table(&self) -> String {
        self._record
            .state()
            .stored_table()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(crate::persistence::transaction_table)
    }
    pub async fn delete(&self) -> Result<bool, crate::Error> {
        crate::persistence::lifecycle::delete_transaction(self).await
    }
    pub fn deleted_at(&self) -> Option<laravel::time::ZonedDateTime> {
        crate::persistence::lifecycle::date_attribute(self._record.state().attribute("deleted_at"))
    }
    pub fn from_record(record: std::sync::Arc<dyn crate::records::TransactionRecord>) -> Self {
        Self {
            _record: record,
            relations: std::sync::Mutex::default(),
        }
    }
    pub fn record<T: std::any::Any>(&self) -> Option<&T> {
        self._record.as_any().downcast_ref::<T>()
    }
    pub fn record_state(&self) -> Option<&std::sync::Arc<crate::records::TransactionRecordState>> {
        Some(self._record.state())
    }

    pub fn key(&self) -> Option<crate::state::WalletKey> {
        self._record.state().key()
    }
    pub fn confirmed(&self) -> bool {
        matches!(
            self._record.state().attribute("confirmed"),
            Some(crate::records::AttributeValue::Bool(true))
        )
    }
    pub fn payable_key(&self) -> Option<crate::state::WalletKey> {
        key_attribute(self._record.state().attribute("payable_id"))
    }
    pub fn relation_loaded(&self, name: &str) -> bool {
        let relations = self.relations.lock().expect("transaction relation cache");
        match name {
            "wallet" => relations.wallet.is_some(),
            "payable" => relations.payable.is_some(),
            _ => false,
        }
    }
    pub(crate) fn set_wallet_relation(&self, wallet: Option<std::sync::Arc<Wallet>>) {
        self.relations
            .lock()
            .expect("transaction relation cache")
            .wallet = Some(wallet);
    }
    pub async fn wallet(&self) -> Result<Option<std::sync::Arc<Wallet>>, crate::Error> {
        if let Some(wallet) = self
            .relations
            .lock()
            .expect("transaction relation cache")
            .wallet
            .clone()
        {
            return Ok(wallet);
        }
        let wallet = match self.wallet_key() {
            Some(key) => {
                crate::persistence::find_wallet_by_id_on(
                    Some(&key),
                    self._record.state().configured_connection().as_deref(),
                )
                .await?
            }
            None => None,
        };
        Ok(self
            .relations
            .lock()
            .expect("transaction relation cache")
            .wallet
            .get_or_insert(wallet)
            .clone())
    }
    pub async fn payable(&self) -> Result<Option<std::sync::Arc<dyn PayableModel>>, crate::Error> {
        if let Some(model) = self
            .relations
            .lock()
            .expect("transaction relation cache")
            .payable
            .clone()
        {
            return Ok(model);
        }
        let model = match self.payable_key() {
            None => None,
            Some(key) => {
                laravel::resolve::<dyn PayableModelResolver>()
                    .await
                    .map_err(crate::Error::from_framework_transport)?
                    .load_on(
                        &text_attribute(self._record.state().attribute("payable_type")),
                        &key,
                        self._record.state().configured_connection().as_deref(),
                    )
                    .await?
            }
        };
        Ok(self
            .relations
            .lock()
            .expect("transaction relation cache")
            .payable
            .get_or_insert(model)
            .clone())
    }

    pub(crate) async fn refresh_loaded_relations(&self) -> Result<(), crate::Error> {
        let (wallet, payable) = {
            let mut relations = self.relations.lock().expect("transaction relation cache");
            let loaded = (relations.wallet.is_some(), relations.payable.is_some());
            *relations = super::TransactionRelations::default();
            loaded
        };
        if wallet {
            self.wallet().await?;
        }
        if payable {
            self.payable().await?;
        }
        Ok(())
    }
    pub fn query() -> TransactionQuery {
        TransactionQuery::default()
    }
    pub fn amount_int(&self) -> i64 {
        self.try_amount_int().expect("transaction amount is outside the signed integer accessor range; use amount() or try_amount_int()")
    }
    /// Checked native integer projection; the exact ledger amount remains available through `amount`.
    pub fn try_amount_int(&self) -> Result<i64, crate::Error> {
        crate::math::text_decimal::integer_part(&self.amount())?
            .parse()
            .map_err(|_| {
                crate::Error::from_parts(
                    crate::ErrorKind::IntegerOverflow,
                    "Amount does not fit an i64",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            })
    }
    pub async fn amount_float(&self) -> Result<String, crate::Error> {
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let related = self
            .wallet()
            .await?
            .ok_or_else(crate::persistence::named_wallet_missing)?;
        let wallet = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .get_wallet(WalletTarget::Wallet(&related), true)
            .await?;
        math.div(
            self.amount().into(),
            math.pow_ten(wallet.decimal_places().into())?.into(),
            Some(wallet.decimal_places()),
        )
    }
    pub fn transaction_type(&self) -> TransactionType {
        match text_attribute(self._record.state().attribute("type")).as_str() {
            "withdraw" => TransactionType::Withdraw,
            _ => TransactionType::Deposit,
        }
    }
    pub fn set_transaction_type(&self, kind: TransactionType) -> Result<(), crate::Error> {
        let value = match kind {
            TransactionType::Deposit => "deposit",
            TransactionType::Withdraw => "withdraw",
        };
        self._record.state().set_attribute(
            "type",
            crate::records::AttributeValue::Text(value.to_owned()),
        );
        Ok(())
    }
    pub async fn set_amount_float(
        &self,
        amount: impl Into<crate::NumberInput>,
    ) -> Result<(), crate::Error> {
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let related = self
            .wallet()
            .await?
            .ok_or_else(crate::persistence::named_wallet_missing)?;
        let wallet = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .get_wallet(WalletTarget::Wallet(&related), true)
            .await?;
        let amount = math.round(
            math.mul(
                amount.into(),
                math.pow_ten(wallet.decimal_places().into())?.into(),
                Some(wallet.decimal_places()),
            )?
            .into(),
            0,
        )?;
        self._record
            .state()
            .set_attribute("amount", crate::records::AttributeValue::Text(amount));
        Ok(())
    }

    pub fn meta(&self) -> Option<crate::Metadata> {
        self._record.state().meta()
    }
    pub fn set_meta(&self, meta: Option<crate::Metadata>) -> Result<(), crate::Error> {
        self._record.state().set_attribute(
            "meta",
            meta.map_or(
                crate::records::AttributeValue::Null,
                crate::records::AttributeValue::Json,
            ),
        );
        Ok(())
    }
    pub async fn save(&self) -> Result<bool, crate::Error> {
        crate::persistence::save_transaction(self).await
    }
}
