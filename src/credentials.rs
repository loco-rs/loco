//! Encrypted credentials: Rails' `config/credentials/<env>.yml.enc`.
//!
//! One encrypted YAML file per environment holds the secrets; it is safe to
//! commit. The key is not: it comes from `LOCO_MASTER_KEY` or from
//! `config/credentials/<env>.key` (git-ignored by `loco new`).
//!
//! ```yaml
//! # cargo loco credentials edit --environment production
//! smtp:
//!   password: hunter2
//! ```
//!
//! Read one by its dotted name, from `config/<env>.yaml`:
//!
//! ```yaml
//! password: <%= credential(name="smtp.password") %>
//! ```
//!
//! or from code, where the whole app can reach it:
//!
//! ```rust,ignore
//! let password = ctx.credential("smtp.password");   // Option<String>
//! ```
//!
//! # Format
//!
//! `loco-cred-v1:<hex nonce>:<hex ciphertext+tag>`: AES-256-GCM, a fresh
//! random 96-bit nonce per write, the environment name as associated data so
//! one environment's file cannot be passed off as another's.

use std::{
    fmt,
    path::{Path, PathBuf},
};

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use rand::RngCore;

use crate::{env_vars, Error, Result};

/// The environment variable that holds the key (64 hex characters).
pub const MASTER_KEY_VAR: &str = "LOCO_MASTER_KEY";
const PREFIX: &str = "loco-cred-v1";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

/// The decrypted credentials of one environment.
///
/// `Debug` prints no values. Read one with [`Credentials::get`].
#[derive(Clone, Default)]
pub struct Credentials {
    tree: serde_yaml::Value,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credentials([secret])")
    }
}

