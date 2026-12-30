use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::crypto::{parse_pubkey, parse_signature, validate_digest, verify_digest};
use crate::error::{Error, Result};

pub const ARTIFACT_TYPE: &str = "application/vnd.kevred.signature.v1+json";
pub const EMPTY_CONFIG_MEDIA_TYPE: &str = "application/vnd.oci.empty.v1+json";
pub const MANIFEST_MEDIA_TYPE: &str = "application/vnd.oci.image.manifest.v1+json";
pub const SCHEMA_VERSION: u32 = 1;

/// Signature payload stored as the OCI artifact layer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SignatureArtifact {
    pub schema_version: u32,
    pub digest: String,
    pub public_key: String,
    pub signature: String,
    pub signed_at: String,
}

impl SignatureArtifact {
    pub fn new(digest: String, public_key: String, signature: String) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            digest,
            public_key,
            signature,
            signed_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec_pretty(self)?)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let artifact: Self = serde_json::from_slice(bytes)?;
        artifact.validate()?;
        Ok(artifact)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(Error::msg(format!(
                "unsupported signature schema version {}",
                self.schema_version
            )));
        }
        validate_digest(&self.digest)?;
        parse_pubkey(&self.public_key)?;
        parse_signature(&self.signature)?;
        Ok(())
    }

    pub fn verify(&self, image_digest: &str, expected_pubkey: Option<&str>) -> Result<()> {
        self.validate()?;
        if self.digest != image_digest {
            return Err(Error::DigestMismatch {
                artifact: self.digest.clone(),
                image: image_digest.to_string(),
            });
        }
        if let Some(expected) = expected_pubkey
            && self.public_key != expected
        {
            return Err(Error::VerificationFailed(format!(
                "signature public key {} does not match --pubkey {expected}",
                self.public_key
            )));
        }

        let pubkey = parse_pubkey(&self.public_key)?;
        let signature = parse_signature(&self.signature)?;
        if verify_digest(&pubkey, &signature, image_digest)? {
            Ok(())
        } else {
            Err(Error::VerificationFailed(image_digest.to_string()))
        }
    }
}

pub fn sha256_digest(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

pub fn empty_config_bytes() -> &'static [u8] {
    b"{}"
}
