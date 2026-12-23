# ADR-0005: Preserve model capabilities and nullable relationship state

Status: Accepted API contract; relationship behavior remains unimplemented.
Date: 2026-12-05.

## Context

Source models do not all implement the same wallet interfaces. UserCashier has
the default/named wallet relations but does not implement Wallet. User and
UserMulti implement Wallet but are not Customer; Buyer and the Wallet model are
Customer. Discount and tax services inspect the original object before casting
it to its wallet. Inferring all these capabilities from a holder key or resolved
wallet would change valid inputs and fee/discount behavior.

Likewise, ordinary belongsTo/morphTo relationships can return null. The
[BA nullable audit](../analysis/nullable-relation-contract.md) includes exact
affected calls and executable locked-PHP observations of missing Manager rows,
force/soft deletion, loaded-null caching and invalid configuration.

## Decision

Separate a general ModelOwner context from the actual WalletOwner capability.
General default/named wallet acquisition and creation accept ModelOwner.
WalletTarget::Holder, Cast.get_wallet and wallet operations require WalletOwner.
Existing real WalletOwner implementations may bridge to ModelOwner; Cashier
implements only ModelOwner. The bare HolderRef remains identity data rather
than proof that its source model implements Wallet.

Native fixture forwards pass their actual model object into wallet operations,
preserving its dynamic default policy and capabilities. PayableModel supports
ModelOwner plus actual Any identity, because a valid payable/holder model can be
Cashier. Its resolver returns real native model reads, not copied class labels.

Customer remains an explicit capability exposing its actual WalletTarget.
Product requires a real wallet-capable model and actual type identity. Taxable,
minimum/maximum fee, merchant deduction and personal discount callbacks belong
to the original target/concrete record. Never automatically transfer a holder's
capabilities to its resolved Wallet record.

Expose ordinary relationship reads as `Result<Option<Arc<Related>>, Error>`:

- Transaction.payable and Transaction.wallet;
- Wallet.holder;
- Transfer.from/to/deposit/withdraw;
- Purchase.transfer/from/to.

Null foreign keys or missing/normally soft-scoped related rows yield Ok(None).
Invalid definitions/configuration, lazy-loading violations, transport/query and
connection failures remain errors. Preserve constructor/configuration resolution
order: invalid configured classes can fail even when a foreign key is null.
Explicit getBy/firstOrFail methods retain their separate not-found errors.

Relationship state distinguishes unloaded, loaded-null and loaded-model.
Loaded-null is still relationLoaded=true and repeated reads do not retry.
Previously cached/injected models are returned without revalidating database
existence. Freshly hydrated instances have independent relation/original/cache
state even when their keys match.

The actor's default-wallet relation is a separate withDefault/withTrashed path.
Keep valid default-wallet acquisition distinct from nullable ordinary relations.
Wallet.wallet resolves the wallet's holder and then that holder's default wallet;
it is not a universal self alias for arbitrary named wallets. Missing holder can
fail this dependent operation even though the direct holder read returns None.

The default relation query uses the configured default slug. Dynamic default
slug policy only fills an unsaved fallback after that query misses; do not
silently repair fresh-instance behavior by changing the lookup to dynamic slug.

## Consequences

Existing primary tests explicitly require Some only at their original nonnull
dereference/type-check sites. Preserve is(None)=false and every repeated access;
do not turn absence into an expected domain exception that lets broken setup
pass. BA/QA proofs must be refreshed for changed bodies and helpers.

Consumers requiring a related object preserve their source failure boundary.
Passing null into a typed Cast operation can cause TypeError; dereferencing null
can cause PHP Error. Actual DatabaseService wrapping happens only at its own
boundary, preserving previous errors; optional getters themselves return None.

These contracts and infrastructure checks do not implement wallet relations or
establish behavioral equality. Full test-port review still precedes wallet
implementation, meaningful red evidence remains per reachable behavior, and
backend-specific quirks require their own reference characterization.

## Native identity adapter evidence

The selected SDK's generated `is(&Self)` and `__is<M>(&M, &M)` cannot compare
different model classes. Its helper also treats an unnamed connection as the
runtime default name. The locked PHP Model compares public key, logical table
and configured connection name strictly, without requiring the same class or an
existing row. Therefore a cross-model source assertion uses an explicitly named
compatibility adapter over actual native records, keys and metadata; it is not
reported as generated native cross-model `is` support.

Do not substitute an actual-type assertion, UUID equality, pointer identity or
an existence guard. Preserve the source public key in the documented Manager
stored-UUID/public-integer case, and explicitly map physical test-host connection
names without making distinct configured names equal. Unsupported native model
capabilities remain adapter errors. Same-table cross-class equality and distinct
key/table/connection controls must verify the adapter independently before final
fixture approval.
