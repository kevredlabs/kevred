use std::collections::BTreeMap;

use docker_credential::DockerCredential;
use oci_client::client::{Client, ClientConfig, ClientProtocol};
use oci_client::manifest::{
    ImageIndexEntry, OciDescriptor, OciImageIndex, OciImageManifest, OciManifest,
};
use oci_client::secrets::RegistryAuth;
use oci_client::{Reference, RegistryOperation};

use crate::artifact::{
    ARTIFACT_TYPE, EMPTY_CONFIG_MEDIA_TYPE, MANIFEST_MEDIA_TYPE, SignatureArtifact,
    empty_config_bytes, sha256_digest,
};
use crate::error::{Error, Result};

const INDEX_MEDIA_TYPE: &str = "application/vnd.oci.image.index.v1+json";
const MANIFEST_ACCEPT: &[&str] = &[
    MANIFEST_MEDIA_TYPE,
    INDEX_MEDIA_TYPE,
    "application/vnd.docker.distribution.manifest.v2+json",
    "application/vnd.docker.distribution.manifest.list.v2+json",
];

/// Image manifest identity used as the signature subject.
#[derive(Debug, Clone)]
pub struct ResolvedImage {
    pub digest: String,
    pub media_type: String,
    pub size: i64,
}

/// Options that control how the CLI talks to a registry.
#[derive(Debug, Clone, Default)]
pub struct RegistryOptions {
    pub plain_http: bool,
}

pub struct RegistryClient {
    client: Client,
}

impl RegistryClient {
    pub fn new(reference: &Reference, options: &RegistryOptions) -> Self {
        let registry = reference.resolve_registry().to_string();
        let protocol = if options.plain_http || is_local_registry(&registry) {
            ClientProtocol::HttpsExcept(vec![registry])
        } else {
            ClientProtocol::Https
        };

        Self {
            client: Client::new(ClientConfig {
                protocol,
                ..Default::default()
            }),
        }
    }

    pub async fn resolve_image(&self, reference: &Reference) -> Result<ResolvedImage> {
        let auth = registry_auth(reference);
        self.client
            .auth(reference, &auth, RegistryOperation::Pull)
            .await?;

        let digest = if let Some(digest) = reference.digest() {
            digest.to_string()
        } else {
            self.client.fetch_manifest_digest(reference, &auth).await?
        };

        let digest_ref = reference.clone_with_digest(digest.clone());
        let (bytes, pulled_digest) = self
            .client
            .pull_manifest_raw(&digest_ref, &auth, MANIFEST_ACCEPT)
            .await?;
        if pulled_digest != digest {
            return Err(Error::msg(format!(
                "registry returned digest {pulled_digest} for {digest}"
            )));
        }

        Ok(ResolvedImage {
            digest,
            media_type: manifest_media_type(&bytes),
            size: bytes.len() as i64,
        })
    }

    pub async fn push_signature(
        &self,
        image: &Reference,
        subject: &ResolvedImage,
        artifact: &SignatureArtifact,
    ) -> Result<String> {
        let auth = registry_auth(image);
        self.client
            .auth(image, &auth, RegistryOperation::Push)
            .await?;

        let payload = artifact.to_bytes()?;
        let payload_digest = sha256_digest(&payload);
        self.client
            .push_blob(image, payload.clone(), &payload_digest)
            .await?;

        let empty = empty_config_bytes();
        let empty_digest = sha256_digest(empty);
        self.client
            .push_blob(image, empty.to_vec(), &empty_digest)
            .await?;

        let manifest = signature_manifest(
            subject,
            &payload_digest,
            payload.len() as i64,
            &empty_digest,
        );
        let manifest_bytes = serde_json::to_vec(&manifest)?;
        let manifest_digest = sha256_digest(&manifest_bytes);
        let artifact_ref = image.clone_with_digest(manifest_digest.clone());
        self.client
            .push_manifest_raw(
                &artifact_ref,
                manifest_bytes,
                MANIFEST_MEDIA_TYPE
                    .parse()
                    .map_err(|err| Error::msg(format!("invalid manifest media type: {err}")))?,
            )
            .await?;

        self.update_referrers_fallback(
            image,
            &subject.digest,
            &manifest_digest,
            manifest_bytes_len(&manifest)?,
        )
        .await?;

        Ok(manifest_digest)
    }

    pub async fn pull_signatures(
        &self,
        image: &Reference,
        image_digest: &str,
    ) -> Result<Vec<SignatureArtifact>> {
        let auth = registry_auth(image);
        self.client
            .auth(image, &auth, RegistryOperation::Pull)
            .await?;

        let digest_ref = image.clone_with_digest(image_digest.to_string());
        let referrers = self
            .client
            .pull_referrers(&digest_ref, Some(ARTIFACT_TYPE))
            .await?;

        let mut artifacts = Vec::new();
        for entry in referrers.manifests {
            if entry
                .artifact_type
                .as_deref()
                .is_some_and(|kind| kind != ARTIFACT_TYPE)
            {
                continue;
            }
            if let Some(artifact) = self.pull_signature_artifact(image, &entry.digest).await? {
                artifacts.push(artifact);
            }
        }
        Ok(artifacts)
    }

