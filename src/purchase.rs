//! Purchase ledger matching and count-aware legacy transfer selection.
use crate::{
    Error,
    basket::{BasketContract, BasketKey},
    models::{Transfer, WalletTarget},
    product::{Customer, Product},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    sync::Arc,
};

pub struct PurchaseQuery<'a> {
    pub customer: &'a dyn Customer,
    pub product: &'a dyn Product,
    pub include_gifts: bool,
    pub receiving: Option<WalletTarget<'a>>,
}
impl<'a> PurchaseQuery<'a> {
    pub fn create(
        customer: &'a dyn Customer,
        product: &'a dyn Product,
        include_gifts: bool,
        receiving: Option<WalletTarget<'a>>,
    ) -> Self {
        Self {
            customer,
            product,
            include_gifts,
            receiving,
        }
    }
}
type MatchKey = (i64, i64, bool);
#[derive(Default)]
pub struct PurchaseQueryHandler;
impl PurchaseQueryHandler {
    pub async fn one(&self, query: PurchaseQuery<'_>) -> Result<Option<Arc<Transfer>>, Error> {
        Ok(self
            .apply(vec![(BasketKey::Integer(0), query)])
            .await?
            .pop()
            .and_then(|(_, transfer)| transfer))
    }
    pub async fn apply(
        &self,
        queries: Vec<(BasketKey, PurchaseQuery<'_>)>,
    ) -> Result<Vec<(BasketKey, Option<Arc<Transfer>>)>, Error> {
        if queries.is_empty() {
            return Ok(vec![]);
        }
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let mut mapped = Vec::with_capacity(queries.len());
        let mut from_ids = BTreeSet::new();
        let mut to_ids = BTreeSet::new();
        for (key, query) in queries {
            let from = cast
                .get_wallet(query.customer.wallet_target(), true)
                .await?;
            let to = cast
                .get_wallet(
                    query
                        .receiving
                        .unwrap_or(WalletTarget::Holder(query.product)),
                    true,
                )
                .await?;
            let from = crate::persistence::purchase::integer_wallet_key(from.key())?;
            let to = crate::persistence::purchase::integer_wallet_key(to.key())?;
            from_ids.insert(from);
            to_ids.insert(to);
            mapped.push((key, (from, to, query.include_gifts)));
        }
        let from_ids = from_ids.into_iter().collect::<Vec<_>>();
        let to_ids = to_ids.into_iter().collect::<Vec<_>>();
        let mut matches = HashMap::<MatchKey, i64>::new();
        for row in crate::persistence::purchase::ledger_matches(&from_ids, &to_ids).await? {
            if row.status == "paid" {
                matches
                    .entry((row.from_id, row.to_id, false))
                    .or_insert(row.transfer_id);
            }
            matches
                .entry((row.from_id, row.to_id, true))
                .or_insert(row.transfer_id);
        }
        let mut missing = HashSet::new();
        for (_, (from, to, gifts)) in &mapped {
            if !matches.contains_key(&(*from, *to, false)) {
                missing.insert((*from, *to, false));
            }
            if *gifts && !matches.contains_key(&(*from, *to, true)) {
                missing.insert((*from, *to, true));
            }
        }
        if !missing.is_empty() {
            for row in crate::persistence::purchase::transfer_matches(&from_ids, &to_ids).await? {
                let strict = (row.from_id, row.to_id, false);
                let gifts = (row.from_id, row.to_id, true);
                if row.status == "paid" && missing.contains(&strict) {
                    matches.entry(strict).or_insert(row.transfer_id);
                }
                if missing.contains(&gifts) {
                    matches.entry(gifts).or_insert(row.transfer_id);
                }
            }
        }
        let ids = matches
            .values()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut loaded = HashMap::new();
        for transfer in crate::persistence::purchase::load_transfers(&ids).await? {
            loaded.insert(
                crate::persistence::purchase::integer_wallet_key(transfer.key())?,
                transfer,
            );
        }
        Ok(mapped
            .into_iter()
            .map(|(key, match_key)| {
                let transfer = matches
                    .get(&match_key)
                    .and_then(|id| loaded.get(id))
                    .cloned();
                (key, transfer)
            })
            .collect())
    }
}
#[derive(Default)]
pub struct PurchaseService;
impl PurchaseService {
    pub async fn already(
        &self,
        customer: &dyn Customer,
        basket: &dyn BasketContract,
        gifts: bool,
    ) -> Result<Vec<Arc<Transfer>>, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let items = basket.items();
        let mut to_ids = BTreeSet::new();
        for (_, item) in &items {
            let wallet = cast
                .get_wallet(
                    item.receiving()
                        .copied()
                        .unwrap_or(WalletTarget::Holder(item.product())),
                    true,
                )
                .await?;
            to_ids.insert(crate::persistence::purchase::integer_wallet_key(
                wallet.key(),
            )?);
        }
        if to_ids.is_empty() {
            return Ok(vec![]);
        }
        let from = cast.get_wallet(customer.wallet_target(), false).await?;
        let rows = crate::persistence::purchase::transfer_matches_from_key(
            from.key().as_ref(),
            &to_ids.into_iter().collect::<Vec<_>>(),
        )
        .await?;
        let eligible = rows
            .into_iter()
            .filter(|row| gifts || row.status == "paid")
            .collect::<Vec<_>>();
        let ids = eligible
            .iter()
            .map(|row| row.transfer_id)
            .collect::<Vec<_>>();
        let mut loaded = HashMap::new();
        for transfer in crate::persistence::purchase::load_transfers(&ids).await? {
            loaded.insert(
                crate::persistence::purchase::integer_wallet_key(transfer.key())?,
                transfer,
            );
        }
        let mut grouped = HashMap::<i64, VecDeque<Arc<Transfer>>>::new();
        for row in eligible {
            if let Some(transfer) = loaded.get(&row.transfer_id) {
                grouped
                    .entry(row.to_id)
                    .or_default()
                    .push_back(transfer.clone());
            }
        }
        let mut selected = Vec::new();
        for (_, item) in items {
            let wallet = cast
                .get_wallet(
                    item.receiving()
                        .copied()
                        .unwrap_or(WalletTarget::Holder(item.product())),
                    true,
                )
                .await?;
            let to = crate::persistence::purchase::integer_wallet_key(wallet.key())?;
            if let Some(available) = grouped.get_mut(&to) {
                for _ in 0..item.count() {
                    if let Some(transfer) = available.pop_front() {
                        selected.push(transfer);
                    } else {
                        break;
                    }
                }
            }
        }
        Ok(selected)
    }
}
