<p align="center">
  <img src="https://assets.kevred.com/logo.png" alt="Kevred" width="240" />
</p>

# Kevred

[![CI](https://github.com/kevredlabs/kevred/actions/workflows/ci.yml/badge.svg)](https://github.com/kevredlabs/kevred/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/kevred.svg)](https://crates.io/crates/kevred)
[![Docs.rs](https://docs.rs/kevred/badge.svg)](https://docs.rs/kevred)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://github.com/kevredlabs/kevred/blob/main/LICENSE)

Kevred is a Solana-native CLI for signing and verifying OCI images.

[Website](https://kevred.com)

The current release can:

- manage Solana keypairs in a local config directory
- sign an image digest with a Solana key
- publish the signature as an OCI artifact attached to the image
- register the digest in the on-chain index
- verify the artifact and the on-chain signer

Paid pulls are out of scope for this CLI.

This release is locked to Solana **devnet**. Testnet and mainnet are rejected.

The on-chain index lives in `onchain/programs/kevred`. Each image digest maps to a PDA that stores the digest, signer, and timestamp. The first writer wins.

## Install

```bash
cargo install kevred
```

From a checkout:

```bash
cargo install --path .
```

## Configuration

Config and keys live in `~/.config/kevred` by default. Override with `--config-dir` or `KEVRED_HOME`.

## Usage

```bash
kevred key generate
kevred key pubkey
solana airdrop 1 <pubkey> --url https://api.devnet.solana.com
kevred sign registry.example/app:1.0
kevred verify registry.example/app:1.0
kevred inspect registry.example/app:1.0
```

`sign` publishes the OCI artifact, then writes the index PDA. Use `register` if the artifact is already published. Fund the Kevred signing key on **devnet**, not the Solana CLI wallet used to deploy the program. You can also use the [Solana devnet faucet](https://faucet.solana.com). If the public airdrop is unavailable, transfer from a funded devnet wallet:

```bash
solana transfer <pubkey> 1 --url https://api.devnet.solana.com --allow-unfunded-recipient
```

`verify` and `inspect` accept `--json` for scripts and CI. They print one JSON object on stdout. Errors go to stderr with exit code 1:

```bash
kevred verify registry.example/app:1.0 --json
```

Run `kevred --help` for the full command list.

## Signature format

Kevred signs this canonical payload as a Solana off-chain message:

```text
kevred:v1 digest:sha256:<hex>
```

The signature is stored in an OCI artifact with:

- `artifactType`: `application/vnd.kevred.signature.v1+json`
- `subject`: the signed image digest
- one JSON layer containing `digest`, `publicKey`, `signature`, and `signedAt`

Discovery uses the OCI referrers API, with the `sha256-<digest>` fallback tag for registries that do not implement it.

## Program

```bash
cd onchain
anchor build
anchor deploy --provider.cluster devnet
```

Program ID: [`CmJqAgVaDAuCRY2PcRQbhB31SWW3sbWWfMpeW5PisngE`](https://explorer.solana.com/address/CmJqAgVaDAuCRY2PcRQbhB31SWW3sbWWfMpeW5PisngE?cluster=devnet)

## Development

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
```

Program tests use LiteSVM. Build the program first, then run the tests:

```bash
cd onchain
anchor build
cargo test --manifest-path programs/kevred/Cargo.toml --locked
```

CI runs the same checks on every push and pull request.

## Contribute

Read [CONTRIBUTING.md](https://github.com/kevredlabs/kevred/blob/main/CONTRIBUTING.md). Report vulnerabilities through the [private security process](https://github.com/kevredlabs/kevred/blob/main/SECURITY.md).

## License

[MIT](https://github.com/kevredlabs/kevred/blob/main/LICENSE)
