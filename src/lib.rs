//! Sign and verify OCI image digests with Solana keys.
//!
//! The `kevred` binary uses this library to manage local keys, publish
//! signature artifacts, and read the on-chain digest index.

pub mod artifact;
pub mod chain;
pub mod cluster;
pub mod config;
pub mod crypto;
pub mod error;
pub mod fsutil;
pub mod keys;
pub mod paths;
pub mod program;
pub mod registry;
pub mod sign;

pub use error::{Error, Result};
