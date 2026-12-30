use containerregistry_server::{Registry, TestRegistry};
use kevred::keys::{self, resolve_signing_key};
use kevred::paths::Paths;
use kevred::registry::RegistryOptions;
use kevred::sign::{inspect_image, register_image, sign_image, verify_image};
use tempfile::TempDir;

mod common;

#[tokio::test]
async fn sign_and_verify_round_trip() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/app:1.0", registry.host());
    common::push_minimal_image(&image).await;

    let home = TempDir::new().unwrap();
    let rpc_url = common::spawn_devnet_rpc().await;
    common::write_config(home.path(), &rpc_url);
    let paths = Paths::resolve(Some(home.path())).unwrap();
    keys::generate(&paths, "default", false).unwrap();
    common::write_config(home.path(), &rpc_url);
    let key = resolve_signing_key(&paths, None, None).unwrap();
    let options = RegistryOptions { plain_http: true };

    let signed = sign_image(&image, &key, &options, &rpc_url).await.unwrap();
    assert_eq!(signed.public_key, key.pubkey().to_string());
    assert!(!signed.already_registered);

    let verified = verify_image(&image, Some(&signed.public_key), &options, &rpc_url)
        .await
        .unwrap();
    assert_eq!(verified.digest, signed.digest);
    assert_eq!(verified.public_key, signed.public_key);
    assert_eq!(verified.record, signed.record);

    let inspected = inspect_image(&image, &options, &rpc_url).await.unwrap();
    assert_eq!(inspected.digest, signed.digest);
    assert_eq!(inspected.signer, signed.public_key);
}

#[tokio::test]
async fn verify_fails_without_signature() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/unsigned:1.0", registry.host());
    common::push_minimal_image(&image).await;

    let rpc_url = common::spawn_devnet_rpc().await;
    let options = RegistryOptions { plain_http: true };
    let err = verify_image(&image, None, &options, &rpc_url)
        .await
        .unwrap_err();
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
    common::push_minimal_image(&image).await;

    let home = TempDir::new().unwrap();
    let rpc_url = common::spawn_devnet_rpc().await;
    common::write_config(home.path(), &rpc_url);
    let paths = Paths::resolve(Some(home.path())).unwrap();
    keys::generate(&paths, "default", false).unwrap();
    common::write_config(home.path(), &rpc_url);
    let key = resolve_signing_key(&paths, None, None).unwrap();
    let options = RegistryOptions { plain_http: true };

    sign_image(&image, &key, &options, &rpc_url).await.unwrap();
    verify_image(&image, None, &options, &rpc_url)
        .await
        .unwrap();
}

#[tokio::test]
async fn resigning_the_same_digest_is_idempotent() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/again:1.0", registry.host());
    common::push_minimal_image(&image).await;

    let home = TempDir::new().unwrap();
    let rpc_url = common::spawn_devnet_rpc().await;
    common::write_config(home.path(), &rpc_url);
    let paths = Paths::resolve(Some(home.path())).unwrap();
    keys::generate(&paths, "default", false).unwrap();
    common::write_config(home.path(), &rpc_url);
    let key = resolve_signing_key(&paths, None, None).unwrap();
    let options = RegistryOptions { plain_http: true };

    sign_image(&image, &key, &options, &rpc_url).await.unwrap();
    let again = register_image(&image, &key, &options, &rpc_url)
        .await
        .unwrap();
    assert!(again.already_registered);
}

#[tokio::test]
async fn inspect_fails_when_digest_is_not_registered() {
    let registry = TestRegistry::spawn().await.unwrap();
    let image = format!("{}/demo/missing:1.0", registry.host());
    common::push_minimal_image(&image).await;

    let rpc_url = common::spawn_devnet_rpc().await;
    let options = RegistryOptions { plain_http: true };
    let err = inspect_image(&image, &options, &rpc_url).await.unwrap_err();
    assert!(err.to_string().contains("no on-chain index entry found"));
}
