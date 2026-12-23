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
        let mut pairs = BTreeSet::new();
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
            pairs.insert((from, to));
            mapped.push((key, (from, to, query.include_gifts)));
        }
        let pairs = pairs.into_iter().collect::<Vec<_>>();
        let mut matches = HashMap::<MatchKey, i64>::new();
        for row in crate::persistence::purchase::ledger_matches(&pairs).await? {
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
            let unresolved = pairs
                .into_iter()
                .filter(|&(from, to)| {
                    missing.contains(&(from, to, false)) || missing.contains(&(from, to, true))
                })
                .collect::<Vec<_>>();
            for row in crate::persistence::purchase::transfer_matches(&unresolved).await? {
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
        let ids = mapped
            .iter()
            .filter_map(|(_, key)| matches.get(key).copied())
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
        let mut quantities = std::collections::BTreeMap::<i64, u64>::new();
        for (_, item) in &items {
            let wallet = cast
                .get_wallet(
                    item.receiving()
                        .copied()
                        .unwrap_or(WalletTarget::Holder(item.product())),
                    true,
                )
                .await?;
            let id = crate::persistence::purchase::integer_wallet_key(wallet.key())?;
            let quantity = quantities.entry(id).or_default();
            *quantity = quantity.saturating_add(item.count().max(0) as u64);
        }
        if quantities.is_empty() {
            return Ok(vec![]);
        }
        let from = cast.get_wallet(customer.wallet_target(), false).await?;
        let transfers =
            crate::persistence::purchase::refund_candidates(from.key().as_ref(), quantities, gifts)
                .await?;
        let mut grouped = HashMap::<i64, VecDeque<Arc<Transfer>>>::new();
        for transfer in transfers {
            let to = crate::persistence::purchase::integer_wallet_key(transfer.to_key())?;
            grouped.entry(to).or_default().push_back(transfer);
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
        crate::persistence::purchase::load_refund_relations(&selected).await?;
        Ok(selected)
    }
}
