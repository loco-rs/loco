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
//! ```rust,ignore (needs an app)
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
    sync::OnceLock,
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

    /// A key of the mapping `block` that is not in `known`.
    #[cfg(loco_db)]
    pub(crate) fn unknown_key(&self, block: &str, known: &[&str]) -> Option<String> {
        let keys = self.node(block)?.as_mapping()?.keys();
        keys.map(crate::config::key_text)
            .find(|key| !known.contains(&key.as_str()))
    }

    /// A key at the top that is a misspelling of `block`.
    #[cfg(loco_db)]
    pub(crate) fn misspelled(&self, block: &'static str) -> Option<String> {
        let keys: Vec<String> = self
            .tree
            .as_mapping()?
            .keys()
            .map(crate::config::key_text)
            .collect();
        crate::config::misspelled(&[], keys.iter(), &[block])
            .into_iter()
            .find_map(|found| found.path.into_iter().next())
    }

    /// Where the credentials hold one of `keys` without a block named `block`:
    /// under another name, or at the top, outside any block.
    #[cfg(loco_db)]
    pub(crate) fn elsewhere(&self, block: &str, keys: &[&str]) -> Option<String> {
        let top = self.tree.as_mapping()?;
        if top.contains_key(block) {
            return None;
        }
        top.iter().find_map(|(name, value)| {
            let name = crate::config::key_text(name);
            let inside = value.as_mapping();
            let lower = name.to_lowercase();
            let meant = lower.contains("encrypt")
                && (lower.contains("record") || lower.contains("active"))
                && inside.is_some_and(|inside| inside.contains_key("primary_key"));
            let held = meant
                || keys.contains(&name.as_str())
                || inside.is_some_and(|inside| keys.iter().any(|key| inside.contains_key(*key)));
            held.then_some(name)
        })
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
///   `postgres://user:[secret]@host/db`) and secret-named query parameters,
///   `sig` and `signature` among them, of any URL in the text;
/// - the password in a connection string (`host=db password=pw`,
///   `Server=db;Pwd=pw`) or in SQL (`ALTER ROLE app PASSWORD 'pw'`);
/// - the value of an option of a command that is named like a secret
///   (`--password pw`, `--api-token=t`).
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
        // A number or a flag of Loco's own settings, `server.port` for one, is no secret, and
        // neither is a text it knows. Any other text may hold one: a scheduled command does.
        let app_owned = path
            .first()
            .is_some_and(|section| section == "settings" || section == "initializers")
            || path.iter().rev().skip(1).any(|key| key == "headers")
            || (value.is_string() && !plain_setting(path));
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

/// Whether the text at `path`, a setting of Loco's own, is never a secret as a whole. A password
/// inside a URI is masked on its own.
fn plain_setting(path: &[String]) -> bool {
    const PLAIN: [&str; 24] = [
        "host",
        "hosts",
        "binding",
        "level",
        "format",
        "kind",
        "mode",
        "environment",
        "uri",
        "url",
        "endpoint",
        "bucket",
        "region",
        "root",
        "path",
        "dir",
        "filename_prefix",
        "schema",
        "domain",
        "client_id",
        "allow_origins",
        "trusted_origins",
        "trusted_proxies",
        "body_limit",
    ];
    let name = path
        .iter()
        .rev()
        .find(|key| key.parse::<usize>().is_err())
        .map_or("", String::as_str);
    path.first().is_none_or(|section| section != "scheduler") && PLAIN.contains(&name)
}

/// Whether `s` is one word of the kind a generator makes, or starts as the keys of well-known
/// services do: `sk_live_4eC39HqLyjWDarjt`, `AKIAIOSFODNN7EXAMPLE`.
fn looks_generated(s: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || "_-+/=.".contains(c);
    if s.contains("-----BEGIN") && s.contains("PRIVATE KEY") {
        return true;
    }
    if !s.chars().all(word) || s.starts_with(['/', '.']) {
        return false;
    }
    let of_a_service = [
        "sk_",
        "sk-",
        "rk_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "AKIA",
        "AIza",
        "whsec_",
    ];
    if s.len() >= 12 && of_a_service.iter().any(|start| s.starts_with(start)) {
        return true;
    }
    // Words change between letters, digits and capitals once or twice, random text all the time.
    let class = |c: u8| match c {
        b'a'..=b'z' => 1,
        b'A'..=b'Z' => 2,
        b'0'..=b'9' => 3,
        _ => 0,
    };
    let changes = s
        .as_bytes()
        .windows(2)
        .map(|pair| (class(pair[0]), class(pair[1])))
        .filter(|(a, b)| *a != 0 && *b != 0 && a != b)
        .count();
    // `RightmostXForwardedFor` is a name: a capital starts each of its words.
    let capitals = s.chars().filter(char::is_ascii_uppercase).count();
    let name = s.chars().all(|c| c.is_ascii_alphabetic()) && s.len() >= capitals * 4;
    s.len() >= 16 && changes >= 5 && !name
}

/// Services whose webhook URLs are secrets from their path on.
const WEBHOOK_HOSTS: [&str; 9] = [
    "hooks.slack.com",
    "hooks.slack-gov.com",
    "discord.com/api/webhooks",
    "discordapp.com/api/webhooks",
    "webhook.office.com",
    "logic.azure.com",
    "api.powerplatform.com",
    "api.telegram.org",
    "hooks.zapier.com",
];

/// Masks the generated words ([`looks_generated`]) inside `s`: those of a sentence or a command,
/// and the parts of a URL but for its host. Of the webhook URL of a well-known service, all after
/// the host goes.
pub(crate) fn mask_generated(s: &str) -> String {
    static WORD: OnceLock<regex::Regex> = OnceLock::new();
    WORD.get_or_init(|| {
        regex::Regex::new(r#"([A-Za-z][A-Za-z0-9+.-]*://)?[^\s"'`<>]+"#).expect("a valid pattern")
    })
    .replace_all(s, |found: &regex::Captures<'_>| {
        let Some(scheme) = found.get(1) else {
            return mask_parts(
                &found[0],
                &[':', ',', ';', '=', '@', '?', '&', '#', '(', ')'],
            );
        };
        let rest = &found[0][scheme.len()..];
        // The path of a file is no secret.
        if ["sqlite://", "sqlite3://", "file://"].contains(&scheme.as_str()) {
            return found[0].to_string();
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let (login, host) = authority
            .rsplit_once('@')
            .map_or((None, authority), |(login, host)| (Some(login), host));
        let login = login.map_or_else(String::new, |login| mask_parts(login, &[':']) + "@");
        let below = path.trim_start_matches('/').to_ascii_lowercase();
        let webhook = WEBHOOK_HOSTS.iter().any(|known| {
            let (known_host, prefix) = known.split_once('/').unwrap_or((known, ""));
            let host = host
                .split(':')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            (host == known_host || host.ends_with(&format!(".{known_host}")))
                && below.starts_with(prefix)
        });
        let path = if webhook && path.len() > 1 {
            format!("/{MASKED}")
        } else {
            mask_parts(path, &['/', '?', '&', '=', '#', ':', ',', ';', '@', '|'])
        };
        format!("{}{login}{host}{path}", scheme.as_str())
    })
    .into_owned()
}

/// `s` with each part between `separators` masked that looks generated.
fn mask_parts(s: &str, separators: &[char]) -> String {
    static ESCAPE: OnceLock<regex::Regex> = OnceLock::new();
    s.split_inclusive(separators)
        .map(|part| {
            let word = part.strip_suffix(separators).unwrap_or(part);
            // `%2B` stands for one character of the word.
            let plain = ESCAPE
                .get_or_init(|| regex::Regex::new("%[0-9A-Fa-f]{2}").expect("a valid pattern"))
                .replace_all(word, "-");
            if looks_generated(&plain) {
                format!("{MASKED}{}", &part[word.len()..])
            } else {
                part.to_string()
            }
        })
        .collect()
}

/// `Debug` of a section of the configuration, with its secrets masked as [`mask`] does.
pub(crate) fn masked_debug<T: serde::Serialize>(
    f: &mut std::fmt::Formatter<'_>,
    name: &str,
    section: &T,
) -> std::fmt::Result {
    let Ok(mut value) = serde_json::to_value(section) else {
        return write!(f, "{name} {{ .. }}");
    };
    walk(&mut value, false, None, &[]);
    write!(f, "{name} {value}")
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
        || matches!(
            last,
            "salt"
                | "pwd"
                | "pw"
                | "pass"
                | "pin"
                | "sk"
                | "bearer"
                | "pepper"
                | "hmac"
                | "sas"
                | "otp"
                | "totp"
        ))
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
        "passcode",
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
    // `server.timeouts.headers` is a number of milliseconds, not headers.
    let holds_headers = |k: &str| k == "headers" && (value.is_object() || value.is_array());
    let secret = secret_parent || key.is_some_and(|k| secret_key(k) || holds_headers(k));
    match value {
        Value::Object(map) => {
            // Whoever has a webhook's URL can post to it.
            let webhook = key.is_some_and(|k| k.contains("webhook"));
            for (k, v) in map.iter_mut() {
                walk(v, secret || (webhook && k == "url"), Some(k), known);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| walk(v, secret, key, known)),
        Value::String(s) => {
            if s.is_empty() {
                return;
            }
            // Whoever has a webhook's URL can post to it. `/hooks/shop` is a path of the app.
            let webhook = s.contains("://")
                && key.is_some_and(|k| k.to_ascii_lowercase().contains("webhook"));
            if secret || webhook || known.contains(s) || looks_generated(s) {
                *s = MASKED.to_string();
                return;
            }
            let uri = key.is_some_and(|k| {
                let k = k.to_ascii_lowercase();
                k.ends_with("uri") || k.ends_with("url")
            });
            let mut out = if uri {
                mask_uri_setting(s)
            } else {
                mask_passwords(s)
            };
            out = mask_generated(&out);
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

/// Masks the passwords written inside `s`: in a URI, a connection string, SQL
/// or a command.
pub(crate) fn mask_passwords(s: &str) -> String {
    let masked = mask_uri(s).unwrap_or_else(|| s.to_string());
    let is_uri = s.split_once("://").is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    if is_uri {
        return masked;
    }
    let masked = mask_keyword(&mask_options(&masked));
    // A sentence may hold a colon and an address.
    let malformed = (!s.contains(char::is_whitespace))
        .then(|| mask_malformed_uri(&masked))
        .flatten();
    malformed.unwrap_or_else(|| mask_parameters(&masked))
}

/// The secret parameters of the URLs inside a longer text.
fn mask_parameters(s: &str) -> String {
    static PARAMETER: OnceLock<regex::Regex> = OnceLock::new();
    PARAMETER
        .get_or_init(|| {
            regex::Regex::new(r#"([?&])([\w.-]+)=([^\s&#"'<>]+)"#).expect("a valid pattern")
        })
        .replace_all(s, |found: &regex::Captures<'_>| {
            if secret_parameter(&found[2]) {
                format!("{}{}={MASKED}", &found[1], &found[2])
            } else {
                found[0].to_string()
            }
        })
        .into_owned()
}

/// `--password pw`, `--api-token=t`, with or without quotes.
fn mask_options(s: &str) -> String {
    static OPTION: OnceLock<regex::Regex> = OnceLock::new();
    OPTION
        .get_or_init(|| {
            regex::Regex::new(
                r#"(^|[\s"'])--([A-Za-z][\w-]*)(=|\s+)("(?:\\.|[^"\\])*"|'[^']*'|[^\s"'-][^\s"']*)"#,
            )
            .expect("a valid pattern")
        })
        .replace_all(s, |found: &regex::Captures<'_>| {
            let name = found[2].to_ascii_lowercase();
            // `--password-file /run/pw` names a place.
            let other = ["file", "path", "stdin", "env"]
                .iter()
                .any(|end| name.ends_with(end));
            if secret_key(&name) && !other && !name.starts_with("no-") {
                format!("{}--{}{}{MASKED}", &found[1], &found[2], &found[3])
            } else {
                found[0].to_string()
            }
        })
        .into_owned()
}

/// Whether a parameter of a URL is a secret: `sig` and `X-Amz-Signature` let
/// whoever has the URL in.
fn secret_parameter(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    secret_key(name) || lower == "sig" || lower.ends_with("signature")
}

/// [`mask_passwords`] of a setting that holds a URI and nothing else.
fn mask_uri_setting(s: &str) -> String {
    let masked = mask_passwords(s);
    mask_malformed_uri(&masked).unwrap_or(masked)
}

/// Schemes whose URI has a password in front of a server's name.
const SERVERS: [&str; 10] = [
    "postgres",
    "postgresql",
    "mysql",
    "redis",
    "rediss",
    "valkey",
    "valkeys",
    "smtp",
    "smtps",
    "amqp",
];

/// `postgres:/user:pw@host` → `postgres:/[secret]@host`, for a URI that lacks its `://`: which part
/// of it is the password is a guess, so all that is before the last `@` goes, but a known scheme.
fn mask_malformed_uri(s: &str) -> Option<String> {
    let schemed = |scheme: &&str| {
        s.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
            && s[scheme.len()..].starts_with([':', '/'])
    };
    if s.contains("://") || ["sqlite", "sqlite3", "mailto", "acct"].iter().any(&schemed) {
        return None;
    }
    let (address, query) = s
        .split_once('?')
        .filter(|(_, query)| !query.contains('@'))
        .map_or((s, None), |(address, query)| (address, Some(query)));
    let scheme = SERVERS.iter().find(|scheme| schemed(scheme));
    let mut out = match address.rsplit_once('@') {
        Some((login, host)) if login.contains(':') => {
            let shown = scheme.map_or("", |scheme| {
                let rest = &login[scheme.len()..];
                let slashes = rest.strip_prefix(':').unwrap_or(rest);
                &login[..login.len() - slashes.trim_start_matches('/').len()]
            });
            format!("{shown}{MASKED}@{host}")
        }
        _ if scheme.is_some() && query.is_some() => address.to_string(),
        _ => return None,
    };
    if let Some(query) = query {
        out.push('?');
        out.push_str(&mask_query(query).unwrap_or_else(|| query.to_string()));
    }
    Some(out)
}

/// The query of a URI with the values of its secret parameters masked, if it has any.
fn mask_query(query: &str) -> Option<String> {
    let mut changed = false;
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if secret_parameter(key) => {
                changed = true;
                format!("{key}={MASKED}")
            }
            _ => pair.to_string(),
        })
        .collect();
    changed.then(|| pairs.join("&"))
}

/// `password=pw` as in a libpq connection string, `Pwd=pw;` as in others, and
/// `PASSWORD 'pw'` as in `ALTER ROLE`. Also the key of an encrypted SQLite database.
fn mask_keyword(s: &str) -> String {
    static KEYWORD: OnceLock<regex::Regex> = OnceLock::new();
    let keyword = KEYWORD.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:^|[^a-z0-9_?&])(?:[a-z0-9_]*(?:password|passwd|pwd)\s*(=)\s*|password\s+|attach\s[^;]*\skey\s+|pragma\s+(?:re)?key\s*=\s*)",
        )
        .expect("a valid pattern")
    });
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(found) = keyword.captures(rest) {
        let (before, value) = rest.split_at(found.get_match().end());
        out.push_str(before);
        let assigned = found.get(1).is_some();
        let len = match pair_len(before, value) {
            Some(len) if assigned => len,
            _ => password_len(value, assigned),
        };
        if len > 0 {
            out.push_str(MASKED);
        }
        rest = &value[len..];
    }
    out + rest
}

