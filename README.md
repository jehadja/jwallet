<p align="center">
  <img src="docs/assets/jwallet.svg" width="265" alt="Jwallet">
</p>

<h1 align="center">Jwallet</h1>

<p align="center">
  <strong>Virtual wallets for Laravel Rust</strong><br>
  <a href="#support-policy"><img alt="v0.0.1 testing" src="https://img.shields.io/badge/v0.0.1-testing-515be6"></a>
  <img alt="Rust 1.99 or later" src="https://img.shields.io/badge/Rust-1.99%2B-353b50">
  <a href="https://laravel.com/rust"><img alt="Laravel Rust 0.2.0" src="https://img.shields.io/badge/Laravel_Rust-0.2.0-e74949"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-128468"></a>
</p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="https://jehadja.github.io/jwallet/#guide">Guide</a> ·
  <a href="#usage">Usage</a> ·
  <a href="tools/benchmark/results/current-v1/report.md">Benchmarks</a> ·
  <a href="https://jehadja.github.io/jwallet/#playground">Playground</a>
</p>

Jwallet adds deposits, withdrawals, transfers, purchases and refunds to
[Laravel for Rust](https://laravel.com/rust) applications. Amounts can exceed
64 bits. Pass minor units or decimal strings to keep them exact.

**Version 0.0.1 is for testing only. Do not use real funds.** A second review
found unresolved defects in credit limits, refunds and nested transactions.
Use fictional balances in an isolated database. The crate is available from
this checkout and has not been published to crates.io.

Jwallet is an independent Rust port of **[bavix/laravel-wallet](https://github.com/bavix/laravel-wallet)**.
Thank you to **Babichev Maxim (Bavix)** and the [original contributors](https://github.com/bavix/laravel-wallet/graphs/contributors)
for the PHP package, tests, and documentation that shaped this port.
The [reference revision](https://github.com/bavix/laravel-wallet/tree/8d1b74ba3d24e98821fe4391633b7d910a91159a)
is preserved under the [MIT license](LICENSE). Jwallet is independently maintained.

## Get started

Explore the [42 guide topics](https://jehadja.github.io/jwallet/#guide) and the
[browser preview](https://jehadja.github.io/jwallet/#playground). The online examples use
JavaScript integer arithmetic. To exercise the actual wallet and SQLite, run the [example application](website/) from the Jwallet checkout with Rust 1.99 or later.

```sh
git clone https://github.com/jehadja/jwallet.git
cd jwallet
cargo run --locked --manifest-path website/Cargo.toml
```

Open [the local site](http://127.0.0.1:8741/) and choose
[Playground](http://127.0.0.1:8741/#playground). Try the original wallet example,
change the initial deposit, or refund a purchase. Each run creates a new
in-memory SQLite database in Laravel Rust. The application displays both the
wallet operations and the balance read back from SQL.

## Installation

For a Laravel Rust app beside the `jwallet` directory, merge these entries into
the **application workspace root** `Cargo.toml`. Cargo does not inherit a
dependency’s patch table. The three [reviewed SDK overrides](docs/porting/sdk-compatibility-installation.md)
are required for transaction and cache behavior.

```toml
[dependencies]
jwallet = { path = "../jwallet", version = "=0.0.1" }
laravel-rust = { version = "=0.2.0", default-features = false, features = ["database-sqlite"] }

[patch.crates-io]
laravel-rust = { path = "../jwallet/vendor/laravel-rust-0.2.0" }
laravel-rust-cache = { path = "../jwallet/vendor/laravel-rust-cache-0.2.0" }
laravel-rust-database = { path = "../jwallet/vendor/laravel-rust-database-0.2.0" }
```

Register the provider on the application builder in `src/app.rs`.

```rust
laravel::Application::configure()
    .with_providers(|providers| {
        providers.add(jwallet::JwalletServiceProvider);
    })
```

Apply registered migrations to a disposable database with `cargo run -- migrate`.
The playground uses `jwallet::create_tables()` on a fresh connection for each run.

## Support policy

| Jwallet | Status | Laravel Rust | Rust | SQL features |
| --- | --- | --- | --- | --- |
| 0.0.1 | Testing only | 0.2.0 with overrides | 1.99+ | `sqlite` (default), `postgres`, `mysql` (also MariaDB) |

The optional `redis` feature adds cache support. Keep at least one SQL feature enabled.

### Upgrades

This testing version has no stable upgrade or support schedule. Pin the checkout,
keep your application lockfile, and test migrations and balances on disposable data
when changing versions. The earlier internal Cargo version was `0.1.0`.

## Usage

Implement `WalletOwner` on your user adapter. Keep one `HolderRef` per loaded
model instance and register your model loaders with `PayableModelRegistry`.
The [working models](website/src/models.rs) show the Laravel Rust queries,
ownership hooks, and product implementation. The following excerpts run inside
an application scope with a persisted `user` and a fresh wallet.

```rust
use jwallet::wallet::WalletService;

let wallet = laravel::resolve::<WalletService>().await?;
assert_eq!(wallet.balance(&user).await?, "0");

wallet.deposit(&user, "10", None, true).await?;
assert_eq!(wallet.balance(&user).await?, "10");

wallet.withdraw(&user, "1", None, true).await?;
assert_eq!(wallet.balance(&user).await?, "9");

// Explicitly allow a negative balance in this example.
wallet.force_withdraw(&user, "200", None, true).await?;
assert_eq!(wallet.balance(&user).await?, "-191");
```

### Multiple wallets and eager loading

```rust
use jwallet::records::AttributeValue;

let savings = wallet.create_wallet(&user, vec![
    ("name".into(), AttributeValue::Text("Savings".into())),
]).await?;
let same = wallet.get_wallet_or_fail(&user, "savings").await?;
assert_eq!(savings.uuid(), same.uuid());

wallet.load_default_wallet_relations(&[&user], true).await?;
wallet.load_named_wallet_relations(&user, true).await?;
```

### Transfers and exchange

With a funded sender and a second persisted user, transfer 40 minor units.

```rust
use jwallet::models::WalletTarget;

wallet.transfer(
    WalletTarget::Holder(&user),
    WalletTarget::Holder(&recipient),
    "40",
    None,
).await?;
```

Minor-unit methods reject fractional units by default. Use decimal strings with
the fractional APIs for major units. A sender with 100 and zero credit cannot
transfer 100 plus a fee of 5. Both ordinary and safe transfers check the final
debit. A pending withdrawal does not reserve funds.

For an ordinary transfer between two persisted wallets, save an operation UUID
in your application before the first call. Reuse that UUID and the exact request
after a lost response. Authorize both wallets on every attempt.

```rust
let receipt = wallet.transfer_once(
    &sender_wallet, &recipient_wallet, "40", operation_uuid, None,
).await?;
```

This call owns its transaction. It returns the original transfer on a matching
retry and rejects a changed request. Other calls can post identical metadata
multiple times. For customer batches use `TransferQueryHandler.apply_checked`.
The upstream low-level `TransferQueryHandler.apply` allows overdrafts.

For exchange, `Wallet::exchange` uses the configured `ExchangeConverter`.
The default converter keeps the amount unchanged. Supply your own rates.

### Purchases

Implement `Customer` for the buyer and `Product` for the item. A limited product
can expose a `ProductLimited` stock policy. Here the buyer starts with 100
minor units and the item costs 100.

```rust
use jwallet::payment::PaymentService;
use jwallet::purchase::{PurchaseQuery, PurchaseQueryHandler};

let payments = laravel::resolve::<PaymentService>().await?;
let orders = laravel::resolve::<PurchaseQueryHandler>().await?;
let order = || PurchaseQuery::create(&user, &item, false, None);

payments.pay(&user, &item, false).await?;
assert_eq!(wallet.balance(&user).await?, "0");
assert!(orders.one(order()).await?.is_some());

assert!(payments.refund(&user, &item, false, false).await?);
assert!(orders.one(order()).await?.is_none());
assert_eq!(wallet.balance(&user).await?, "100");
```

### Fractional amounts

For a fresh wallet with two decimal places, 100 minor units represent 1.00.
Pass the fractional amount as text.

```rust
wallet.deposit(&user, "100", None, true).await?;
wallet.deposit_float(&user, "1.37", None, true).await?;
assert_eq!(wallet.balance(&user).await?, "237");
assert_eq!(wallet.balance_float(&user).await?, "2.37");
```

### Events and extensions

Use `WalletCreatedEvent`, `TransactionCreatedEvent` and `BalanceUpdatedEvent`
with Laravel Rust listeners. The [event guide](https://jehadja.github.io/jwallet/#guide/events/customize)
explains how to customize the payloads. The separate PHP
[Swap](https://github.com/bavix/laravel-wallet-swap),
[UUID](https://github.com/bavix/laravel-wallet-uuid) and
[Warm Up](https://github.com/bavix/laravel-wallet-warmup) packages are outside
this port. Built-in UUID lookup and exchange are included.

## Verification and money handling

```sh
cargo test --locked --all-features
cargo test --locked --manifest-path website/Cargo.toml
```

The [December 23 verification](docs/verification.md)
records 288 of 288 original scenarios passing in Rust on SQLite, PostgreSQL,
MySQL and MariaDB. The [SQLite comparison](docs/verification.md)
matched 285 of 288 observed outcomes. Rust retained exact amounts in two
large-number cases. After deposits of 1 and 2 into a wallet soft-deleted
between deposits, PHP reported 3 and stored 1. Rust reported and stored 3.
See the [recorded run summary](docs/development/verification-dec23/summary.json).

**A failed call can follow a committed movement.** If `Error::sql_commit_acknowledged()`
is true, the SDK confirmed SQL commit before the failure. A false value gives no
guarantee of rollback. Reconcile against durable operation records before retrying.
Applications must protect against duplicates and recover ambiguous outcomes.

Keep balance and ledger writes on the same financial connection. Force deletion can
permanently cascade to ledger rows. Ordered locking applies to known wallet pairs.
Lazy receivers, custom casts and expired leases require extra care.
Read [commit integrity](docs/adr/0018-wallet-commit-integrity.md),
[event cleanup](docs/adr/0015-transaction-scoped-event-rollback.md) and
[lock cleanup](docs/adr/0016-explicit-until-release-locks.md) before integration.
A financial review and deployment-specific failure testing remain open.

## Community and contributors

Use [Issues](https://github.com/jehadja/jwallet/issues) for bugs and
[Discussions](https://github.com/jehadja/jwallet/discussions) for questions.
[Contributions](CONTRIBUTING.md) are welcome. Include a failing test with bug
reports where possible. For PHP-specific questions, see the original
[Laravel Wallet documentation](https://bavix.github.io/laravel-wallet/)
and [Bavix community](https://t.me/laravel_wallet).

## License

[MIT](LICENSE) · Original package copyright © 2018 bavix.
See [third-party notices](THIRD_PARTY_NOTICES.md) for attribution and bundled licenses.
