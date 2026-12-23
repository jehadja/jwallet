# Contributing to Jwallet

Jwallet 0.0.1 is a testing release. Use fictional users and disposable databases.
Remove private metadata and credentials from examples, screenshots and logs.

## Report a problem

Include the Rust and Laravel Rust versions, database and cache drivers, a
minimal reproduction, and the expected and observed balances or errors.
For a difference from PHP, identify the corresponding upstream case and any
effect on the persisted transactions, transfers or events. Report issues
specific to the port to the Jwallet maintainer. Keep sensitive findings private.

## Submit a change

1. Read the [verification notes](docs/verification.md). Preserve the pinned
   [PHP reference](docs/porting/upstream.json), its attribution and the reviewed SDK sources.
2. Reproduce the defect with a failing test before making a wallet change.
   Preserve each reference case and its assertions, including expected failures,
   transaction ordering and persisted effects. Document any differences.
3. For the [website](website/README.md), test the real Laravel Rust endpoints.
   Check narrow layouts, keyboard navigation, and both themes.
4. Describe what you changed and list the checks you ran, including any remaining gaps.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
cargo fmt --manifest-path website/Cargo.toml -- --check
cargo clippy --locked --manifest-path website/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path website/Cargo.toml
```