/// A single value as text; `None` for a list, a mapping or nothing.
fn scalar(node: &serde_yaml::Value) -> Option<String> {
    match node {
        serde_yaml::Value::String(s) => Some(s.clone()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        serde_yaml::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

impl Credentials {
    /// Parses decrypted credentials YAML.
    ///
    /// # Errors
    /// When `yaml` is not YAML, or not a mapping.
    pub fn from_yaml(yaml: &str) -> Result<Self> {
        let tree: serde_yaml::Value = serde_yaml::from_str(yaml)
            .map_err(|e| Error::string(&format!("credentials are not valid YAML: {e}")))?;
        match tree {
            serde_yaml::Value::Mapping(_) => Ok(Self { tree }),
            serde_yaml::Value::Null => Ok(Self::default()),
            _ => Err(Error::string("credentials must be a YAML mapping")),
        }
    }

    /// The credential at a dotted name (`smtp.password`), a scalar rendered
    /// as text. `None` when it is absent or is not a scalar.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<String> {
        self.node(name).and_then(scalar)
    }

    pub(crate) fn node(&self, name: &str) -> Option<&serde_yaml::Value> {
        name.split('.')
            .try_fold(&self.tree, |node, part| node.as_mapping()?.get(part))
    }

    /// The scalars at a dotted name that holds one value or a list of them, as
    /// text. Empty when it is absent or blank.
    ///
    /// # Errors
    /// When it is neither, or an entry of the list is blank. The message names
    /// the credential, not its value.
    #[cfg(loco_db)]
    pub(crate) fn get_list(&self, name: &str) -> Result<Vec<String>> {
        match self.node(name) {
            None | Some(serde_yaml::Value::Null) => Ok(Vec::new()),
            Some(serde_yaml::Value::Sequence(items)) => items
                .iter()
                .map(|item| {
                    scalar(item)
                        .filter(|value| !value.trim().is_empty())
                        .ok_or_else(|| {
                            Error::string(&format!(
                                "the credential {name} has an entry that is empty or not a \
                                 single value"
                            ))
                        })
                })
                .collect(),
            Some(node) => {
                let value = scalar(node).ok_or_else(|| {
                    Error::string(&format!(
                        "the credential {name} must be one value or a list of them"
                    ))
                })?;
                Ok(Some(value)
                    .filter(|value| !value.trim().is_empty())
                    .into_iter()
                    .collect())
            }
        }
    }

    /// Every scalar value held, for masking them in output.
    pub(crate) fn secret_values(&self) -> Vec<String> {
        fn walk(v: &serde_yaml::Value, out: &mut Vec<String>) {
            match v {
                serde_yaml::Value::String(s) if !s.trim().is_empty() => {
                    out.push(s.clone());
                    // A `|` block keeps its trailing newline; the config
                    // holds the trimmed text.
                    out.push(s.trim().to_string());
                }
                serde_yaml::Value::Number(n) => out.push(n.to_string()),
                serde_yaml::Value::Mapping(m) => m.values().for_each(|v| walk(v, out)),
                serde_yaml::Value::Sequence(s) => s.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        walk(&self.tree, &mut out);
        // Longest first, so a credential that contains another is masked
        // whole rather than leaving its tail behind.
        out.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        out.dedup();
        out
    }

    /// Whether no credential is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tree
            .as_mapping()
            .is_none_or(serde_yaml::Mapping::is_empty)
    }
}

/// What a secret is replaced with in printed configuration.
pub const MASKED: &str = "[secret]";

/// Replaces the secrets in `value` (a serialized [`crate::config::Config`])
/// with `"[secret]"`:
///
/// - any value under `settings`, `initializers` or a map of headers that came
///   from an environment variable or a credential, and elsewhere one from a
///   credential or a variable named like a secret;
/// - any string equal to a value in `credentials`, wherever it appears (so
///   `password: <%= credential(name="smtp.password") %>` is masked whatever
///   the key is called);
/// - a credential inside a longer string (8+ characters), e.g. a URI built
///   from it;
/// - any value, at any depth, under a key named like a secret (`secret`,
///   `password`, `token`, `api_key`, `access_key`, `private_key`,
///   `authorization`, `webhook_url`, `dsn`, `.._key`, `salt`, ...) or under
///   `headers`;
/// - the password in a URI's userinfo (`postgres://user:pw@host/db` becomes
///   `postgres://user:[secret]@host/db`) and secret-named query parameters.
pub fn mask(
    value: &mut serde_json::Value,
    credentials: &Credentials,
    sources: &crate::config::Sources,
) {
    let known = credentials.secret_values();
    mask_sourced(value, &mut Vec::new(), sources);
    walk(value, false, None, &known);
}

/// Masks what came from outside the config file. See [`mask`].
fn mask_sourced(
    value: &mut serde_json::Value,
    path: &mut Vec<String>,
    sources: &crate::config::Sources,
) {
    use serde_json::Value;

    if let Some(source) = sources.covering(path) {
        // Loco knows what its own settings hold, `server.port` for one, so
        // only the app's are all masked.
        let app_owned = path
            .first()
            .is_some_and(|section| section == "settings" || section == "initializers")
            || path.iter().any(|key| key == "headers");
        let secret = source.variables.iter().any(|variable| match variable {
            crate::tera::Variable::Env(name) => secret_key(name),
            crate::tera::Variable::Credential(_) => true,
        });
        let scalar = !matches!(value, Value::Object(_) | Value::Array(_) | Value::Null);
        if scalar && (app_owned || secret) {
            *value = Value::String(MASKED.to_string());
            return;
        }
    }
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                path.push(key.clone());
                mask_sourced(value, path, sources);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter_mut().enumerate() {
                path.push(index.to_string());
                mask_sourced(value, path, sources);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Whether a key or a variable is named like a secret.
pub fn secret_key(key: &str) -> bool {
    // `apiKey` reads as `api_key`.
    let mut words = String::with_capacity(key.len());
    let mut after_lowercase = false;
    for c in key.chars() {
        if c.is_ascii_uppercase() && after_lowercase {
            words.push('_');
        }
        after_lowercase = c.is_ascii_lowercase();
        words.push(if c == '-' {
            '_'
        } else {
            c.to_ascii_lowercase()
        });
    }
    let key = words;
    // `cors.allow_credentials` is a flag, not a credential.
    if key.contains("allow_credentials") {
        return false;
    }
    // `stripe_key`, `KEY`, but not `public_key`: a published key is no secret.
    let last = key.rsplit('_').next().unwrap_or_default();
    if (last.ends_with("key")
        || last.ends_with("keys")
        || matches!(last, "salt" | "pwd" | "pw" | "pass" | "pin"))
        && !key.contains("public")
        && !key.contains("publishable")
    {
        return true;
    }
    [
        "secret",
        "password",
        "passwd",
        "passphrase",
        "token",
        "api_key",
        "apikey",
        "access_key",
        "private_key",
        "signing_key",
        "encryption_key",
        "master_key",
        "credential",
        "authorization",
        "webhook_url",
        "dsn",
    ]
    .iter()
    .any(|needle| key.contains(needle))
}

/// Values this short are only masked when they are the whole string, so a
/// credential like `1` does not blank every `1` inside other values.
const SUBSTRING_MIN: usize = 8;

fn walk(value: &mut serde_json::Value, secret_parent: bool, key: Option<&str>, known: &[String]) {
    use serde_json::Value;
    let secret = secret_parent || key.is_some_and(|k| secret_key(k) || k == "headers");
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                walk(v, secret, Some(k), known);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| walk(v, secret, key, known)),
        Value::String(s) => {
            if s.is_empty() {
                return;
            }
            if secret || known.contains(s) {
                *s = MASKED.to_string();
                return;
            }
            let mut out = mask_uri(s).unwrap_or_else(|| s.clone());
            for k in known.iter().filter(|k| k.len() >= SUBSTRING_MIN) {
                out = out.replace(k.as_str(), MASKED);
            }
            *s = out;
        }
        Value::Number(_) | Value::Bool(_) => {
            let known_number = matches!(value, Value::Number(n) if known.contains(&n.to_string()));
            if secret || known_number {
                *value = Value::String(MASKED.to_string());
            }
        }
        Value::Null => {}
    }
}

/// `scheme://user:pw@host/..` → `scheme://user:[secret]@host/..`,
/// `https://TOKEN@host` → `https://[secret]@host`, and secret-named query
/// parameters (`?password=..`).
fn mask_uri(s: &str) -> Option<String> {
    use std::fmt::Write as _;
    let (scheme, rest) = s.split_once("://")?;
    // The authority ends at the first `/`; a password may hold `?` and `#`,
    // so the userinfo is found before the query is split off.
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let mut changed = false;
    let mut out = String::new();
    let host = if let Some((userinfo, host)) = authority.rsplit_once('@') {
        match userinfo.split_once(':') {
            Some((user, _)) => {
                let _ = write!(out, "{user}:{MASKED}@");
            }
            None => {
                let _ = write!(out, "{MASKED}@");
            }
        }
        changed = true;
        host
    } else {
        authority
    };
    out.push_str(host);
    out.push_str(tail);
    if let Some((base, query)) = out.clone().split_once('?') {
        let query = query
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((k, _)) if secret_key(k) => {
                    changed = true;
                    format!("{k}={MASKED}")
                }
                _ => pair.to_string(),
            })
            .collect::<Vec<_>>()
            .join("&");
        out = format!("{base}?{query}");
    }
    changed.then(|| format!("{scheme}://{out}"))
}

/// Where an environment's credentials live under a config folder.
#[derive(Debug, Clone)]
pub struct CredentialFiles {
    env: String,
    /// `config/credentials/<env>.yml.enc`
    pub encrypted: PathBuf,
    /// `config/credentials/<env>.key`
    pub key: PathBuf,
}

impl CredentialFiles {
    /// The paths for `env` under `config_folder`.
    #[must_use]
    pub fn new(config_folder: &Path, env: &str) -> Self {
        let dir = config_folder.join("credentials");
        Self {
            env: env.to_string(),
            encrypted: dir.join(format!("{env}.yml.enc")),
            key: dir.join(format!("{env}.key")),
        }
    }

    /// Reads the key: `LOCO_MASTER_KEY`, else the key file. `None` when
    /// neither exists.
    ///
    /// # Errors
    /// When a key is found but is not 64 hex characters.
    pub fn read_key(&self) -> Result<Option<[u8; KEY_LEN]>> {
        let (raw, source) = match env_vars::var(MASTER_KEY_VAR) {
            Some(v) if !v.trim().is_empty() => (v, format!("the variable {MASTER_KEY_VAR}")),
            _ => match std::fs::read_to_string(&self.key) {
                Ok(v) => (v, self.key.display().to_string()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(at_path("read", &self.key, &e)),
            },
        };
        let bad = |err| Error::string(&format!("the credentials key in {source}: {err}"));
        parse_key(raw.trim()).map(Some).map_err(bad)
    }

    /// Decrypts the file. `Ok(None)` when there is no file.
    ///
    /// # Errors
    /// When the file is malformed, there is no key, or the key is wrong.
    pub fn decrypt(&self) -> Result<Option<String>> {
        let text = match std::fs::read_to_string(&self.encrypted) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(at_path("read", &self.encrypted, &e)),
        };
        let key = self.read_key()?.ok_or_else(|| {
            Error::string(&format!(
                "{} exists but there is no key: set {MASTER_KEY_VAR} or create {}",
                self.encrypted.display(),
                self.key.display()
            ))
        })?;
        let source = if env_vars::var(MASTER_KEY_VAR).is_some_and(|v| !v.trim().is_empty()) {
            MASTER_KEY_VAR.to_string()
        } else {
            self.key.display().to_string()
        };
        decrypt(&key, &self.env, text.trim())
            .map(Some)
            .map_err(|e| Error::string(&format!("{e} (key from {source})")))
    }

    /// Loads the decrypted credentials; empty when there is no file.
    ///
    /// # Errors
    /// As [`CredentialFiles::decrypt`], plus invalid YAML.
    pub fn load(&self) -> Result<Credentials> {
        self.decrypt()?.map_or_else(
            || Ok(Credentials::default()),
            |yaml| {
                Credentials::from_yaml(&yaml)
                    .map_err(|e| Error::string(&format!("{}: {e}", self.encrypted.display())))
            },
        )
    }

    /// Encrypts `yaml` and writes the file, creating the folder. The file gets
    /// the mode of any new one: it is committed, and the server reads it as
    /// another user than the one who built the image.
    ///
    /// # Errors
    /// When there is no key, or the write fails.
    pub fn write(&self, yaml: &str) -> Result<()> {
        let key = self.read_key()?.ok_or_else(|| {
            Error::string(&format!(
                "no key: set {MASTER_KEY_VAR} or create {}",
                self.key.display()
            ))
        })?;
        let text = encrypt(&key, &self.env, yaml)?;
        // Write beside it, then rename: a crash leaves the old file intact.
        let tmp = self.encrypted.with_extension("enc.tmp");
        let _ = std::fs::remove_file(&tmp);
        write_new(&tmp, &format!("{text}\n"), None)?;
        std::fs::rename(&tmp, &self.encrypted).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            at_path("write", &self.encrypted, &e)
        })
    }

    /// Creates the key file with a fresh random key, if neither a key file
    /// nor `LOCO_MASTER_KEY` exists. Returns whether it created one.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn ensure_key(&self) -> Result<bool> {
        if self.read_key()?.is_some() {
            return Ok(false);
        }
        if self.encrypted.exists() {
            return Err(Error::string(&format!(
                "{} exists but its key is missing: restore {} or set {MASTER_KEY_VAR}; a new key \
                 could not open it",
                self.encrypted.display(),
                self.key.display()
            )));
        }
        let mut key = [0u8; KEY_LEN];
        rand::rng().fill_bytes(&mut key);
        write_private(&self.key, &format!("{}\n", to_hex(&key)))?;
        Ok(true)
    }
}

