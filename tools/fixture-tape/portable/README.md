# Portable reference fixtures

These files let the Rust fixture reader run without a separate PHP checkout.
The upstream test sources under [upstream](upstream/) come from
[bavix/laravel-wallet](https://github.com/bavix/laravel-wallet/tree/8d1b74ba3d24e98821fe4391633b7d910a91159a)
and retain the [MIT license](upstream/LICENSE).

The export checked the source digests before copying. Case paths now point to
the bundled test sources. Local filesystem prefixes were removed from report
and receipt metadata and the corresponding catalog digests were updated.
Captured wallet observations and assertion values are unchanged.

Run `cargo test --locked --all-features` from the repository root to exercise
the reader and Rust tests. These stored fixtures cover a subset of the reference
suite. See [verification](../../../docs/verification.md) for the distinction
between replay, native tests and the separate PHP comparison.
