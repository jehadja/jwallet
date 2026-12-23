# Source attribution and license notices

Jwallet derives its wallet contracts and primary tests from bavix/laravel-wallet,
pinned at `8d1b74ba3d24e98821fe4391633b7d910a91159a`. Preserve its copyright and
[MIT license](LICENSE) with derived portions.

The exact-decimal grammar, validation ordering and error escaping in
`src/math/text_decimal.rs` are adapted from Brick Math 1.0.0, copyright
2013-present Benjamin Morel. Its complete [MIT notice](licenses/brick-math-MIT.txt)
is retained byte-for-byte from the locked reference dependency. Its pinned source
revision is `2effe05d2177c451b86c6a073196a4034c02f211` in [brick/math](https://github.com/brick/math).

The vendored Laravel Rust database, cache and facade 0.2.0 sources retain
Laravel Holdings Inc.'s complete MIT notices. The exact original archives and
reviewed compatibility source bundles are retained under `vendor/archives/`.
Database transaction changes are recorded in
[the database manifest](docs/architecture/framework-patches.json); native cache
lifetime/result changes are recorded in
[the cache manifests](docs/architecture/cache-framework-patches.json). The
[distribution manifest](docs/architecture/sdk-distribution.json) binds every
bundled source member and retained original archive.

Keep these notices with distributions containing the derived code. Rust dependency
and vendored-skill licenses have their own inventories; this source-attribution
notice is not a completed dependency or release-package license audit.
