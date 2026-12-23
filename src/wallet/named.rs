use super::*;
use crate::models::{ModelOwner, WalletRelationQuery};
use laravel::str::Str;

impl WalletService {
    pub async fn load_default_wallet_relations(
        &self,
        owners: &[&dyn ModelOwner],
        wallet_transactions: bool,
    ) -> Result<(), Error> {
        for owner in owners {
            let wallet = self.wallet_for(*owner).await?;
            wallet.holder().await?;
            if wallet_transactions {
                wallet.load_wallet_transactions().await?;
            }
        }
        Ok(())
    }
    pub async fn load_named_wallet_relations(
        &self,
        owner: &dyn ModelOwner,
        wallet_transactions: bool,
    ) -> Result<(), Error> {
        let wallets = self.wallets(owner).get().await?;
        if wallet_transactions {
            for wallet in &wallets {
                wallet.load_wallet_transactions().await?;
            }
        }
        owner.holder_ref().set_loaded_named_wallets(wallets);
        Ok(())
    }
    pub async fn find_by_slug(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        slug: &str,
    ) -> Result<Option<Arc<Wallet>>, Error> {
        self.models
            .find_by_slug(&holder.holder_ref().kind, holder.model_key().as_ref(), slug)
            .await
    }
    pub async fn get_by_slug(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        slug: &str,
    ) -> Result<Arc<Wallet>, Error> {
        self.models
            .get_by_slug(&holder.holder_ref().kind, holder.model_key().as_ref(), slug)
            .await
    }
    pub async fn find_by_uuid(&self, uuid: &str) -> Result<Option<Arc<Wallet>>, Error> {
        self.models.find_by_uuid(uuid).await
    }
    pub async fn get_by_uuid(&self, uuid: &str) -> Result<Arc<Wallet>, Error> {
        self.models.get_by_uuid(uuid).await
    }
    pub async fn find_by_id(&self, id: i64) -> Result<Option<Arc<Wallet>>, Error> {
        self.models.find_by_id(id).await
    }
    pub async fn get_by_id(&self, id: i64) -> Result<Arc<Wallet>, Error> {
        self.models.get_by_id(id).await
    }
    pub async fn create_wallet(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        attributes: crate::records::Attributes,
    ) -> Result<Arc<Wallet>, Error> {
        let owner = creation::BorrowedOwner(holder);
        let wallet = laravel::resolve::<dyn creation::WalletCreationPolicy>()
            .await
            .map_err(Error::from_framework_transport)?
            .create(
                &creation::WalletCreationContext::new(self),
                creation::WalletCreationRequest {
                    owner: &owner,
                    attributes,
                },
            )
            .await?;
        if let Some(projection) = holder.owned_model() {
            wallet.set_holder(projection);
        } else {
            wallet.holder().await?;
        }
        holder.holder_ref().cache_named_wallet(wallet.clone());
        Ok(wallet)
    }
    pub(super) async fn create_wallet_default(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        attributes: crate::records::Attributes,
    ) -> Result<Arc<Wallet>, Error> {
        let mut data = indexmap::IndexMap::from([
            ("balance".to_owned(), A::Integer(0)),
            (
                "decimal_places".to_owned(),
                A::Integer(self.creating_decimal_places()),
            ),
        ]);
        if let Some(configuration) = &self.creating {
            data.extend(configuration.attributes());
        }
        data.insert("uuid".to_owned(), A::Text(self.identifier.generate()?));
        data.extend(attributes);
        let attributes =
            owned_attributes(data, &holder.holder_ref().kind, holder.model_key().as_ref());
        let wallet = self.models.create(attributes).await?;
        laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?
            .wallet_created(&wallet)
            .await?;
        Ok(wallet)
    }
    pub async fn get_wallet(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        slug: &str,
    ) -> Result<Option<Arc<Wallet>>, Error> {
        match self.get_wallet_or_fail(holder, slug).await {
            Ok(wallet) => Ok(Some(wallet)),
            Err(error)
                if error.kind() == crate::ErrorKind::ModelNotFound
                    && error.origin() == crate::ErrorOrigin::Package =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
    pub async fn get_wallet_or_fail(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        slug: &str,
    ) -> Result<Arc<Wallet>, Error> {
        holder.holder_ref().prime_named_wallets();
        if let Some(wallet) = holder.holder_ref().named_wallet(slug) {
            wallet.holder().await?;
            return Ok(wallet);
        }
        // The required lookup preserves the selected repository's typed cause.
        let wallet = self.get_by_slug(holder, slug).await?;
        if let Some(projection) = holder.owned_model() {
            wallet.set_holder(projection);
        } else {
            wallet.holder().await?;
        }
        holder.holder_ref().cache_named_wallet(wallet.clone());
        Ok(wallet)
    }
    pub async fn has_wallet(
        &self,
        holder: &(impl ModelOwner + ?Sized),
        slug: &str,
    ) -> Result<bool, Error> {
        Ok(self.get_wallet(holder, slug).await?.is_some())
    }
    pub fn wallets(&self, holder: &(impl ModelOwner + ?Sized)) -> WalletRelationQuery {
        WalletRelationQuery {
            holder_kind: holder.holder_ref().kind.clone(),
            holder_key: holder.model_key(),
            parent_connection: holder.model_connection(),
            ..WalletRelationQuery::default()
        }
    }
    pub async fn loaded_wallets(
        &self,
        holder: &(impl ModelOwner + ?Sized),
    ) -> Result<Vec<Arc<Wallet>>, Error> {
        if let Some(wallets) = holder.holder_ref().loaded_named_wallets() {
            return Ok(wallets);
        }
        self.load_wallets(holder).await?;
        Ok(holder
            .holder_ref()
            .loaded_named_wallets()
            .expect("wallet relation was loaded"))
    }
    pub async fn load_wallets(&self, holder: &(impl ModelOwner + ?Sized)) -> Result<(), Error> {
        holder
            .holder_ref()
            .set_loaded_named_wallets(self.wallets(holder).get().await?);
        Ok(())
    }
    pub fn default_wallet_exists_condition(
        &self,
        holder_kind: &str,
        outer_key_column: &str,
    ) -> Result<laravel::db::Condition, Error> {
        Ok(crate::persistence::named_default_wallet_condition(
            holder_kind,
            outer_key_column,
            &self.defaults.slug,
        ))
    }
}

impl WalletRelationQuery {
    /// Create through the holder relation, using model defaults. This bypasses
    /// the named-wallet service's policy, repository, event and holder cache.
    pub async fn create(
        &self,
        attributes: crate::records::Attributes,
    ) -> Result<Arc<Wallet>, Error> {
        let uuid = laravel::resolve::<dyn crate::identifier::IdentifierFactoryService>()
            .await
            .map_err(Error::from_framework_transport)?
            .generate()?;
        let mut data = indexmap::IndexMap::from([
            ("balance".to_owned(), A::Integer(0)),
            ("decimal_places".to_owned(), A::Integer(2)),
            ("uuid".to_owned(), A::Text(uuid)),
        ]);
        data.extend(attributes);
        crate::persistence::create_named_wallet(RecordSeed {
            table: Some(crate::persistence::wallet_table()),
            connection: self.parent_connection.clone(),
            attributes: owned_attributes(data, &self.holder_kind, self.holder_key.as_ref()),
            ..RecordSeed::empty()
        })
        .await
    }
}

fn owned_attributes(
    mut data: indexmap::IndexMap<String, A>,
    kind: &str,
    key: Option<&crate::state::WalletKey>,
) -> crate::records::Attributes {
    if !data.contains_key("slug")
        && let Some(A::Text(name)) = data.get("name")
    {
        data.insert("slug".into(), A::Text(name.slug()));
    }
    // MorphMany always writes the actual owner's identity after filling input.
    data.insert("holder_type".into(), A::Text(kind.to_owned()));
    data.insert(
        "holder_id".into(),
        key.map(crate::persistence::key_value).unwrap_or(A::Null),
    );
    data.into_iter().collect()
}