/// How many bytes the password at the start of `value` takes in a list with
/// semicolons (`Server=db;Pwd=a b;Database=app`), or `None` when it is in no
/// such list. A `;` ends it when another pair follows, or nothing.
fn pair_len(before: &str, value: &str) -> Option<usize> {
    static NEXT: OnceLock<regex::Regex> = OnceLock::new();
    if value.starts_with('\'') {
        return None;
    }
    if let Some(quoted) = value.strip_prefix('"') {
        return Some(quoted.find('"').map_or(value.len(), |end| end + 2));
    }
    let next = NEXT
        .get_or_init(|| regex::Regex::new(r";\s*(?:\w[\w .-]*=|$)").expect("a valid pattern"))
        .find(value)
        .map(|found| found.start());
    next.or_else(|| before.contains(';').then_some(value.len()))
}

/// How many bytes of `s` the password at its start takes. Without `assigned`,
/// an SQL literal; otherwise a bare word counts too.
fn password_len(s: &str, assigned: bool) -> usize {
    // `$tag$ .. $tag$`
    if let Some(tag) = s
        .strip_prefix('$')
        .and_then(|after| after.split_once('$'))
        .map(|(tag, _)| tag)
        .filter(|tag| tag.chars().all(|c| c.is_alphanumeric() || c == '_'))
    {
        let quote = format!("${tag}$");
        return s[quote.len()..]
            .find(&quote)
            .map_or(s.len(), |end| end + 2 * quote.len());
    }
    let escape = s.starts_with(['e', 'E']);
    let prefix = ["U&", "u&", "E", "e", ""]
        .into_iter()
        .find(|p| s.strip_prefix(p).is_some_and(|s| s.starts_with('\'')));
    if let Some(prefix) = prefix {
        // A quote inside is doubled, or behind a backslash where that escapes.
        let start = prefix.len() + 1;
        let mut chars = s[start..].char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' if assigned || escape => {
                    chars.next();
                }
                '\'' if chars.peek().is_some_and(|(_, next)| *next == '\'') => {
                    chars.next();
                }
                '\'' => return start + at + 1,
                _ => {}
            }
        }
        return s.len();
    }
    if assigned {
        s.find(char::is_whitespace).unwrap_or(s.len())
    } else {
        0
    }
}

