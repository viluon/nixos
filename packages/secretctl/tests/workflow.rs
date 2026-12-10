use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};

struct Fixture {
    temporary: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let fixture = Self {
            temporary: tempdir().unwrap(),
        };
        fs::create_dir_all(fixture.path("repo/secrets")).unwrap();
        fs::create_dir_all(fixture.path("home")).unwrap();
        fs::write(fixture.repo("recipients.json"), "{\"devices\": {}}").unwrap();
        fixture
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.temporary.path().join(relative)
    }

    fn repo(&self, relative: &str) -> PathBuf {
        self.path("repo/secrets").join(relative)
    }

    fn key(&self, device: &str) -> PathBuf {
        let key = self.path(device);
        run(self
            .command("ssh-keygen", None)
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&key)
            .stdin(Stdio::null()));
        run(self
            .command("ssh-to-age", None)
            .args(["-private-key", "-i"])
            .arg(&key)
            .arg("-o")
            .arg(key.with_extension("age")));
        key
    }

    fn command(&self, program: &str, key: Option<&Path>) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.path("repo"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.path("home"))
            .env("TMPDIR", self.temporary.path());
        if let Some(key) = key {
            command.env("SOPS_AGE_KEY_FILE", key.with_extension("age"));
        }
        command
    }

    fn secretctl(&self, key: Option<&Path>, args: &[&str]) -> Command {
        let mut command = self.command(env!("CARGO_BIN_EXE_secretctl"), key);
        command.args(args);
        command
    }

    fn onboard(&self, by: Option<&Path>, device: &Path, scopes: &[&str]) -> Command {
        let name = device.file_name().unwrap().to_str().unwrap();
        let mut command = self.secretctl(by, &["onboard", name]);
        command.arg(device.with_extension("pub")).args(scopes);
        command
    }

    fn add(&self, scope: &str, name: &str, value: &str) {
        let input = self.path("input");
        fs::write(&input, value).unwrap();
        run(self
            .secretctl(None, &["add", scope, name])
            .stdin(fs::File::open(input).unwrap()));
    }

    fn decrypt(&self, secret: &str, key: &Path) -> Command {
        let mut command = self.command("sops", Some(key));
        command
            .arg("decrypt")
            .arg(self.repo(&format!("{secret}.bin")));
        command
    }

    fn edit(&self, key: &Path, contents: &str) -> Command {
        let editor = self.path("editor");
        fs::write(
            &editor,
            format!("#!/bin/sh\nprintf '{contents}' > \"$1\"\n"),
        )
        .unwrap();
        fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
        let mut command = self.secretctl(Some(key), &["edit", "shared", "example"]);
        command.env("SOPS_EDITOR", editor);
        command
    }

    fn snapshot(&self, files: &[&str]) -> Vec<Option<Vec<u8>>> {
        files
            .iter()
            .map(|file| fs::read(self.repo(file)).ok())
            .collect()
    }
}

