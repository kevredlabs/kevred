use chrono::{TimeZone, Utc};
use serde::Serialize;

use crate::artifact::SignatureArtifact;
use crate::chain::ChainClient;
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
    pub record: String,
    pub transaction: Option<String>,
    pub already_registered: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResult {
    pub image: String,
    pub digest: String,
    pub public_key: String,
    pub signed_at: String,
    pub record: String,
    pub indexed_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub image: String,
    pub digest: String,
    pub record: String,
    pub signer: String,
    pub signed_at: String,
}

#[derive(Debug, Clone)]
pub struct RegisterResult {
    pub image: String,
    pub digest: String,
    pub public_key: String,
    pub record: String,
    pub transaction: Option<String>,
    pub already_registered: bool,
}

pub async fn sign_image(
    image: &str,
    key: &LoadedKey,
    options: &RegistryOptions,
    rpc_url: &str,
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

    let chain = ChainClient::connect(rpc_url).await?;
    let registered = chain
        .register(&key.keypair, &resolved.digest)
        .await
        .map_err(|err| {
            Error::msg(format!(
                "signature artifact {artifact_digest} was published, but on-chain registration failed: {err}"
            ))
        })?;

    Ok(SignResult {
        image: image.to_string(),
        digest: resolved.digest,
        public_key: key.pubkey().to_string(),
        artifact_digest,
        record: registered.address.to_string(),
        transaction: registered.signature,
        already_registered: registered.already_registered,
    })
}

pub async fn verify_image(
    image: &str,
    expected_pubkey: Option<&str>,
    options: &RegistryOptions,
    rpc_url: &str,
) -> Result<VerifyResult> {
    let reference = parse_reference(image)?;
    let client = RegistryClient::new(&reference, options);
    let resolved = client.resolve_image(&reference).await?;
    let digest = resolved.digest;
    let artifacts = client.pull_signatures(&reference, &digest).await?;
    if artifacts.is_empty() {
        return Err(Error::SignatureNotFound(image.to_string()));
    }

    let mut verified = Vec::new();
    let mut last_error = None;
    for artifact in artifacts {
        match artifact.verify(&digest, expected_pubkey) {
            Ok(()) => verified.push(artifact),
            Err(err) => last_error = Some(err),
        }
    }
    if verified.is_empty() {
        return Err(last_error.unwrap_or_else(|| Error::VerificationFailed(image.to_string())));
    }

    let chain = ChainClient::connect(rpc_url).await?;
    let (record_address, record) = chain.require_record(&digest).await?;
    let artifact = verified
        .into_iter()
        .find(|artifact| artifact.public_key == record.signer.to_string())
        .ok_or_else(|| Error::IndexMismatch {
            onchain: record.signer.to_string(),
            artifact: expected_pubkey.unwrap_or("verified artifact").to_string(),
        })?;

    Ok(VerifyResult {
        image: image.to_string(),
        digest,
        public_key: artifact.public_key,
        signed_at: artifact.signed_at,
        record: record_address.to_string(),
        indexed_at: format_timestamp(record.signed_at),
    })
}

pub async fn inspect_image(
    image: &str,
    options: &RegistryOptions,
    rpc_url: &str,
) -> Result<InspectResult> {
    let reference = parse_reference(image)?;
    let client = RegistryClient::new(&reference, options);
    let resolved = client.resolve_image(&reference).await?;
    let chain = ChainClient::connect(rpc_url).await?;
    let (record_address, record) = chain.require_record(&resolved.digest).await?;
    Ok(InspectResult {
        image: image.to_string(),
        digest: resolved.digest,
        record: record_address.to_string(),
        signer: record.signer.to_string(),
        signed_at: format_timestamp(record.signed_at),
    })
}

pub async fn register_image(
    image: &str,
    key: &LoadedKey,
    options: &RegistryOptions,
    rpc_url: &str,
) -> Result<RegisterResult> {
    let reference = parse_reference(image)?;
    let client = RegistryClient::new(&reference, options);
    let resolved = client.resolve_image(&reference).await?;
    let artifacts = client.pull_signatures(&reference, &resolved.digest).await?;
    if artifacts.is_empty() {
        return Err(Error::SignatureNotFound(image.to_string()));
    }

    let expected = key.pubkey().to_string();
    let mut matched = false;
    let mut last_error = None;
    for artifact in artifacts {
        match artifact.verify(&resolved.digest, Some(&expected)) {
            Ok(()) => {
                matched = true;
                break;
            }
            Err(err) => last_error = Some(err),
        }
    }
    if !matched {
        return Err(last_error.unwrap_or_else(|| Error::VerificationFailed(image.to_string())));
    }

    let chain = ChainClient::connect(rpc_url).await?;
    let registered = chain.register(&key.keypair, &resolved.digest).await?;
    Ok(RegisterResult {
        image: image.to_string(),
        digest: resolved.digest,
        public_key: expected,
        record: registered.address.to_string(),
        transaction: registered.signature,
        already_registered: registered.already_registered,
    })
}

pub fn format_timestamp(timestamp: i64) -> String {
    Utc.timestamp_opt(timestamp, 0)
        .single()
        .map(|value| value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_else(|| timestamp.to_string())
}