/// Writes `content` to a new file at `path` that only the owner can read,
/// creating parent folders.
pub(crate) fn write_private(path: &Path, content: &str) -> Result<()> {
    write_new(path, content, Some(0o600))
}

/// Writes `content` to a new file at `path`, creating parent folders. `mode`
/// is the file's on Unix; without one it is what the umask leaves.
fn write_new(path: &Path, content: &str, mode: Option<u32>) -> Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| at_path("create", dir, &e))?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    opts.open(path)
        .and_then(|mut file| {
            file.write_all(content.as_bytes())?;
            file.sync_all()
        })
        .map_err(|e| at_path("write", path, &e))
}

/// A file error that names the file.
fn at_path(verb: &str, path: &Path, err: &std::io::Error) -> Error {
    let text = format!("cannot {verb} {}: {err}", path.display());
    std::io::Error::new(err.kind(), text).into()
}

fn parse_key(hex: &str) -> Result<[u8; KEY_LEN]> {
    let bytes = from_hex(hex)
        .filter(|b| b.len() == KEY_LEN)
        .ok_or_else(|| Error::string(&format!("a key must be {} hex characters", KEY_LEN * 2)))?;
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&bytes);
    Ok(key)
}

/// Encrypts `plain` for `env`.
///
/// # Errors
/// Never in practice; AES-GCM encryption of a short buffer cannot fail.
pub fn encrypt(key: &[u8; KEY_LEN], env: &str, plain: &str) -> Result<String> {
    let cipher = Aes256Gcm::new(key.into());
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plain.as_bytes(),
                aad: env.as_bytes(),
            },
        )
        .map_err(|_| Error::string("could not encrypt the credentials"))?;
    Ok(format!("{PREFIX}:{}:{}", to_hex(&nonce), to_hex(&sealed)))
}