fn run(command: &mut Command) -> Output {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn fails(command: &mut Command) {
    assert!(!command.output().unwrap().status.success(), "{command:?}");
}

#[test]
fn devices_read_and_edit_only_their_scopes() {
    let fixture = Fixture::new();
    let [alpha, beta, gamma] = ["alpha", "beta", "gamma"].map(|device| fixture.key(device));
    let files = ["recipients.json", "shared/example.bin"];
    let ciphertext = || fixture.snapshot(&files[1..]);

    run(&mut fixture.onboard(None, &alpha, &[]));
    run(&mut fixture.onboard(None, &gamma, &["gamma"]));
    fixture.add("shared", "example", "first\n");
    assert_eq!(
        run(&mut fixture.decrypt("shared/example", &alpha)).stdout,
        b"first\n"
    );
    fails(&mut fixture.decrypt("shared/example", &gamma));

    run(&mut fixture.edit(&alpha, "second\\n"));
    assert_eq!(
        run(&mut fixture.decrypt("shared/example", &alpha)).stdout,
        b"second\n"
    );
    let before = ciphertext();
    fails(&mut fixture.edit(&gamma, "foreign\\n"));
    assert_eq!(ciphertext(), before);

    let before = fixture.snapshot(&files);
    fails(&mut fixture.onboard(None, &beta, &[]));
    assert_eq!(fixture.snapshot(&files), before);
    run(&mut fixture.onboard(Some(&alpha), &beta, &[]));
    assert_eq!(
        run(&mut fixture.decrypt("shared/example", &beta)).stdout,
        b"second\n"
    );

    let offboard = |key: &Path, device: &str| {
        let mut command = fixture.secretctl(Some(key), &["offboard"]);
        command.env("FZF_DEFAULT_OPTS", format!("--filter=^{device}$"));
        command
    };
    let before = ciphertext();
    run(&mut offboard(&beta, "alpha"));
    assert_ne!(ciphertext(), before);
    fails(&mut fixture.decrypt("shared/example", &alpha));
    fails(&mut offboard(&beta, "beta"));
    run(&mut fixture.secretctl(None, &["check"]));

    run(fixture
        .secretctl(None, &["remove"])
        .env("FZF_DEFAULT_OPTS", "--filter=shared/example"));
    assert_eq!(ciphertext(), [None]);
    run(&mut fixture.secretctl(None, &["check"]));
}

#[test]
fn failed_rekey_changes_nothing() {
    let fixture = Fixture::new();
    let [alpha, beta, gamma] = ["alpha", "beta", "gamma"].map(|device| fixture.key(device));
    run(&mut fixture.onboard(None, &alpha, &["a"]));
    run(&mut fixture.onboard(None, &beta, &["b"]));
    fixture.add("a", "first", "1");
    fixture.add("b", "second", "2");

    let files = ["recipients.json", "a/first.bin", "b/second.bin"];
    let before = fixture.snapshot(&files);
    fails(&mut fixture.onboard(Some(&alpha), &gamma, &["a", "b"]));
    assert_eq!(fixture.snapshot(&files), before);
}

#[test]
fn rekey_ignores_unchanged_scopes() {
    let fixture = Fixture::new();
    let [alpha, beta, gamma] = ["alpha", "beta", "gamma"].map(|device| fixture.key(device));
    run(&mut fixture.onboard(None, &alpha, &["a"]));
    run(&mut fixture.onboard(None, &beta, &["b"]));
    fixture.add("a", "first", "1");
    fixture.add("b", "second", "2");

    let unchanged = fixture.snapshot(&["b/second.bin"]);
    let registry = fixture.repo("recipients.json");
    let stale = fs::read_to_string(&registry)
        .unwrap()
        .replacen("\"a\"", "\"a\", \"b\"", 1);
    fs::write(&registry, stale).unwrap();
    run(&mut fixture.onboard(Some(&alpha), &gamma, &["a"]));
    assert_eq!(run(&mut fixture.decrypt("a/first", &gamma)).stdout, b"1");
    assert_eq!(fixture.snapshot(&["b/second.bin"]), unchanged);
}

#[test]
fn check_rejects_invalid_trees() {
    let fixture = Fixture::new();
    run(&mut fixture.onboard(None, &fixture.key("alpha"), &[]));
    fixture.add("shared", "example", "value");
    run(&mut fixture.secretctl(None, &["check"]));
    let ciphertext = fs::read_to_string(fixture.repo("shared/example.bin")).unwrap();

    let mut extra: serde_json::Value = serde_json::from_str(&ciphertext).unwrap();
    extra["extra"] = "exposed".into();

    for (file, contents) in [
        ("shared/plain.bin", "plain".to_owned()),
        ("shared/extra.bin", extra.to_string()),
        ("shared/.gitkeep", String::new()),
        ("stray", String::new()),
        ("orphan/example.bin", ciphertext.clone()),
    ] {
        let path = fixture.repo(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        fails(&mut fixture.secretctl(None, &["check"]));
        fs::remove_file(path).unwrap();
    }

    let link = fixture.repo("shared/alias.bin");
    std::os::unix::fs::symlink("example.bin", &link).unwrap();
    fails(&mut fixture.secretctl(None, &["check"]));
    fs::remove_file(link).unwrap();

    fails(&mut fixture.onboard(None, &fixture.key("beta"), &["recipients.json"]));

    let registry = fixture.repo("recipients.json");
    let original = fs::read_to_string(&registry).unwrap();
    fs::write(&registry, original.replacen('{', "{\"admin\": \"x\",", 1)).unwrap();
    fails(&mut fixture.secretctl(None, &["check"]));
}
