<p align="center">
  <img src="https://assets.kevred.com/logo.png" alt="Kevred" width="160" />
</p>

# Kevred

[![CI](https://github.com/kevredlabs/kevred/actions/workflows/ci.yml/badge.svg)](https://github.com/kevredlabs/kevred/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Kevred is a Solana-native CLI for signing and verifying OCI images.

The current release covers the first slice of the product:

- manage Solana keypairs in a local config directory
- sign an image digest with a Solana key
- publish the signature as an OCI artifact attached to the image
- verify that artifact against the image digest

On-chain indexing and paid pulls are out of scope for this CLI.

This release is locked to Solana **devnet**. Testnet and mainnet are rejected.

## Install

```bash
cargo install --path .
```

## Configuration

Keys and config live under the Kevred config directory:

| Source | Path |
| --- | --- |
| `--config-dir` | explicit override |
| `KEVRED_HOME` | environment override |
| `$XDG_CONFIG_HOME/kevred` | when `XDG_CONFIG_HOME` is set |
| `~/.config/kevred` | default |

Layout:

```text
~/.config/kevred/
  config.toml
  keys/
    default.json
```

`config.toml` is created on the first `kevred key generate`, `kevred key import`, `kevred key default`, or `kevred cluster` command:

```toml
default_key = "default"
cluster = "devnet"
rpc_url = "https://api.devnet.solana.com"
```

`cluster` must stay `devnet`. A custom `rpc_url` is allowed only if `getGenesisHash` returns the devnet genesis hash `EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG`. Key files use the Solana CLI JSON format: a 64-byte array with the secret key followed by the public key.

Directories are created with mode `0700`. Key files are written with mode `0600`.

## Commands

```bash
# Keys
kevred key generate
kevred key generate --name publisher
kevred key list
kevred key pubkey
kevred key pubkey --name publisher
kevred key import ~/.config/solana/id.json --name publisher
kevred key default publisher
kevred key path

# Cluster
kevred cluster

# Images
kevred sign registry.example/app:1.0
kevred sign registry.example/app:1.0 --key publisher
kevred sign registry.example/app:1.0 --keypair ./id.json
kevred verify registry.example/app:1.0
kevred verify registry.example/app:1.0 --pubkey <base58>
```

Signing key resolution order:

1. `--keypair <path>`
2. `--key <name>`
3. `default_key` in `config.toml`
4. `keys/default.json`

`sign` and `verify` talk to the registry that hosts the image. Local registries such as `localhost:5001` use HTTP automatically. Pass `--plain-http` for other HTTP registries.

Registry credentials are read from the Docker config when available.

## Cluster

Solana has no numeric chain id. The CLI identifies a cluster by calling `getGenesisHash` on the configured RPC:

| Cluster | Genesis hash |
| --- | --- |
| Devnet | `EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG` |
| Testnet | `4uhcVJyU9pJkvQyS88uRDiswHXSCkY3zQawwpjk2NsNY` |
| Mainnet | `5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d` |

`kevred cluster` prints the lock, queries the RPC, and fails if the hash is not devnet.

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

## Development

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
```

CI runs the same checks on every push and pull request.