/// Where the userinfo of `rest`, a URI after its `scheme://`, ends: the index
/// of its `@`. A password that should have been percent-encoded may hold any
/// character, so when in doubt the longer reading wins.
fn userinfo_end(scheme: &str, rest: &str) -> Option<usize> {
    let last = rest.rfind('@')?;
    let web = ["http", "https", "ws", "wss"].contains(&scheme);
    let authority = rest.split('/').next().unwrap_or_default();
    if let Some(at) = authority.rfind('@') {
        // An `@` in a path or a query is common on the web, and nowhere else.
        return Some(if web { at } else { last });
    }
    if SERVERS.contains(&scheme) && rest[..last].contains(':') && !rest.contains('?') {
        return Some(last);
    }
    // No `@` before the first `/`: a path that holds one (`h/@scope`), unless
    // what follows the `:` is no port and so the start of a password.
    let (_, port) = host_and_port(rest)?;
    (!web || !port).then_some(last)
}

/// What is before the `:` of the first part of `rest`, a URI after its `scheme://`, and whether a port
/// follows it.
fn host_and_port(rest: &str) -> Option<(&str, bool)> {
    let head = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, after) = head.split_once(':').filter(|_| !head.starts_with('['))?;
    let port = !after.is_empty() && after.bytes().all(|b| b.is_ascii_digit());
    Some((host, port))
}

