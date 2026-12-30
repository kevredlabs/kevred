use crate::artifact::SignatureArtifact;
use crate::crypto::sign_digest;
use crate::error::{Error, Result};
use crate::keys::LoadedKey;
use crate::registry::{RegistryClient, RegistryOptions, parse_reference};

#[derive(Debug, Clone)]
pub struct SignResult {
    pub image: String,
    pub digest: String,
    pub public_key: String,
    pub artifact_digest: String,
}

#[derive(Debug, Clone)]
pub struct VerifyResult {
    pub image: String,
    pub digest: String,
    pub public_key: String,
    pub signed_at: String,
}

pub async fn sign_image(
    image: &str,
    key: &LoadedKey,
    options: &RegistryOptions,
) -> Result<SignResult> {
    let reference = parse_reference(image)?;
    let client = RegistryClient::new(&reference, options);
    let resolved = client.resolve_image(&reference).await?;
    let signature = sign_digest(&key.keypair, &resolved.digest)?;
    let artifact = SignatureArtifact::new(
        resolved.digest.clone(),
        key.pubkey().to_string(),
        signature.to_string(),
    );
    let artifact_digest = client
        .push_signature(&reference, &resolved, &artifact)
        .await?;

    Ok(SignResult {
        image: image.to_string(),
        digest: resolved.digest,
        public_key: key.pubkey().to_string(),
        artifact_digest,
    })
}

pub async fn verify_image(
    image: &str,
    expected_pubkey: Option<&str>,
    options: &RegistryOptions,
) -> Result<VerifyResult> {
    let reference = parse_reference(image)?;
    let client = RegistryClient::new(&reference, options);
    let resolved = client.resolve_image(&reference).await?;
    let digest = resolved.digest;
    let artifacts = client.pull_signatures(&reference, &digest).await?;
    if artifacts.is_empty() {
        return Err(Error::SignatureNotFound(image.to_string()));
    }

    let mut last_error = None;
    for artifact in artifacts {
        match artifact.verify(&digest, expected_pubkey) {
            Ok(()) => {
                return Ok(VerifyResult {
                    image: image.to_string(),
                    digest,
                    public_key: artifact.public_key,
                    signed_at: artifact.signed_at,
                });
            }
            Err(err) => last_error = Some(err),
        }
    }

    Err(last_error.unwrap_or_else(|| Error::VerificationFailed(image.to_string())))
}
