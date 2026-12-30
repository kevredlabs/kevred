use std::collections::BTreeMap;

use containerregistry_server::{Registry, TestRegistry};
use kevred::keys::{self, resolve_signing_key};
use kevred::paths::Paths;
use kevred::registry::RegistryOptions;
use kevred::sign::{sign_image, verify_image};
use oci_client::client::{Client, ClientConfig, ClientProtocol};
use oci_client::manifest::{OciDescriptor, OciImageManifest};
use oci_client::secrets::RegistryAuth;
use oci_client::{Reference, RegistryOperation};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

#[tokio::test]
async fn sign_and_verify_round_trip() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/app:1.0", registry.host());
    push_minimal_image(&image).await;

    let home = TempDir::new().unwrap();
    let paths = Paths::resolve(Some(home.path())).unwrap();
    keys::generate(&paths, "default", false).unwrap();
    let key = resolve_signing_key(&paths, None, None).unwrap();
    let options = RegistryOptions { plain_http: true };

    let signed = sign_image(&image, &key, &options).await.unwrap();
    assert_eq!(signed.public_key, key.pubkey().to_string());

    let verified = verify_image(&image, Some(&signed.public_key), &options)
        .await
        .unwrap();
    assert_eq!(verified.digest, signed.digest);
    assert_eq!(verified.public_key, signed.public_key);
}

#[tokio::test]
async fn verify_fails_without_signature() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/unsigned:1.0", registry.host());
    push_minimal_image(&image).await;

    let options = RegistryOptions { plain_http: true };
    let err = verify_image(&image, None, &options).await.unwrap_err();
    assert!(err.to_string().contains("no Kevred signature found"));
}

#[tokio::test]
async fn sign_and_verify_with_referrers_fallback() {
    let registry = Registry::builder()
        .referrers(false)
        .log_requests(false)
        .build()
        .unwrap();
    let registry = TestRegistry::spawn_with(registry).await.unwrap();
    let image = format!("{}/demo/fallback:1.0", registry.host());
    push_minimal_image(&image).await;

    let home = TempDir::new().unwrap();
    let paths = Paths::resolve(Some(home.path())).unwrap();
    keys::generate(&paths, "default", false).unwrap();
    let key = resolve_signing_key(&paths, None, None).unwrap();
    let options = RegistryOptions { plain_http: true };

    sign_image(&image, &key, &options).await.unwrap();
    verify_image(&image, None, &options).await.unwrap();
}

async fn push_minimal_image(image: &str) {
    let reference: Reference = image.parse().unwrap();
    let client = Client::new(ClientConfig {
        protocol: ClientProtocol::Http,
        ..Default::default()
    });
    let auth = RegistryAuth::Anonymous;
    client
        .auth(&reference, &auth, RegistryOperation::Push)
        .await
        .unwrap();

    let config =
        br#"{"architecture":"amd64","os":"linux","rootfs":{"type":"layers","diff_ids":[]}}"#;
    let layer = b"kevred-test-layer";
    let config_digest = sha256(config);
    let layer_digest = sha256(layer);

    client
        .push_blob(&reference, config.to_vec(), &config_digest)
        .await
        .unwrap();
    client
        .push_blob(&reference, layer.to_vec(), &layer_digest)
        .await
        .unwrap();

    let manifest = OciImageManifest {
        schema_version: 2,
        media_type: Some("application/vnd.oci.image.manifest.v1+json".into()),
        artifact_type: None,
        config: OciDescriptor {
            media_type: "application/vnd.oci.image.config.v1+json".into(),
            digest: config_digest,
            size: config.len() as i64,
            urls: None,
            annotations: None,
            artifact_type: None,
        },
        layers: vec![OciDescriptor {
            media_type: "application/vnd.oci.image.layer.v1.tar".into(),
            digest: layer_digest,
            size: layer.len() as i64,
            urls: None,
            annotations: None,
            artifact_type: None,
        }],
        subject: None,
        annotations: Some(BTreeMap::new()),
    };

    client
        .push_manifest(&reference, &manifest.into())
        .await
        .unwrap();
}

fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}
