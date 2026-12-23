# Jwallet site and Laravel Rust playground

Run these commands from the root of the Jwallet checkout with Rust 1.99 or later.

```sh
cargo test --locked --manifest-path website/Cargo.toml
cargo run --locked --manifest-path website/Cargo.toml
```

Open [Jwallet](http://127.0.0.1:8741/), [the guide](http://127.0.0.1:8741/#guide)
or [the playground](http://127.0.0.1:8741/#playground). Press Ctrl+C to stop the server.
Rebuild after changing the embedded HTML, CSS, script, artwork or guide.

This standalone Laravel Rust 0.2.0 application consumes Jwallet 0.0.1 through
a [local dependency](Cargo.toml). It registers the package provider and all
three reviewed SDK overrides. It listens on loopback only. The library itself
adds no HTTP routes. The local server runs the full playground.

## What runs

Each POST creates an independent Laravel application scope with a fresh
in-memory SQLite database, a single database connection, and an in-memory
cache. The application ignores external database settings. It creates the
wallet schema and test records, loads native models, calls Jwallet, and
compares the user's final API balance with the SQL value. Up to four examples
can run concurrently. There is no persistent account or real payment.

```sh
curl -X POST http://127.0.0.1:8741/api/examples/purchase/100
```

| Path after `/api/examples/` | Expected result in minor units |
| --- | --- |
| `wallet/10` | 0 → 10 → 9 → −191 after an explicit forced withdrawal |
| `decimal/100` | 237, formatted as 2.37 |
| `transfer/100` | Sender 60, recipient 40 |
| `purchase/100` | Buyer 100 → 0 → 100, item 0 after refund |
| `decline/100` | Withdrawal of 101 refused, deposit of 100 remains the only ledger entry |

The example's initial deposit accepts 1–36 digits without a leading zero.
The transfer requires at least 40, a purchase at least 100, and the decline
example at most 100. These are demo limits. Values travel as strings.

See the [server configuration](src/app.rs), [routes](src/routes.rs),
[model adapters](src/models.rs), [scenarios](src/examples.rs), and
[HTTP feature tests](tests/site.rs).

## GitHub Pages

The [public guide](https://jehadja.github.io/jwallet/#guide) and local app share
the same HTML, CSS, illustrations and chapter navigation. The hosted playground
uses JavaScript BigInt for five example calculations. It has no database, account
or wallet API. Use the local app above to test the library.

Edit [guide.html](resources/guide.html) to change a chapter. Each article carries
its group, upstream topic and Rust source path. The sidebar, search and page
links follow the article order.

Build with Python 3.11 or later from the repository root.

```sh
python3 website/build_pages.py
python3 -m http.server --bind 127.0.0.1 --directory website/dist 8752
```

Preview at [localhost](http://127.0.0.1:8752/). The Pages source is the root
of the separate `gh-pages` branch. Publish only `index.html`, `site.js`,
`site.css`, `jwallet.svg` and `.nojekyll` from the build output.
