use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use duct::{Expression, cmd};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

const ROOT: &str = "secrets";
const REGISTRY: &str = "secrets/recipients.json";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    devices: BTreeMap<String, Device>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Device {
    recipient: String,
    scopes: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    data: String,
    sops: Metadata,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    age: Vec<AgeKey>,
    lastmodified: String,
    mac: String,
    unencrypted_suffix: Option<String>,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgeKey {
    recipient: String,
    enc: String,
}

impl Registry {
    fn load() -> Result<Self> {
        let registry: Self = serde_json::from_str(
            &fs::read_to_string(REGISTRY).with_context(|| format!("cannot read {REGISTRY}"))?,
        )
        .with_context(|| format!("invalid {REGISTRY}"))?;
        registry.validate()?;
        Ok(registry)
    }

    fn validate(&self) -> Result<()> {
        let mut recipients = BTreeSet::new();
        for (name, device) in &self.devices {
            require_name(name)?;
            require_recipient(&device.recipient)?;
            ensure!(
                recipients.insert(&device.recipient),
                "duplicate recipient: {name}"
            );
            ensure!(!device.scopes.is_empty(), "device has no scopes: {name}");
            for scope in &device.scopes {
                require_name(scope)?;
                ensure!(
                    Path::new(ROOT).join(scope) != Path::new(REGISTRY),
                    "reserved scope: {scope}"
                );
            }
        }
        Ok(())
    }

    fn recipients(&self, scope: &str) -> BTreeSet<String> {
        self.devices
            .values()
            .filter(|device| device.scopes.contains(scope))
            .map(|device| device.recipient.clone())
            .collect()
    }

    fn save(&self, changed: &BTreeSet<String>) -> Result<()> {
        self.validate()?;
        let mut updates = Vec::new();
        for (label, file) in secrets()?
            .into_iter()
            .filter(|(label, _)| changed.contains(scope_of(label)))
        {
            let wanted = self.recipients(scope_of(&label));
            ensure!(!wanted.is_empty(), "{label} would have no recipients");
            let actual = recipients_of(&fs::read(&file)?)?;
            if actual != wanted {
                let rotated = rotate(&file, &actual, &wanted)?;
                updates.push((file, rotated));
            }
        }
        updates.push((
            REGISTRY.into(),
            format!("{}\n", serde_json::to_string_pretty(self)?).into_bytes(),
        ));
        publish(&updates)
    }
}

fn rotate(file: &Path, actual: &BTreeSet<String>, wanted: &BTreeSet<String>) -> Result<Vec<u8>> {
    let rotated = sops(vec![
        "rotate".into(),
        "--add-age".into(),
        join(wanted.difference(actual)).into(),
        "--rm-age".into(),
        join(actual.difference(wanted)).into(),
        file.into(),
    ])
    .stdout_capture()
    .run()
    .with_context(|| {
        format!(
            "cannot re-encrypt {}; run this on a device that can read it",
            file.display()
        )
    })?
    .stdout;
    validate(&rotated, wanted)?;
    Ok(rotated)
}

fn sops(args: Vec<OsString>) -> Expression {
    cmd(
        "sops",
        [OsString::from("--config"), "/dev/null".into()]
            .into_iter()
            .chain(args),
    )
}

fn stage(file: &Path, contents: &[u8]) -> Result<NamedTempFile> {
    let mut staged = tempfile::Builder::new()
        .suffix(".bin")
        .tempfile_in(file.parent().context("invalid path")?)?;
    staged.write_all(contents)?;
    Ok(staged)
}

fn publish(updates: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let staged = updates
        .iter()
        .map(|(file, contents)| {
            Ok((
                file.as_path(),
                stage(file, &fs::read(file)?)?,
                stage(file, contents)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    commit(staged)
}

fn commit(staged: Vec<(&Path, NamedTempFile, NamedTempFile)>) -> Result<()> {
    let mut published = Vec::new();
    for (file, backup, replacement) in staged {
        if let Err(error) = replacement.persist(file) {
            let unrestored = published
                .into_iter()
                .filter_map(|(file, backup): (&Path, NamedTempFile)| {
                    backup
                        .persist(file)
                        .err()
                        .map(|_| file.display().to_string())
                })
                .collect::<Vec<_>>();
            ensure!(
                unrestored.is_empty(),
                "{error}; cannot restore {}",
                unrestored.join(", ")
            );
            return Err(error.into());
        }
        published.push((file, backup));
    }
    Ok(())
}

pub fn onboard(name: &str, recipient: &Path, scopes: &[String]) -> Result<()> {
    let mut registry = Registry::load()?;
    ensure!(
        !registry.devices.contains_key(name),
        "device is already registered: {name}"
    );
    let scopes = match scopes {
        [] => BTreeSet::from(["shared".into(), name.into()]),
        scopes => scopes.iter().cloned().collect(),
    };
    let recipient = fs::read_to_string(recipient)?.trim().to_owned();
    registry.devices.insert(
        name.into(),
        Device {
            recipient,
            scopes: scopes.clone(),
        },
    );
    registry.save(&scopes)
}

pub fn offboard() -> Result<()> {
    let mut registry = Registry::load()?;
    let name = select("device> ", registry.devices.keys().cloned())?;
    let device = registry
        .devices
        .remove(&name)
        .with_context(|| format!("unknown device: {name}"))?;
    registry.save(&device.scopes)
}

pub fn edit(scope: &str, name: &str) -> Result<()> {
    let recipients = Registry::load()?.recipients(scope);
    let label = format!("{scope}/{name}");
    let file = secrets()?
        .remove(&label)
        .with_context(|| format!("unknown secret: {label}; use add-secret to make it"))?;
    let staged = stage(&file, &fs::read(&file)?)?;
    let status = sops(vec!["edit".into(), staged.path().into()])
        .unchecked()
        .run()?
        .status;
    match status.code() {
        Some(0) => {}
        Some(200) => return Ok(()),
        _ => bail!("sops failed with {status}"),
    }
    validate(&fs::read(staged.path())?, &recipients)?;
    staged.persist(&file)?;
    Ok(())
}

pub fn add(scope: &str, name: &str) -> Result<()> {
    let recipients = Registry::load()?.recipients(scope);
    ensure!(!recipients.is_empty(), "unknown scope: {scope}");
    let label = format!("{scope}/{name}");
    let file = secret_path(&label)?;
    ensure!(!secrets()?.contains_key(&label), "secret exists: {label}");
    let mut value = Vec::new();
    io::stdin().read_to_end(&mut value)?;
    ensure!(!value.is_empty(), "secret is empty");

    let ciphertext = sops(vec![
        "encrypt".into(),
        "--age".into(),
        join(recipients.iter()).into(),
        "--filename-override".into(),
        file.clone().into(),
    ])
    .stdin_bytes(value)
    .stdout_capture()
    .run()?
    .stdout;
    validate(&ciphertext, &recipients)?;
    fs::create_dir_all(file.parent().context("invalid path")?)?;
    stage(&file, &ciphertext)?.persist_noclobber(&file)?;
    Ok(())
}

pub fn remove() -> Result<()> {
    let mut secrets = secrets()?;
    let label = select("secret> ", secrets.keys().cloned())?;
    let file = secrets
        .remove(&label)
        .with_context(|| format!("unknown secret: {label}"))?;
    fs::remove_file(file)?;
    Ok(())
}

pub fn check() -> Result<()> {
    let registry = Registry::load()?;
    for (label, file) in secrets()? {
        validate(&fs::read(&file)?, &registry.recipients(scope_of(&label)))
            .with_context(|| format!("invalid secret: {label}"))?;
    }
    Ok(())
}

fn validate(contents: &[u8], wanted: &BTreeSet<String>) -> Result<()> {
    ensure!(!wanted.is_empty(), "scope has no recipients");
    ensure!(recipients_of(contents)? == *wanted, "stale recipients");
    Ok(())
}

fn recipients_of(contents: &[u8]) -> Result<BTreeSet<String>> {
    let Envelope {
        data,
        sops:
            Metadata {
                age,
                lastmodified,
                mac,
                unencrypted_suffix,
                version,
            },
    } = serde_json::from_slice(contents).context("expected a sops binary file")?;
    ensure!(
        is_ciphertext(&data)
            && is_ciphertext(&mac)
            && !lastmodified.is_empty()
            && unencrypted_suffix.is_none_or(|suffix| suffix == "_unencrypted")
            && !version.is_empty(),
        "expected encrypted data"
    );
    let count = age.len();
    let recipients = age
        .into_iter()
        .map(|AgeKey { recipient, enc }| {
            ensure!(
                enc.starts_with("-----BEGIN AGE ENCRYPTED FILE-----\n")
                    && enc.ends_with("-----END AGE ENCRYPTED FILE-----\n"),
                "invalid age key: {recipient}"
            );
            Ok(recipient)
        })
        .collect::<Result<BTreeSet<_>>>()?;
    ensure!(recipients.len() == count, "duplicate age recipients");
    Ok(recipients)
}

fn is_ciphertext(text: &str) -> bool {
    let base64 = |field: &str| {
        !field.is_empty()
            && field
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || "+/=".contains(char))
    };
    text.strip_prefix("ENC[AES256_GCM,data:")
        .and_then(|text| text.strip_suffix(",type:str]"))
        .and_then(|text| {
            let (data, text) = text.split_once(",iv:")?;
            let (iv, tag) = text.split_once(",tag:")?;
            Some([data, iv, tag])
        })
        .is_some_and(|fields| fields.into_iter().all(base64))
}

fn secrets() -> Result<BTreeMap<String, PathBuf>> {
    let mut secrets = BTreeMap::new();
    for scope in fs::read_dir(ROOT)? {
        let scope = scope?;
        if scope.path() == Path::new(REGISTRY) && scope.file_type()?.is_file() {
            continue;
        }
        ensure!(
            scope.file_type()?.is_dir(),
            "unexpected entry: {}",
            scope.path().display()
        );
        for file in fs::read_dir(scope.path())? {
            let file = file?;
            let path = file.path();
            let label = path
                .strip_prefix(ROOT)?
                .with_extension("")
                .to_string_lossy()
                .into_owned();
            ensure!(
                file.file_type()?.is_file() && secret_path(&label)? == path,
                "unexpected entry: {}",
                path.display()
            );
            secrets.insert(label, path);
        }
    }
    Ok(secrets)
}

fn secret_path(label: &str) -> Result<PathBuf> {
    let (scope, name) = label
        .split_once('/')
        .with_context(|| format!("invalid secret: {label}"))?;
    require_name(scope)?;
    require_name(name)?;
    Ok(Path::new(ROOT).join(format!("{label}.bin")))
}

fn scope_of(label: &str) -> &str {
    label.split_once('/').map_or(label, |(scope, _)| scope)
}

fn join<'a>(keys: impl Iterator<Item = &'a String>) -> String {
    keys.cloned().collect::<Vec<_>>().join(",")
}

fn select(prompt: &str, choices: impl IntoIterator<Item = String>) -> Result<String> {
    let choices = choices.into_iter().collect::<Vec<_>>();
    ensure!(!choices.is_empty(), "nothing to select");
    cmd!("fzf", "--prompt", prompt)
        .stdin_bytes(choices.join("\n"))
        .read()
        .context("selection cancelled")
}

fn require_name(name: &str) -> Result<()> {
    ensure!(
        name.starts_with(|first: char| first.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || "._-".contains(char)),
        "invalid name: {name}"
    );
    Ok(())
}

fn require_recipient(recipient: &str) -> Result<()> {
    ensure!(
        recipient.len() == 1959
            && recipient.strip_prefix("age1pq1").is_some_and(|data| {
                data.chars()
                    .all(|char| char.is_ascii_lowercase() || char.is_ascii_digit())
            }),
        "invalid age recipient: {recipient}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_escape_their_directory() {
        for name in ["", ".", "..", "../x", "a/b", ".hidden", "-flag"] {
            assert!(require_name(name).is_err(), "{name:?}");
        }
        for name in ["shared", "lab.vm", "wifi-home", "a_b"] {
            assert!(require_name(name).is_ok(), "{name:?}");
        }
    }

    #[test]
    fn failed_commit_restores_published_files() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        let blocker = directory.path().join("blocker");
        fs::write(&file, "old").unwrap();
        fs::create_dir(&blocker).unwrap();
        fs::write(blocker.join("entry"), "").unwrap();

        let staged = [(&file, "old"), (&blocker, "")]
            .map(|(path, original)| {
                (
                    path.as_path(),
                    stage(path, original.as_bytes()).unwrap(),
                    stage(path, b"new").unwrap(),
                )
            })
            .into();
        assert!(commit(staged).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"old");
    }
}