    async fn pull_signature_artifact(
        &self,
        image: &Reference,
        manifest_digest: &str,
    ) -> Result<Option<SignatureArtifact>> {
        let artifact_ref = image.clone_with_digest(manifest_digest.to_string());
        let auth = registry_auth(image);
        let (manifest, _) = self.client.pull_manifest(&artifact_ref, &auth).await?;
        let OciManifest::Image(manifest) = manifest else {
            return Ok(None);
        };

        if manifest.artifact_type.as_deref() != Some(ARTIFACT_TYPE)
            && manifest
                .layers
                .first()
                .is_none_or(|layer| layer.media_type != ARTIFACT_TYPE)
        {
            return Ok(None);
        }

        let Some(layer) = manifest
            .layers
            .iter()
            .find(|layer| layer.media_type == ARTIFACT_TYPE)
            .or_else(|| manifest.layers.first())
        else {
            return Ok(None);
        };

        let mut bytes = Vec::new();
        self.client
            .pull_blob(&artifact_ref, layer, &mut bytes)
            .await?;
        Ok(Some(SignatureArtifact::from_bytes(&bytes)?))
    }

    async fn update_referrers_fallback(
        &self,
        image: &Reference,
        image_digest: &str,
        artifact_digest: &str,
        artifact_size: i64,
    ) -> Result<()> {
        let fallback_tag = image_digest.replace(':', "-");
        let fallback_ref = Reference::with_tag(
            image.registry().to_string(),
            image.repository().to_string(),
            fallback_tag,
        );
        let auth = registry_auth(image);

        let mut index = match self.client.pull_manifest(&fallback_ref, &auth).await {
            Ok((OciManifest::ImageIndex(index), _)) => index,
            _ => OciImageIndex {
                schema_version: 2,
                media_type: Some(INDEX_MEDIA_TYPE.to_string()),
                manifests: Vec::new(),
                artifact_type: None,
                annotations: None,
            },
        };

        if index
            .manifests
            .iter()
            .any(|entry| entry.digest == artifact_digest)
        {
            return Ok(());
        }

        index.manifests.push(ImageIndexEntry {
            media_type: MANIFEST_MEDIA_TYPE.to_string(),
            digest: artifact_digest.to_string(),
            size: artifact_size,
            platform: None,
            annotations: None,
            artifact_type: Some(ARTIFACT_TYPE.to_string()),
        });

        self.client
            .push_manifest_list(&fallback_ref, &auth, index)
            .await?;
        Ok(())
    }
}

pub fn parse_reference(reference: &str) -> Result<Reference> {
    reference.parse().map_err(|source| Error::InvalidReference {
        reference: reference.to_string(),
        source,
    })
}

fn signature_manifest(
    subject: &ResolvedImage,
    payload_digest: &str,
    payload_size: i64,
    empty_digest: &str,
) -> OciImageManifest {
    OciImageManifest {
        schema_version: 2,
        media_type: Some(MANIFEST_MEDIA_TYPE.to_string()),
        artifact_type: Some(ARTIFACT_TYPE.to_string()),
        config: OciDescriptor {
            media_type: EMPTY_CONFIG_MEDIA_TYPE.to_string(),
            digest: empty_digest.to_string(),
            size: empty_config_bytes().len() as i64,
            urls: None,
            annotations: None,
            artifact_type: None,
        },
        layers: vec![OciDescriptor {
            media_type: ARTIFACT_TYPE.to_string(),
            digest: payload_digest.to_string(),
            size: payload_size,
            urls: None,
            annotations: Some(BTreeMap::from([(
                "org.opencontainers.image.title".to_string(),
                "kevred-signature.json".to_string(),
            )])),
            artifact_type: None,
        }],
        subject: Some(OciDescriptor {
            media_type: subject.media_type.clone(),
            digest: subject.digest.clone(),
            size: subject.size,
            urls: None,
            annotations: None,
            artifact_type: None,
        }),
        annotations: None,
    }
}

fn manifest_media_type(bytes: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|value| {
            value
                .get("mediaType")
                .and_then(|media_type| media_type.as_str())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| MANIFEST_MEDIA_TYPE.to_string())
}

fn manifest_bytes_len(manifest: &OciImageManifest) -> Result<i64> {
    Ok(serde_json::to_vec(manifest)?.len() as i64)
}

fn registry_auth(reference: &Reference) -> RegistryAuth {
    let registry = reference.resolve_registry();
    let mut servers = vec![
        registry.to_string(),
        format!("https://{registry}"),
        format!("http://{registry}"),
    ];
    if matches!(
        registry,
        "index.docker.io" | "docker.io" | "registry-1.docker.io"
    ) {
        servers.insert(0, "https://index.docker.io/v1/".to_string());
        servers.insert(1, "docker.io".to_string());
    }
    for server in servers {
        match docker_credential::get_credential(&server) {
            Ok(DockerCredential::UsernamePassword(username, password)) => {
                return RegistryAuth::Basic(username, password);
            }
            Ok(DockerCredential::IdentityToken(token)) => {
                return RegistryAuth::Bearer(token);
            }
            Err(_) => continue,
        }
    }
    RegistryAuth::Anonymous
}

fn is_local_registry(registry: &str) -> bool {
    let host = registry.split(':').next().unwrap_or(registry);
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}