/// `scheme://user:pw@host/..` → `scheme://user:[secret]@host/..`,
/// `https://TOKEN@host` → `https://[secret]@host`, and secret-named query
/// parameters (`?password=..`).
fn mask_uri(s: &str) -> Option<String> {
    let (scheme, rest) = s.split_once("://")?;
    let userinfo = userinfo_end(scheme, rest);
    if userinfo.is_none()
        && SERVERS.contains(&scheme)
        && let Some((user, false)) = host_and_port(rest)
    {
        // `user:pw` and no `@`: where the password ends is not known.
        return Some(format!("{scheme}://{user}:{MASKED}"));
    }
    let mut changed = userinfo.is_some();
    let mut out = userinfo.map_or_else(
        || rest.to_string(),
        |at| {
            let (userinfo, host) = (&rest[..at], &rest[at + 1..]);
            let user = userinfo.split_once(':').map(|(user, _)| format!("{user}:"));
            format!("{}{MASKED}@{host}", user.unwrap_or_default())
        },
    );
    if let Some((base, query)) = out.split_once('?')
        && let Some(query) = mask_query(query)
    {
        changed = true;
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
    /// When a key is found but is not 64 hex characters, or its file cannot be
    /// read.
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
        // The file is encrypted and committed: like any other file, whoever
        // runs the app may read it.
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

    #[test]
    fn a_passcode_or_a_pepper_is_named_like_a_secret() {
        for key in [
            "passcode",
            "door_passcode",
            "otp",
            "totp",
            "pepper",
            "hmac",
            "sas",
        ] {
            assert!(secret_key(key), "{key}");
        }
        for key in ["hmac_algorithm", "otp_length", "saskia", "salt_rounds"] {
            assert!(!secret_key(key), "{key}");
        }
    }

    #[test]
    fn a_generated_word_is_masked_wherever_it_stands() {
        for (text, shown) in [
            (
                "https://hooks.slack.com/services/team/channel/not-a-real-key",
                "https://hooks.slack.com/[secret]",
            ),
            (
                "https://discord.com/api/webhooks/123456789012345678/short",
                "https://discord.com/[secret]",
            ),
            (
                "https://acme.webhook.office.com/webhookb2/abc/IncomingWebhook/def",
                "https://acme.webhook.office.com/[secret]",
            ),
            (
                "https://api.telegram.org/bot123456:not-a-real-token/sendMessage",
                "https://api.telegram.org/[secret]",
            ),
            (
                "https://ci.example.com/hook/a1B2c3D4e5F6g7H8i9J0?room=ops",
                "https://ci.example.com/hook/[secret]?room=ops",
            ),
            (
                "https://ci.example.com/hook/a1B2c3D4%2Be5F6g7H8i9J0",
                "https://ci.example.com/hook/[secret]",
            ),
            (
                "https://ci.example.com/?u=a1B2c3D4e5F6g7H8i9J0&room=ops#x",
                "https://ci.example.com/?u=[secret]&room=ops#x",
            ),
            (
                "https://a1B2c3D4e5F6g7H8i9J0@errors.example.com/42",
                "https://[secret]@errors.example.com/42",
            ),
            (
                "curl -H 'X-Shop: a1B2c3D4e5F6g7H8i9J0' https://example.com/ping",
                "curl -H 'X-Shop: [secret]' https://example.com/ping",
            ),
            (
                "curl -d x https://hooks.slack.com/services/T01/B01/abc",
                "curl -d x https://hooks.slack.com/[secret]",
            ),
        ] {
            assert_eq!(mask_generated(text), shown);
        }
        for plain in [
            "https://discord.com/invite/loco",
            "https://hooks.slack.com/",
            "https://d1a2b3c4e5f6g7.cloudfront.net/assets/app-2024.js",
            "https://example.com/docs/getting-started-2024-edition?page=2&sort=created_at",
            "postgres://loco:[secret]@localhost:5432/shop_production?sslmode=require",
            "sqlite:///tmp/a1B2c3D4e5F6g7H8i9J0/shop.sqlite?mode=rwc",
            "/srv/a1B2c3D4e5F6g7H8i9J0/uploads",
            "cargo run -- task send_weekly_report since:2024-01-01",
            "RightmostXForwardedFor",
            "0 */5 * * * *",
        ] {
            assert_eq!(mask_generated(plain), plain);
        }
    }

    #[test]
    fn a_webhook_url_is_masked_under_a_key_named_like_one() {
        let credentials = Credentials::from_yaml("").unwrap();
        let mut value = serde_json::json!({
            "slack_webhook": "https://chat.internal/in/ops",
            "webhooks": ["https://chat.internal/in/dev"],
            "webhook_path": "/hooks/shop",
        });
        mask(&mut value, &credentials, &crate::config::Sources::default());
        assert_eq!(
            value,
            serde_json::json!({
                "slack_webhook": MASKED, "webhooks": [MASKED], "webhook_path": "/hooks/shop",
            })
        );
    }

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
    fn a_password_is_masked_whatever_it_holds_and_however_it_is_written() {
        for uri in [
            "postgres://app:Zq/9vXsecret@db:5432/app",
            "postgres://app:Zq/9v@Xsecret@db:5432/app",
            "postgres://app:9vX?a=b/secret@db:5432/app",
            "postgres://app:9vX#a/secret@db:5432/app",
        ] {
            assert_eq!(shown(uri), "postgres://app:[secret]@db:5432/app", "{uri}");
        }
        assert_eq!(
            shown("redis://:Zq/9vXsecret@localhost:6379/0"),
            "redis://:[secret]@localhost:6379/0"
        );
        for (text, masked) in [
            (
                "host=localhost user=loco password=9vXsecret dbname=app",
                "host=localhost user=loco password=[secret] dbname=app",
            ),
            (
                r"host=localhost password = '9v X\'secret' user=loco",
                "host=localhost password = [secret] user=loco",
            ),
            (
                "ALTER ROLE app PASSWORD '9v''Xsecret'; SET search_path = 'app'",
                "ALTER ROLE app PASSWORD [secret]; SET search_path = 'app'",
            ),
            (
                "create user app with password E'9v\\'Xsecret' login",
                "create user app with password [secret] login",
            ),
            (
                "ATTACH 'a.db' AS a KEY 'sunflower river'; PRAGMA cache_size = 1",
                "ATTACH 'a.db' AS a KEY [secret]; PRAGMA cache_size = 1",
            ),
            ("PRAGMA key = 'sunflower river'", "PRAGMA key = [secret]"),
            (
                "ALTER ROLE app PASSWORD $x$9vXsecret$x$",
                "ALTER ROLE app PASSWORD [secret]",
            ),
        ] {
            assert_eq!(shown(text), masked);
        }
        for plain in [
            "ALTER ROLE app PASSWORD NULL",
            "SET password_encryption = 'scram-sha-256'",
            "PRAGMA foreign_keys = ON",
            "Set a password for the app",
            "https://example.com/@scope/a",
            "https://example.com/a?mail=a@b.example",
        ] {
            assert_eq!(shown(plain), plain);
        }
    }

    #[test]
    fn a_secret_is_masked_in_a_connection_string_a_url_and_a_command() {
        for (text, masked) in [
            ("Server=db;Pwd=x", "Server=db;Pwd=[secret]"),
            (
                "Server=db;Password=a b@c:d;Database=app",
                "Server=db;Password=[secret];Database=app",
            ),
            (
                "Pwd=\"a;b\";Server=db;Uid=app",
                "Pwd=[secret];Server=db;Uid=app",
            ),
            (
                "PGPASSWORD=x pg_dump app",
                "PGPASSWORD=[secret] pg_dump app",
            ),
            (
                "https://h.example/a?sv=1&sig=x%2F&b=c",
                "https://h.example/a?sv=1&sig=[secret]&b=c",
            ),
            (
                "https://h.example/a?X-Amz-Signature=x",
                "https://h.example/a?X-Amz-Signature=[secret]",
            ),
            (
                "copy https://h.example/a?b=c https://h.example/b?token=x -v",
                "copy https://h.example/a?b=c https://h.example/b?token=[secret] -v",
            ),
            (
                "curl 'https://h.example/a?b=c&token=x' -o a",
                "curl 'https://h.example/a?b=c&token=[secret]",
            ),
            ("backup --password x", "backup --password [secret]"),
            (
                "backup --password=x --to s3",
                "backup --password=[secret] --to s3",
            ),
            (
                "backup --api-token 'x y' -v",
                "backup --api-token [secret] -v",
            ),
        ] {
            assert_eq!(shown(text), masked);
        }
        for plain in [
            "backup --password-file /run/pw --to s3",
            "backup --no-password --to s3",
            "backup --password --to s3",
            "reset the password; then send a token to the user",
            "Use --help for a list",
            "https://h.example/a?design=x&page=2",
            "PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL",
        ] {
            assert_eq!(shown(plain), plain);
        }
        let mut v = serde_json::json!({ "bearer": "x", "location": { "from": "Bearer" } });
        let sources = crate::config::Sources::default();
        mask(&mut v, &Credentials::default(), &sources);
        assert_eq!(v["bearer"], MASKED);
        assert_eq!(v["location"]["from"], "Bearer");
    }

    /// `scheme:/` for `scheme://`, and other slips: the server may still take such a URL, and what
    /// is printed must not show its password.
    #[test]
    fn the_password_of_a_malformed_url_is_masked() {
        for (uri, masked) in [
            (
                "postgres:/app:PW@localhost/b",
                "postgres:/[secret]@localhost/b",
            ),
            (
                "postgres:app:P@W@localhost/b",
                "postgres:[secret]@localhost/b",
            ),
            ("postgres//u:PW@host/db", "postgres//[secret]@host/db"),
            ("u:PW@host/db", "[secret]@host/db"),
            (":PW@host/0", "[secret]@host/0"),
            ("//u:PW@host/db", "[secret]@host/db"),
            ("redis:/:PW@host/0", "redis:/[secret]@host/0"),
            ("smtp:u:PW@host", "smtp:[secret]@host"),
            ("postgres:///u:PW@host/db", "postgres:///u:[secret]@host/db"),
            ("postgres://u:PW/host/db", "postgres://u:[secret]"),
            ("redis://:PW", "redis://:[secret]"),
            (
                "postgres:/h/db?password=PW&a=b",
                "postgres:/h/db?password=[secret]&a=b",
            ),
        ] {
            assert_eq!(shown(uri), masked);
        }
        for plain in [
            "sqlite::memory:",
            "sqlite:db/a@b.sqlite",
            "sqlite://c:/app.sqlite?mode=rwc",
            "postgres://db:5432/app",
            "postgres://db/app",
            "redis://[::1]:6379/0",
            "Ann: a line about ann@example.com",
            "ann@example.com",
            "mailto:ann@example.com",
            "git@example.com:app/app.git",
        ] {
            assert_eq!(shown(plain), plain);
        }
        // Under the key of a URI nothing else is meant, whatever the password holds.
        for key in ["uri", "replica_uri", "redis_uri", "url"] {
            let mut v = serde_json::json!({ key: "postgres:/app:P W@localhost/b" });
            let sources = crate::config::Sources::default();
            mask(&mut v, &Credentials::default(), &sources);
            assert_eq!(v[key], "postgres:/[secret]@localhost/b");
        }
    }

    /// `text` as `config show` prints it, under a key that tells nothing.
    fn shown(text: &str) -> String {
        let mut v = serde_json::json!({ "x": text });
        let sources = crate::config::Sources::default();
        mask(&mut v, &Credentials::default(), &sources);
        v["x"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_webhook_url_is_a_secret_and_a_timeout_is_not() {
        let mut v = serde_json::json!({
            "notifications": {
                "webhook": {"url": "https://hooks.example.com/services/9vXsecret"},
                "slack": {"webhook_url": "https://hooks.example.com/services/9vXsecret"},
            },
            "server": {"host": "https://example.com", "timeouts": {"headers": 30000}},
            "mailer": {"defaults": {"headers": {"X-Any": 1}}},
        });
        let sources = crate::config::Sources::default();
        mask(&mut v, &Credentials::default(), &sources);
        assert_eq!(v["notifications"]["webhook"]["url"], MASKED);
        assert_eq!(v["notifications"]["slack"]["webhook_url"], MASKED);
        assert_eq!(v["server"]["host"], "https://example.com");
        assert_eq!(v["server"]["timeouts"]["headers"], 30000);
        assert_eq!(v["mailer"]["defaults"]["headers"]["X-Any"], MASKED);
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
    fn a_file_that_cannot_be_read_is_named() {
        let dir = std::env::temp_dir().join(format!("loco-cred-named-{}", std::process::id()));
        let files = CredentialFiles::new(&dir, "credtest_env_93");
        // A folder in its place: unreadable for every user, root too.
        std::fs::create_dir_all(&files.key).unwrap();
        let err = files.read_key().unwrap_err().to_string();
        assert!(err.contains("credtest_env_93.key"), "{err}");
        std::fs::create_dir_all(&files.encrypted).unwrap();
        let err = files.load().unwrap_err().to_string();
        assert!(err.contains("credtest_env_93.yml.enc"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_section_of_the_configuration_shows_a_secret() {
        fn shown<T: serde::de::DeserializeOwned + std::fmt::Debug>(yaml: &str) -> String {
            let section: T = serde_yaml::from_str(yaml).unwrap();
            format!("{section:?}")
        }
        use crate::config;
        let sections = [
            shown::<config::Database>(
                "{ uri: 'postgres://me:hunter2@db/app', replica_uri: 'postgres://me:hunter2@r/app', enable_logging: false, min_connections: 1, max_connections: 1, connect_timeout: 1, idle_timeout: 1 }",
            ),
            shown::<config::RedisCacheConfig>("{ uri: 'redis://:hunter2@cache', max_size: 1 }"),
            shown::<config::RedisQueueConfig>("{ uri: 'redis://:hunter2@queue' }"),
            shown::<config::SessionConfig>("{ secret: hunter2, redis_uri: 'redis://:hunter2@s' }"),
            shown::<config::JWT>("{ secret: hunter2, expiration: 1 }"),
            shown::<config::OAuthProviderConfig>("{ client_id: me, client_secret: hunter2 }"),
            shown::<config::MailerAuth>("{ user: me, password: hunter2 }"),
        ];
        for shown in sections {
            assert!(!shown.contains("hunter2"), "{shown}");
            assert!(shown.contains(MASKED), "{shown}");
        }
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

            // Whoever deploys and whoever runs the app may differ: the
            // encrypted file has the permissions of any other file.
            let plain = dir.join("plain");
            std::fs::write(&plain, "").unwrap();
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&files.encrypted), mode(&plain));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
