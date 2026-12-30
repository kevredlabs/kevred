# Contribute to Kevred

Small, focused pull requests are welcome. For a large change, open an issue first so the scope is clear.

## Prepare a change

1. Fork the repository and create a branch for one change.
2. Explain the problem and the expected result. Include a small reproduction for a bug.
3. Add a regression test when behavior changes.
4. Open a pull request with the result, the checks you ran, and any CLI or format impact.

Keep credentials, private keys, and registry tokens out of commits, issues, and pull requests.

## Local checks

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
```

The on-chain program lives in `onchain/`. Build it with Anchor 1.2.2, then run the LiteSVM tests:

```bash
cd onchain
anchor build
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --manifest-path programs/kevred/Cargo.toml --locked
```

Read the [code of conduct](CODE_OF_CONDUCT.md). Report security issues through the [private reporting process](SECURITY.md).