/// Decrypts what [`encrypt`] wrote for `env`.
///
/// # Errors
/// When the text is malformed, or the key or environment is wrong.
pub fn decrypt(key: &[u8; KEY_LEN], env: &str, text: &str) -> Result<String> {
    let bad = || Error::string("the credentials file is not a loco credentials file");
    let mut parts = text.splitn(3, ':');
    if parts.next() != Some(PREFIX) {
        return Err(bad());
    }
    // Only the spelling `encrypt` writes: upper-case hex would be the same bytes,
    // so a changed file would still open.
    let written = |text: &str| from_hex(text).filter(|bytes| to_hex(bytes) == text);
    let nonce = parts
        .next()
        .and_then(written)
        .filter(|n| n.len() == NONCE_LEN);
    let sealed = parts.next().and_then(written);
    let (Some(nonce), Some(sealed)) = (nonce, sealed) else {
        return Err(bad());
    };
    let plain = Aes256Gcm::new(key.into())
        .decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &sealed,
                aad: env.as_bytes(),
            },
        )
        .map_err(|_| {
            Error::string(&format!(
                "could not decrypt the {env} credentials: wrong key, wrong environment, or a \
                 damaged file. Use the key the file was written with; without it the values are \
                 lost and must be entered again"
            ))
        })?;
    String::from_utf8(plain).map_err(|_| bad())
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    // `from_str_radix` alone would take a leading `+`.
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    /// Every failure to read or write names the file it is about.
    #[test]
    fn an_error_names_its_file() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let files = CredentialFiles::new(&tree.root, "test");
        files.ensure_key().unwrap();
        files.write("- a list").unwrap();
        let encrypted = files.encrypted.display().to_string();
        let error = files.load().unwrap_err().to_string();
        assert!(error.contains(&encrypted), "{error}");

        // A folder in the file's place can be neither read nor replaced.
        std::fs::remove_file(&files.encrypted).unwrap();
        std::fs::create_dir(&files.encrypted).unwrap();
        for error in [
            files.decrypt().unwrap_err(),
            files.write("a: 1").unwrap_err(),
        ] {
            assert!(error.to_string().contains(&encrypted), "{error}");
        }

        // The folder for the key is a file.
        let config = tree.root.join("config");
        std::fs::write(&config, "").unwrap();
        let files = CredentialFiles::new(&config, "test");
        let error = files.ensure_key().unwrap_err().to_string();
        assert!(error.contains(&config.display().to_string()), "{error}");
    }

    #[test]
    fn round_trips_and_binds_the_environment() {
        let sealed = encrypt(&KEY, "production", "a: 1").unwrap();
        assert!(sealed.starts_with("loco-cred-v1:"));
        assert!(!sealed.contains("a: 1"));
        assert_eq!(decrypt(&KEY, "production", &sealed).unwrap(), "a: 1");
        assert!(decrypt(&KEY, "staging", &sealed).is_err());
        assert!(decrypt(&[8; 32], "production", &sealed).is_err());
        assert_ne!(
            sealed,
            encrypt(&KEY, "production", "a: 1").unwrap(),
            "fresh nonce"
        );
    }

    #[test]
    fn a_bad_key_names_where_it_came_from_and_what_to_do() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let files = CredentialFiles::new(&tree.root, "production");
        write_private(&files.key, "abc\n").unwrap();
        let said = files.read_key().unwrap_err().to_string();
        assert!(said.contains(&files.key.display().to_string()), "{said}");
        assert!(said.contains("64 hex characters"), "{said}");

        let sealed = encrypt(&KEY, "production", "a: 1").unwrap();
        let said = decrypt(&[8; 32], "production", &sealed).unwrap_err();
        let said = said.to_string();
        assert!(said.contains("the key the file was written with"), "{said}");
    }

    #[test]
    fn a_damaged_file_is_an_error_not_a_panic() {
        for text in [
            "",
            "nope",
            "loco-cred-v1:zz:zz",
            "loco-cred-v1:00:00",
            "loco-cred-v1:é:é",
        ] {
            assert!(decrypt(&KEY, "production", text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_file_with_one_character_changed_does_not_open() {
        let sealed = encrypt(&KEY, "production", "smtp:\n  password: hunter2\n").unwrap();
        for at in 0..sealed.len() {
            for byte in (0..128_u8).filter(|byte| *byte != sealed.as_bytes()[at]) {
                let mut changed = sealed.clone().into_bytes();
                changed[at] = byte;
                let changed = String::from_utf8(changed).unwrap();
                assert!(
                    decrypt(&KEY, "production", &changed).is_err(),
                    "{changed:?}"
                );
            }
        }
    }

    #[test]
    fn a_key_is_read_in_either_case_but_only_as_hex() {
        let key = "ab".repeat(KEY_LEN);
        assert_eq!(parse_key(&key).unwrap(), [0xab; KEY_LEN]);
        assert_eq!(parse_key(&key.to_uppercase()).unwrap(), [0xab; KEY_LEN]);
        assert!(parse_key(&"+b".repeat(KEY_LEN)).is_err());
    }

    #[test]
    fn reads_dotted_names() {
        let c = Credentials::from_yaml("smtp:\n  password: hunter2\n  port: 587\nflag: true\n")
            .unwrap();
        assert_eq!(c.get("smtp.password").as_deref(), Some("hunter2"));
        assert_eq!(c.get("smtp.port").as_deref(), Some("587"));
        assert_eq!(c.get("flag").as_deref(), Some("true"));
        assert_eq!(c.get("smtp"), None);
        assert_eq!(c.get("smtp.nope"), None);
        assert_eq!(format!("{c:?}"), "Credentials([secret])");
        assert!(Credentials::from_yaml("- a").is_err());
        assert!(Credentials::from_yaml("").unwrap().is_empty());
    }

    #[test]
    fn masks_by_value_by_key_and_in_uris() {
        let creds = Credentials::from_yaml("smtp:\n  password: hunter2\n").unwrap();
        let mut v = serde_json::json!({
            "mailer": {"smtp": {"auth": {"user": "bob", "password": "hunter2"}}, "from": "x"},
            "renamed": "hunter2",
            "auth": {"jwt": {"secret": "abc"}},
            "database": {"uri": "postgres://app:pw@db:5432/app?x=1", "plain": "sqlite://a.db"},
            "port": 5150, "empty_token": "",
        });
        mask(&mut v, &creds, &crate::config::Sources::default());
        assert_eq!(v["mailer"]["smtp"]["auth"]["password"], MASKED);
        assert_eq!(v["mailer"]["smtp"]["auth"]["user"], "bob");
        assert_eq!(v["renamed"], MASKED);
        assert_eq!(v["auth"]["jwt"]["secret"], MASKED);
        assert_eq!(
            v["database"]["uri"],
            "postgres://app:[secret]@db:5432/app?x=1"
        );
        assert_eq!(v["database"]["plain"], "sqlite://a.db");
        assert_eq!(v["port"], 5150);
        assert_eq!(v["empty_token"], "");
    }

    #[test]
    fn masks_more_shapes() {
        let creds = Credentials::from_yaml("db_pw: s3cr3t-long-value\n").unwrap();
        let mut v = serde_json::json!({
            "tokens": {"github": "x", "n": 5},
            "storage": {"access_key": "AKIA"},
            "notifications": {"headers": {"X-Any": "v"}, "webhook_url": "https://h/x"},
            "uri": "https://TOKEN@host/p",
            "u2": "https://h/p?password=abc&a=b",
            "built": "postgres://app:s3cr3t-long-value@db/x",
            "short": "port 5150",
            "weird": "postgres://app:pa?ssword@db/x",
            "cors": {"allow_credentials": true},
            "n": 4242, "dash": {"api-key": "k"},
        });
        mask(&mut v, &creds, &crate::config::Sources::default());
        assert_eq!(v["tokens"]["github"], MASKED);
        assert_eq!(v["tokens"]["n"], MASKED);
        assert_eq!(v["storage"]["access_key"], MASKED);
        assert_eq!(v["notifications"]["headers"]["X-Any"], MASKED);
        assert_eq!(v["notifications"]["webhook_url"], MASKED);
        assert_eq!(v["uri"], "https://[secret]@host/p");
        assert_eq!(v["u2"], "https://h/p?password=[secret]&a=b");
        assert_eq!(v["built"], "postgres://app:[secret]@db/x");
        assert_eq!(v["short"], "port 5150");
        assert_eq!(v["weird"], "postgres://app:[secret]@db/x");
        assert_eq!(v["cors"]["allow_credentials"], true);
        assert_eq!(v["dash"]["api-key"], MASKED);
    }

    #[test]
    fn overlapping_numeric_and_block_credentials_are_masked_whole() {
        let creds = Credentials::from_yaml(
            "a: hunter2abc\nb: hunter2abc-LONGTAIL\npin: 4242\nblock: |\n  line-one-secret\n",
        )
        .unwrap();
        let mut v = serde_json::json!({
            "x": "has hunter2abc-LONGTAIL inside", "port": 4242, "y": "line-one-secret"
        });
        mask(&mut v, &creds, &crate::config::Sources::default());
        assert_eq!(v["x"], "has [secret] inside");
        assert_eq!(v["port"], MASKED);
        assert_eq!(v["y"], MASKED);
    }

    #[test]
    fn a_missing_key_does_not_get_a_replacement_when_a_file_exists() {
        let dir = std::env::temp_dir().join(format!("loco-cred-nokey-{}", std::process::id()));
        let files = CredentialFiles::new(&dir, "credtest_env_92");
        files.ensure_key().unwrap();
        files.write("a: b\n").unwrap();
        std::fs::remove_file(&files.key).unwrap();
        assert!(files.ensure_key().is_err());
        assert!(files.load().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_round_trip_with_a_key_file() {
        let dir = std::env::temp_dir().join(format!("loco-cred-{}", std::process::id()));
        let files = CredentialFiles::new(&dir, "credtest_env_91");
        assert!(files.load().unwrap().is_empty());
        assert!(files.ensure_key().unwrap());
        assert!(!files.ensure_key().unwrap());
        files.write("token: abc\n").unwrap();
        assert_eq!(files.load().unwrap().get("token").as_deref(), Some("abc"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&files.key).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "key file must be owner-only");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
