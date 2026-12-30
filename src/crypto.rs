use solana_keypair::Keypair;
use solana_offchain_message::OffchainMessage;
use solana_pubkey::Pubkey;
use solana_signature::Signature;

use crate::error::{Error, Result};

const MESSAGE_PREFIX: &str = "kevred:v1 digest:";

/// Canonical payload signed for an image digest.
pub fn signing_payload(digest: &str) -> Result<String> {
    validate_digest(digest)?;
    Ok(format!("{MESSAGE_PREFIX}{digest}"))
}

pub fn sign_digest(keypair: &Keypair, digest: &str) -> Result<Signature> {
    let payload = signing_payload(digest)?;
    let message = OffchainMessage::new(0, payload.as_bytes())
        .map_err(|err| Error::msg(format!("invalid off-chain message: {err:?}")))?;
    message
        .sign(keypair)
        .map_err(|err| Error::msg(format!("failed to sign digest: {err:?}")))
}

pub fn verify_digest(pubkey: &Pubkey, signature: &Signature, digest: &str) -> Result<bool> {
    let payload = signing_payload(digest)?;
    let message = OffchainMessage::new(0, payload.as_bytes())
        .map_err(|err| Error::msg(format!("invalid off-chain message: {err:?}")))?;
    message
        .verify(pubkey, signature)
        .map_err(|err| Error::msg(format!("failed to verify digest: {err:?}")))
}

pub fn parse_pubkey(value: &str) -> Result<Pubkey> {
    value
        .parse()
        .map_err(|_| Error::msg(format!("invalid Solana public key '{value}'")))
}

pub fn parse_signature(value: &str) -> Result<Signature> {
    value
        .parse()
        .map_err(|_| Error::msg(format!("invalid Solana signature '{value}'")))
}

pub fn validate_digest(digest: &str) -> Result<()> {
    let Some(hex) = digest.strip_prefix("sha256:") else {
        return Err(Error::msg(format!(
            "unsupported digest '{digest}': expected sha256:<hex>"
        )));
    };
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::msg(format!("invalid sha256 digest '{digest}'")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use solana_keypair::Signer;

    #[test]
    fn signs_and_verifies_digest() {
        let keypair = Keypair::new();
        let digest = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let signature = sign_digest(&keypair, digest).unwrap();
        assert!(verify_digest(&keypair.pubkey(), &signature, digest).unwrap());
    }

    #[test]
    fn rejects_tampered_digest() {
        let keypair = Keypair::new();
        let digest = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let other = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let signature = sign_digest(&keypair, digest).unwrap();
        assert!(!verify_digest(&keypair.pubkey(), &signature, other).unwrap());
    }
}
