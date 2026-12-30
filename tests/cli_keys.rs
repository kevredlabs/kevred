use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn kevred(home: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("kevred").unwrap();
    cmd.env("KEVRED_HOME", home.path());
    cmd.env_remove("XDG_CONFIG_HOME");
    cmd
}

#[test]
fn generate_list_and_pubkey() {
    let home = TempDir::new().unwrap();

    kevred(&home)
        .args(["key", "generate"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Generated key 'default'"));

    kevred(&home)
        .args(["key", "generate", "--name", "publisher"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Generated key 'publisher'"));

    kevred(&home)
        .args(["key", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("default"))
        .stdout(predicate::str::contains("publisher"))
        .stdout(predicate::str::contains("(default)"));

    let pubkey = kevred(&home)
        .args(["key", "pubkey"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert!(!pubkey.is_empty());

    kevred(&home)
        .args(["key", "default", "publisher"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Default key: publisher"));
}

#[test]
fn generate_refuses_overwrite_without_force() {
    let home = TempDir::new().unwrap();
    kevred(&home).args(["key", "generate"]).assert().success();
    kevred(&home)
        .args(["key", "generate"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("already exists"));
}

#[test]
fn import_solana_keypair() {
    let home = TempDir::new().unwrap();
    let source_home = TempDir::new().unwrap();

    kevred(&source_home)
        .args(["key", "generate", "--name", "source"])
        .assert()
        .success();

    let source = source_home.path().join("keys").join("source.json");
    kevred(&home)
        .args([
            "key",
            "import",
            source.to_str().unwrap(),
            "--name",
            "imported",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Imported key 'imported'"));
}

#[test]
fn path_prints_config_dir() {
    let home = TempDir::new().unwrap();
    kevred(&home)
        .args(["key", "path"])
        .assert()
        .success()
        .stdout(predicate::str::contains(home.path().to_str().unwrap()));
}
