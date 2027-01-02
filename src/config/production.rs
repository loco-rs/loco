//! What production refuses to start with.
//!
//! A secret that is missing, public or easy to guess lets anyone sign their
//! own session, and an empty host list accepts any `Host` header. Neither shows
//! in development, so the app does not start instead.
//! [`refuse_unsafe`] is the check at start; `cargo loco doctor` lists the same
//! [`problems`], and the [`warnings`] that a start logs.

use std::{collections::BTreeSet, fs, path::Path};

#[cfg(feature = "auth")]
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};

use super::{template, AuthStrategy, CacheConfig, Config};
use crate::{
    controller::middleware::{
        content_security_policy, host_authorization, limit_payload::DefaultBodyLimitKind,
        MiddlewareLayer,
    },
    environment::Environment,
    Error, Result,
};

/// The shortest secret production takes, in characters.
const MIN_SECRET: usize = 32;

/// The fewest different characters in a secret. 32 random hex digits have
/// about 14.
const MIN_VARIETY: usize = 8;

/// Words of a secret that somebody wrote, without case and punctuation.
/// Random text does not contain them.
const PLACEHOLDERS: [&str; 26] = [
    "changeme",
    "changethis",
    "placeholder",
    "donotuse",
    "development",
    "testonly",
    "insecure",
    "notasecret",
    "yoursecret",
    "supersecret",
    "password",
    "example",
    "secretkey",
    "sessionsecret",
    "jwtsecret",
    "bitsecret",
    "thisisa",
    "replace",
    "generate",
    "openssl",
    "mysecret",
    "yourkey",
    "fillmein",
    "setthis",
    "qwerty",
    "asdfgh",
];

/// The marks around what a shell or a template would have filled in, had it run.
const BLANKS: [(&str, char); 4] = [("$(", ')'), ("${", '}'), ("{{", '}'), ("%(", ')')];

const GENERATE: &str = "Generate one with `openssl rand -hex 64`";

/// The secrets that the development and test configs next to the production
/// one hold. They are in the repository, so production cannot use them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevelopmentSecrets(BTreeSet<String>);

impl DevelopmentSecrets {
    /// Reads them from the config folder. A file that is not there or does not
    /// parse has none.
    pub fn in_folder(folder: &Path) -> Self {
        let mut secrets = BTreeSet::new();
        for name in ["development", "test"] {
            for file in [format!("{name}.yaml"), format!("{name}.local.yaml")] {
                let Some(config) = fs::read_to_string(folder.join(file))
                    .ok()
                    .and_then(|content| template::render_defaults(&content).ok())
                    .and_then(|text| serde_yaml::from_str::<serde_yaml::Value>(&text).ok())
                else {
                    continue;
                };
                for section in ["session", "jwt"] {
                    let secret = config
                        .get("auth")
                        .and_then(|auth| auth.get(section))
                        .and_then(|section| section.get("secret"))
                        .and_then(serde_yaml::Value::as_str);
                    secrets.extend(
                        secret
                            .filter(|secret| !secret.trim().is_empty())
                            .map(ToString::to_string),
                    );
                }
            }
        }
        Self(secrets)
    }
}

/// Fails in production when the config has any of the [`problems`].
///
/// # Errors
///
/// Names every setting to change.
pub fn refuse_unsafe(config: &Config, environment: &Environment) -> Result<()> {
    if *environment != Environment::Production {
        return Ok(());
    }
    let problems = problems(config);
    if problems.is_empty() {
        return Ok(());
    }
    Err(Error::Message(format!(
        "the production configuration is unsafe:\n   {}",
        problems.join("\n   ")
    )))
}

/// Every setting that production refuses, one sentence each. They do not quote
/// a value.
pub fn problems(config: &Config) -> Vec<String> {
    let mut problems = Vec::new();
    let auth = config.auth.as_ref();

    problems.extend(session_secret_problem(config));

    let jwt = auth.and_then(|auth| auth.jwt.as_ref());
    let takes_jwt = auth
        .and_then(|auth| auth.strategies.as_ref())
        .is_some_and(|strategies| strategies.contains(&AuthStrategy::Jwt));
    if jwt.is_some() || takes_jwt {
        let secret = jwt.map(|jwt| jwt.secret.as_str());
        problems.extend(
            secret_problem(
                "auth.jwt.secret",
                "JWT_SECRET",
                secret,
                &config.development_secrets,
            )
            .or_else(|| jwt_encoding_problem(secret?)),
        );
    }

    #[cfg(loco_db)]
    problems.extend(encryption_key_problems(config));
    problems.extend(shared_secret_problems(config));

    let any_host = "write `hosts: [\"*\"]` to accept any host on purpose";
    match &config.server.hosts {
        Some(hosts) if hosts.iter().all(|host| host.trim().is_empty()) => problems.push(format!(
            "server.hosts is empty, so any Host header would be accepted. List the app's hosts, \
             or {any_host}."
        )),
        None if host_authorization::own_host(&config.server.host).is_none() => {
            problems.push(format!(
                "server.hosts is not set and server.host names no public host, so any Host \
                 header would be accepted. Set server.host to the app's public URL, list its \
                 hosts in server.hosts, or {any_host}."
            ));
        }
        Some(hosts) => problems.extend(
            hosts
                .iter()
                .filter_map(|entry| host_authorization::entry_problem(entry)),
        ),
        None => {}
    }

    // Each fails where the middleware is built too, in any environment.
    let middlewares = &config.server.middlewares;
    let headers = middlewares.secure_headers.as_ref();
    problems.extend(
        headers
            .filter(|headers| headers.enable)
            .and_then(|headers| headers.as_headers().err())
            .map(|err| err.to_string()),
    );
    let csp = content_security_policy::Middleware::new(config.server.csp.clone());
    problems.extend(csp.step().err().map(|err| err.to_string()));
    let cors = middlewares.cors.as_ref();
    problems.extend(
        cors.filter(|cors| cors.enable)
            .and_then(|cors| cors.cors().err())
            .map(|err| err.to_string()),
    );
    problems
}

/// Log `warning`, or write it to the standard error when the log leaves warnings
/// out: a start with a protection off is never silent.
pub fn warn_at_start(warning: &str) {
    if tracing::enabled!(tracing::Level::WARN) {
        tracing::warn!("{warning}");
    } else {
        eprintln!("warning: {warning}");
    }
}

/// Settings that turn a protection off on purpose, one sentence each: the app
/// starts with them, and says so.
pub fn warnings(config: &Config) -> Vec<String> {
    let mut warnings = Vec::new();
    for host in config.server.hosts.iter().flatten() {
        if let Some(effect) = host_authorization::too_wide(host) {
            warnings.push(format!(
                "{effect}: `server.hosts` lists `{}`. List the app's hosts instead, unless a \
                 proxy in front of it checks the header.",
                host.trim()
            ));
        }
    }

    // Another site can use a session cookie, not a token.
    let signs_in_with_a_cookie = config.auth.as_ref().is_some_and(|auth| {
        auth.session.is_some()
            && auth
                .strategies
                .as_ref()
                .is_none_or(|strategies| strategies.contains(&AuthStrategy::Session))
    });
    let forgery_protection = config.server.middlewares.forgery_protection.as_ref();
    if signs_in_with_a_cookie && forgery_protection.is_some_and(|check| !check.enable) {
        warnings.push(
            "another site can post as a signed-in user: \
             `server.middlewares.forgery_protection` has `enable: false`. Remove that line, and \
             list paths for other sites under `exempt`. If the app takes only tokens, write \
             `auth.strategies: [jwt]`, without `session`."
                .to_string(),
        );
    }
    if let Some(session) = config.auth.as_ref().and_then(|auth| auth.session.as_ref())
        && session.secure == Some(false)
    {
        warnings.push(
            "a browser sends the session cookie over plain HTTP too, where others can read it: \
             `auth.session.secure` is `false`. Remove that line."
                .to_string(),
        );
    }
    if config.auth.is_some() && matches!(config.cache, CacheConfig::Null) {
        warnings.push(
            "a password can be guessed without a limit: rate limits count in the cache, and \
             `cache` is missing or has `kind: Null`. Set `cache.kind` to one that every instance \
             shares, such as `Database`."
                .to_string(),
        );
    }
    let headers = config.server.middlewares.secure_headers.as_ref();
    let none = headers.and_then(
        |headers| match (headers.enable, headers.protects_nothing()) {
            (false, _) => Some("enable: false"),
            (true, true) => Some("preset: empty"),
            (true, false) => None,
        },
    );
    if let Some(line) = none {
        warnings.push(format!(
            "responses have no security headers: `server.middlewares.secure_headers` has \
             `{line}`. Remove that line, unless a proxy in front of the app sets them."
        ));
    }
    if headers.is_some_and(|headers| headers.enable && headers.turns_hsts_off()) {
        warnings.push(
            "browsers are told to forget that the app is on https: \
             `server.middlewares.secure_headers.overrides` has `max-age=0` for \
             `Strict-Transport-Security`. Write a longer time, unless the app leaves https."
                .to_string(),
        );
    }
    let limit = config.server.middlewares.limit_payload.as_ref();
    if limit.is_some_and(|limit| matches!(limit.body_limit, DefaultBodyLimitKind::Disable)) {
        warnings.push(
            "a request body can be of any size: `server.middlewares.limit_payload.body_limit` is \
             `disable`. Set the largest size the app takes, unless a proxy in front of it has a \
             limit."
                .to_string(),
        );
    }
    warnings
}

/// The secrets shared with another service that still hold the text of an
/// example. The service chooses them, so their length is not checked, and an
/// empty one turns off what uses it.
fn shared_secret_problems(config: &Config) -> Vec<String> {
    let webhooks = config
        .webhooks
        .iter()
        .map(|(name, webhook)| (format!("webhooks.{name}.secret"), webhook.secret.as_str()));
    let oauth = config.auth.as_ref().and_then(|auth| auth.oauth.as_ref());
    let clients = oauth.iter().flat_map(|oauth| {
        oauth.providers.iter().map(|(name, provider)| {
            (
                format!("auth.oauth.providers.{name}.client_secret"),
                provider.client_secret.as_str(),
            )
        })
    });
    let webhook = config
        .notifications
        .as_ref()
        .and_then(|notifications| notifications.webhook.as_ref());
    let webhook = webhook.and_then(|webhook| {
        let secret = webhook.secret.as_deref()?;
        Some(("notifications.webhook.secret".to_string(), secret))
    });
    webhooks
        .chain(clients)
        .chain(webhook)
        .filter_map(|(key, secret)| {
            let problem = written_by_hand(secret.trim(), &config.development_secrets)?;
            Some(format!(
                "{key} {problem}. Set it to the secret that the other service has."
            ))
        })
        .collect()
}

/// What is wrong with `auth.session.secret`, for production.
pub fn session_secret_problem(config: &Config) -> Option<String> {
    let secret = config
        .auth
        .as_ref()
        .and_then(|auth| auth.session.as_ref())
        .and_then(|session| session.secret.as_deref());
    // Without the `auth` feature there is no cookie to sign.
    if cfg!(not(feature = "auth")) && secret.is_none() {
        return None;
    }
    secret_problem(
        "auth.session.secret",
        "SESSION_SECRET",
        secret,
        &config.development_secrets,
    )
}

/// A secret the JWT signer cannot decode. Every sign-in would answer `500`.
#[cfg(feature = "auth")]
fn jwt_encoding_problem(secret: &str) -> Option<String> {
    crate::auth::jwt::decode_secret(secret).err().map(|_| {
        advice(
            "auth.jwt.secret",
            "JWT_SECRET",
            "is not valid base64 on one line, so no token could be signed",
        )
    })
}

/// Without the `auth` feature nothing signs a token.
#[cfg(not(feature = "auth"))]
const fn jwt_encoding_problem(_secret: &str) -> Option<String> {
    None
}

/// What is wrong with the secret at `key`, and how to set it.
fn secret_problem(
    key: &str,
    variable: &str,
    secret: Option<&str>,
    development: &DevelopmentSecrets,
) -> Option<String> {
    weakness(secret.unwrap_or_default(), development).map(|problem| advice(key, variable, &problem))
}

/// Why `secret` is none, or `None` when it looks random.
fn weakness(secret: &str, development: &DevelopmentSecrets) -> Option<String> {
    let secret = secret.trim();
    if secret.is_empty() {
        return Some("is not set".to_string());
    }
    if let Some(problem) = written_by_hand(secret, development) {
        return Some(problem.to_string());
    }
    if secret.chars().count() < MIN_SECRET {
        return Some(format!("is shorter than {MIN_SECRET} characters"));
    }
    if let Some(problem) = easy_to_guess(secret) {
        return Some(problem.to_string());
    }
    let text = text_in_base64(secret)?;
    let text = text.trim();
    written_by_hand(text, development)
        .or_else(|| easy_to_guess(text))
        .map(|problem| format!("{problem}, once decoded from base64"))
}

/// Why `secret` is a text that somebody wrote or published.
fn written_by_hand(secret: &str, development: &DevelopmentSecrets) -> Option<&'static str> {
    let words: String = secret
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if secret == super::DEV_SESSION_SECRET {
        Some(
            "is not set to a secret of the app: it is the one Loco uses in development, which is \
             public",
        )
    } else if development.0.contains(secret) {
        Some("is the secret of the development or test config, which is not secret")
    } else if left_unfilled(secret) {
        Some("is text that a shell or a template should have filled in")
    } else if PLACEHOLDERS.iter().any(|word| words.contains(word)) || says_todo(secret) {
        Some("is a placeholder or a development secret, not a random one")
    } else {
        None
    }
}

/// Why `secret` is long enough and still no random text.
fn easy_to_guess(secret: &str) -> Option<&'static str> {
    let variety = secret.chars().collect::<BTreeSet<_>>().len();
    if variety < MIN_VARIETY || repeats(secret) {
        Some("repeats a few characters, so it is easy to guess")
    } else if counts_up(secret) {
        Some("is mostly characters in order, such as `abcdef` or `123456`, so it is easy to guess")
    } else {
        None
    }
}

/// The text that `secret` is the base64 of. Random bytes are no text, so the
/// base64 of a random key has none.
#[cfg(feature = "auth")]
fn text_in_base64(secret: &str) -> Option<String> {
    let standard: String = secret
        .trim_end_matches('=')
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let bytes = STANDARD_NO_PAD.decode(standard).ok()?;
    String::from_utf8(bytes)
        .ok()
        .filter(|text| text.chars().all(|c| !c.is_control() || c.is_whitespace()))
}

/// Without the `auth` feature no secret is read as base64.
#[cfg(not(feature = "auth"))]
const fn text_in_base64(_secret: &str) -> Option<String> {
    None
}

/// Whether `secret` is a command or a variable that nothing filled in, such as
/// `$(openssl rand -hex 64)`, `${SECRET}` or `<your key>`. A random password can
/// hold the punctuation, so there has to be a name inside it.
fn left_unfilled(secret: &str) -> bool {
    let named = |rest: &str, closing: char| {
        let Some((inside, _)) = rest.split_once(closing) else {
            return false;
        };
        let inside = inside.trim();
        inside.chars().take_while(char::is_ascii_alphabetic).count() >= 3
            && inside
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " _-./:|'\"".contains(c))
    };
    BLANKS.iter().any(|(opening, closing)| {
        secret
            .match_indices(opening)
            .any(|(at, _)| named(&secret[at + opening.len()..], *closing))
    }) || (secret.starts_with('<') && secret.ends_with('>'))
}

/// Whether one of the words of `secret` is `todo` or the like. They are too
/// short to look for inside random text.
fn says_todo(secret: &str) -> bool {
    secret
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            ["todo", "fixme", "tbd", "dummy"]
                .iter()
                .any(|placeholder| word.eq_ignore_ascii_case(placeholder))
        })
}

/// Whether most characters of `secret` come right after, or right before, the
/// one next to them. In random hex digits about one in eight does.
fn counts_up(secret: &str) -> bool {
    let text: Vec<u32> = secret.chars().map(u32::from).collect();
    let in_order = text
        .windows(2)
        .filter(|pair| pair[0].abs_diff(pair[1]) == 1)
        .count();
    in_order * 5 > text.len() * 3
}

/// Whether `secret` is one short text over and over.
fn repeats(secret: &str) -> bool {
    let text: Vec<char> = secret.chars().collect();
    (1..MIN_SECRET.min(text.len() / 2 + 1))
        .any(|period| text.iter().zip(&text[period..]).all(|(a, b)| a == b))
}

/// The keys of `#[encrypts]` columns that are no secret: those in the
/// credentials, else `LOCO_MASTER_KEY`.
#[cfg(loco_db)]
fn encryption_key_problems(config: &Config) -> Vec<String> {
    use crate::credentials::MASTER_KEY_VAR;

    let mut problems = Vec::new();
    let mut set = false;
    for (name, in_use) in [
        ("primary_key", "to replace one in use, rotate it"),
        (
            "deterministic_key",
            "one in use cannot be rotated: write its columns again under the new key",
        ),
    ] {
        let name = format!("active_record_encryption.{name}");
        // A value that is no key at all is refused where the keys are read.
        for key in config.credentials.get_list(&name).unwrap_or_default() {
            set = true;
            problems.extend(weakness(&key, &config.development_secrets).map(|problem| {
                format!(
                    "The credential {name} {problem}. Generate one with `openssl rand -hex 32` \
                     and set it with `cargo loco credentials edit`; {in_use}."
                )
            }));
        }
    }
    if !set {
        let master = crate::env_vars::var(MASTER_KEY_VAR).filter(|key| !key.trim().is_empty());
        problems.extend(
            master
                .and_then(|key| weakness(&key, &config.development_secrets))
                .map(|problem| {
                    format!("{MASTER_KEY_VAR} {problem}. Generate one with `openssl rand -hex 32`.")
                }),
        );
    }
    problems
}

fn advice(key: &str, variable: &str, problem: &str) -> String {
    format!(
        "{key} {problem}. {GENERATE} and set it from the environment: `secret: <%= \
         get_env(name=\"{variable}\") %>`."
    )
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::config::{Auth, SessionConfig, JWT};

    const RANDOM: &str = "kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO";

    fn config(session: Option<&str>, jwt: Option<&str>) -> Config {
        let mut config = crate::tests_cfg::config::test_config();
        config.server.host = "https://example.com".to_string();
        config.server.hosts = None;
        config.auth = Some(Auth {
            session: Some(SessionConfig {
                secret: session.map(ToString::to_string),
                ..Default::default()
            }),
            jwt: jwt.map(|secret| JWT {
                location: None,
                secret: secret.to_string(),
                expiration: 60,
            }),
            ..Default::default()
        });
        config
    }

    #[test]
    fn random_secrets_and_a_public_host_are_fine() {
        assert_eq!(problems(&config(Some(RANDOM), Some(RANDOM))), [""; 0]);
    }

    #[rstest]
    #[case::empty("")]
    #[case::blank("   ")]
    #[case::ours(crate::config::DEV_SESSION_SECRET)]
    #[case::old_template("development-session-secret-change-me-0123456789abcdef")]
    #[case::new_template("development-only-kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP")]
    #[case::new_test_template("test-only-kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuE")]
    #[case::new_jwt_template("DevelopmentOnly/kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP")]
    #[case::new_jwt_test_template("TestOnlykX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP")]
    #[case::changeme("changeme")]
    #[case::long_placeholder("Please-CHANGE_ME-to-something-long-and-random")]
    #[case::short("kX3vQ9zR7mB2nL8wT5cY")]
    #[case::repeated("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    #[case::repeated_run("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")]
    #[case::repeated_words("correcthorsebattery1correcthorsebattery1cor")]
    #[case::example("example/session/value/1234567890/abcdefgh")]
    #[case::replace_with("REPLACE/WITH/SESSION/VALUE/ABCDEFGH")]
    #[case::named("thisisasecretkeythatnobodywillguess1")]
    #[case::todo(concat!("TO", "DO-kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO"))]
    #[case::todo_generate(concat!("TO", "DO-generate-a-real-value-before-launch"))]
    #[case::in_order("abcdefghijklmnopqrstuvwxyz0123456789")]
    #[case::in_order_backwards("zyxwvutsrqponmlkjihgfedcba9876543210")]
    #[case::command("$(openssl rand -hex 64)-replaced-at-deploy")]
    #[case::other_command("$(pwgen -s 64 1)-kX3vQ9zR7mB2nL8wT5cY")]
    #[case::variable("${SESSION_KEY}-kX3vQ9zR7mB2nL8wT5cY1hJ6")]
    #[case::template("{{ session_key }}-kX3vQ9zR7mB2nL8wT5cY1")]
    #[case::angle_brackets("<64 random characters of this app go here>")]
    #[case::keyboard("qwertyuiopasdfghjklzxcvbnm1234567890")]
    fn a_secret_that_is_no_secret_is_refused(#[case] secret: &str) {
        for (config, key) in [
            (config(Some(secret), Some(RANDOM)), "auth.session.secret"),
            (config(Some(RANDOM), Some(secret)), "auth.jwt.secret"),
        ] {
            let found = problems(&config);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].starts_with(key), "{found:?}");
            assert!(found[0].contains("openssl rand -hex 64"), "{found:?}");
            if !secret.trim().is_empty() {
                assert!(!found[0].contains(secret), "{found:?}");
            }

            assert!(refuse_unsafe(&config, &Environment::Production).is_err());
            assert!(refuse_unsafe(&config, &Environment::Development).is_ok());
            assert!(refuse_unsafe(&config, &Environment::Test).is_ok());
        }
    }

    /// JWT secrets are base64, so a sample secret is often encoded as it is.
    #[cfg(feature = "auth")]
    #[rstest]
    #[case::sentence("replace-with-a-long-random-secret-please")]
    #[case::with_line_break("replace-with-a-long-random-secret-please\n")]
    #[case::changeme("changemechangemechangemechangeme")]
    #[case::development("development-jwt-secret-do-not-use-in-production")]
    #[case::sample("your-256-bit-secret-your-256-bit-secret")]
    #[case::ours(crate::config::DEV_SESSION_SECRET)]
    #[case::repeated("correcthorsebattery1correcthorsebattery1")]
    #[case::in_order("abcdefghijklmnopqrstuvwxyz0123456789")]
    fn a_sample_secret_in_base64_is_refused(#[case] text: &str) {
        for secret in [
            base64::engine::general_purpose::STANDARD.encode(text),
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text),
        ] {
            let problem = weakness(&secret, &DevelopmentSecrets::default());
            assert!(
                problem.is_some_and(|problem| problem.contains("decoded from base64")),
                "{secret}"
            );
            assert!(weakness(text, &DevelopmentSecrets::default()).is_some());
        }
    }

    #[cfg(feature = "auth")]
    #[test]
    fn a_random_secret_encoded_twice_is_accepted() {
        let secret = base64::engine::general_purpose::STANDARD.encode(RANDOM);
        assert_eq!(weakness(&secret, &DevelopmentSecrets::default()), None);
    }

    /// What `openssl rand -hex`, `-base64` and a password manager make.
    #[test]
    fn random_text_is_not_taken_for_a_placeholder() {
        use rand::{rngs::StdRng, Rng, SeedableRng};
        let sets = [
            ("0123456789abcdef", 32),
            ("0123456789abcdef", 128),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
                64,
            ),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!#$%&()*<=>?{}",
                40,
            ),
        ];
        let mut rng = StdRng::seed_from_u64(7);
        for (set, length) in sets {
            let set: Vec<char> = set.chars().collect();
            let refused = (0..2_000)
                .map(|_| {
                    (0..length)
                        .map(|_| set[rng.random_range(0..set.len())])
                        .collect::<String>()
                })
                .filter(|secret| weakness(secret, &DevelopmentSecrets::default()).is_some())
                .count();
            // A password manager's punctuation can look like a template.
            assert!(refused <= 4, "{refused} of 2000, {length} characters");
        }
    }

    #[cfg(feature = "auth")]
    #[rstest]
    #[case::other_characters("kX3vQ9zR7mB2nL8w-T5cY1hJ6gF4dS0a_PuE")]
    #[case::wrong_length("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPu")]
    #[case::two_lines("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP\nuEiO")]
    #[case::folded_lines("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP uEiO")]
    fn a_jwt_secret_that_cannot_sign_is_refused(#[case] secret: &str) {
        assert!(crate::auth::jwt::JWT::new(secret)
            .generate_token(60, "pid".to_string(), serde_json::Map::new())
            .is_err());

        let config = config(Some(RANDOM), Some(secret));
        let found = problems(&config);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("auth.jwt.secret is not valid base64"));
        assert!(found[0].contains(GENERATE), "{found:?}");
        assert!(!found[0].contains(secret), "{found:?}");
        assert!(refuse_unsafe(&config, &Environment::Production).is_err());
        assert!(refuse_unsafe(&config, &Environment::Development).is_ok());
    }

    #[cfg(feature = "auth")]
    #[test]
    fn a_missing_session_secret_is_refused() {
        for auth in [
            None,
            config(None, None).auth,
            Some(Auth {
                jwt: config(None, Some(RANDOM)).auth.and_then(|auth| auth.jwt),
                ..Default::default()
            }),
        ] {
            let mut config = config(None, None);
            config.auth = auth;
            let found = problems(&config);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].starts_with("auth.session.secret is not set"));
        }
    }

    #[test]
    fn taking_a_jwt_needs_its_secret() {
        let mut config = config(Some(RANDOM), None);
        config.auth.as_mut().unwrap().strategies = Some(vec![AuthStrategy::Jwt]);
        let found = problems(&config);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("auth.jwt.secret is not set"));
    }

    #[test]
    fn a_secret_copied_from_the_development_config_is_refused() {
        let folder = tree_fs::TreeBuilder::default()
            .drop(true)
            .add_file(
                "development.yaml",
                "server:\n  port: <%= get_env(name=\"LOCO_NOT_SET_HERE\") %>\nauth:\n  jwt:\n    \
                 secret: Zp4Lk9Wq2Xr7Vt5Bn8Mc3Jh6Gd1Fs0Ay\n",
            )
            .add_file(
                "test.yaml",
                "auth:\n  session:\n    secret: <%= get_env(name=\"PATH\", \
                 default=\"Uy6Tr3Ew9Qa1Sd7Fg4Hj8Kl2Zx5Cv0Bn\") %>\n",
            )
            .create()
            .unwrap();
        let development = DevelopmentSecrets::in_folder(&folder.root);

        for secret in [
            "Zp4Lk9Wq2Xr7Vt5Bn8Mc3Jh6Gd1Fs0Ay",
            "Uy6Tr3Ew9Qa1Sd7Fg4Hj8Kl2Zx5Cv0Bn",
        ] {
            let mut config = config(Some(secret), None);
            assert_eq!(problems(&config), [""; 0]);
            config.development_secrets = development.clone();
            let found = problems(&config);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("development or test config"), "{found:?}");
        }

        // The variable that development reads as well is not one of them.
        let mut config = config(Some(&std::env::var("PATH").unwrap()), None);
        config.development_secrets = development;
        assert!(!problems(&config)
            .iter()
            .any(|problem| problem.contains("development or test config")));
    }

    #[cfg(loco_db)]
    #[rstest]
    #[case::placeholder("primary_key: changeme-changeme-changeme-changeme", "primary_key")]
    #[case::short("primary_key: kX3vQ9zR7mB2nL8wT5cY", "primary_key")]
    #[case::one_of_a_list(
        "primary_key: [RANDOM, example-key-example-key-example-key]",
        "primary_key"
    )]
    #[case::deterministic(
        "deterministic_key: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "deterministic_key"
    )]
    #[case::fine("primary_key: RANDOM", "")]
    fn an_encryption_key_that_is_no_secret_is_refused(#[case] line: &str, #[case] key: &str) {
        use std::fmt::Write as _;
        let mut yaml = format!("active_record_encryption:\n  {line}\n");
        for name in ["primary_key", "deterministic_key", "key_derivation_salt"] {
            if !line.starts_with(name) {
                writeln!(yaml, "  {name}: RANDOM").unwrap();
            }
        }
        let mut config = config(Some(RANDOM), None);
        config.credentials =
            crate::credentials::Credentials::from_yaml(&yaml.replace("RANDOM", RANDOM)).unwrap();
        let found = problems(&config);
        if key.is_empty() {
            assert_eq!(found, [""; 0]);
            return;
        }
        assert_eq!(found.len(), 1, "{found:?}");
        let name = format!("active_record_encryption.{key}");
        assert!(found[0].contains(&name), "{found:?}");
        assert!(found[0].contains("credentials edit"), "{found:?}");
    }

    #[rstest]
    #[case::fine("{}", None, None, &[])]
    #[case::any_host("{}", Some(" * "), None, &["server.hosts"])]
    #[case::any_address("{}", Some("0.0.0.0/0"), None, &["server.hosts"])]
    #[case::any_v6_address("{}", Some("::/0"), None, &["server.hosts"])]
    #[case::any_org("{}", Some(".org"), None, &["server.hosts"])]
    #[case::own_domain("{}", Some(".example.org"), None, &[])]
    #[case::own_network("{}", Some("10.0.0.0/8"), None, &[])]
    #[case::private_ending("{}", Some(".internal"), None, &[])]
    #[case::no_check("{forgery_protection: {enable: false}}", None, None, &["forgery_protection"])]
    #[case::both(
        "{forgery_protection: {enable: false}}",
        Some("*"),
        Some(vec![AuthStrategy::Jwt, AuthStrategy::Session]),
        &["server.hosts", "forgery_protection"]
    )]
    #[case::only_tokens(
        "{forgery_protection: {enable: false}}",
        None,
        Some(vec![AuthStrategy::Jwt]),
        &[]
    )]
    #[case::no_headers("{secure_headers: {enable: false}}", None, None, &["secure_headers"])]
    #[case::no_preset("{secure_headers: {preset: empty}}", None, None, &["preset: empty"])]
    #[case::only_my_header(
        "{secure_headers: {preset: empty, overrides: {X-A: b}}}",
        None,
        None,
        &["preset: empty"]
    )]
    #[case::no_hsts(
        "{secure_headers: {overrides: {strict-transport-security: max-age=0}}}",
        None,
        None,
        &["max-age=0"]
    )]
    #[case::no_limit("{limit_payload: {body_limit: disable}}", None, None, &["limit_payload"])]
    #[case::a_limit("{limit_payload: {body_limit: 5mb}}", None, None, &[])]
    fn a_protection_that_is_turned_off_is_a_warning(
        #[case] middlewares: &str,
        #[case] host: Option<&str>,
        #[case] strategies: Option<Vec<AuthStrategy>>,
        #[case] named: &[&str],
    ) {
        let mut config = config(Some(RANDOM), Some(RANDOM));
        config.server.middlewares = serde_yaml::from_str(middlewares).unwrap();
        config.server.hosts = host.map(|host| vec![host.to_string()]);
        config.auth.as_mut().unwrap().strategies = strategies;
        let found = warnings(&config);
        assert_eq!(found.len(), named.len(), "{found:?}");
        for (warning, name) in found.iter().zip(named) {
            assert!(warning.contains(name), "{warning}");
        }
        assert_eq!(problems(&config), [""; 0]);
    }

    #[test]
    fn a_session_cookie_over_plain_http_is_a_warning() {
        let mut config = config(Some(RANDOM), None);
        for (secure, expected) in [(None, 0), (Some(true), 0), (Some(false), 1)] {
            let auth = config.auth.as_mut().unwrap();
            auth.session.as_mut().unwrap().secure = secure;
            let found = warnings(&config);
            assert_eq!(found.len(), expected, "{found:?}");
            assert!(found
                .iter()
                .all(|text| text.contains("auth.session.secure")));
        }
    }

    #[test]
    fn a_rate_limit_that_counts_nothing_is_a_warning() {
        let mut config = config(Some(RANDOM), None);
        config.cache = CacheConfig::Null;
        let found = warnings(&config);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`cache` is missing"), "{found:?}");
        config.auth = None;
        assert_eq!(warnings(&config), [""; 0]);
    }

    #[rstest]
    #[case::random("kX3vQ9zR7mB2nL8wT5cY", false)]
    #[case::empty("", false)]
    #[case::placeholder("changeme", true)]
    #[case::todo("todo", true)]
    #[case::unfilled("${WEBHOOK_SECRET}", true)]
    fn a_shared_secret_left_as_an_example_is_refused(#[case] secret: &str, #[case] refused: bool) {
        let mut config = config(Some(RANDOM), None);
        config.webhooks = serde_yaml::from_str(&format!("github: {{secret: '{secret}'}}")).unwrap();
        config.notifications = serde_yaml::from_str(&format!(
            "webhook: {{url: 'https://example.com', secret: '{secret}'}}"
        ))
        .unwrap();
        config.auth.as_mut().unwrap().oauth = serde_yaml::from_str(&format!(
            "providers: {{google: {{client_id: a, client_secret: '{secret}'}}}}"
        ))
        .unwrap();
        let found = problems(&config);
        if !refused {
            assert_eq!(found, [""; 0]);
            return;
        }
        let keys = [
            "webhooks.github.secret",
            "auth.oauth.providers.google.client_secret",
            "notifications.webhook.secret",
        ];
        assert_eq!(found.len(), keys.len(), "{found:?}");
        for (problem, key) in found.iter().zip(keys) {
            assert!(problem.starts_with(key), "{problem}");
            assert!(!problem.contains(secret), "{problem}");
        }
    }

    #[rstest]
    #[case::header_twice(
        "{secure_headers: {enable: true, overrides: {X-A: b, x-a: c}}}",
        "same header"
    )]
    #[case::preset("{secure_headers: {enable: true, preset: nosuch}}", "nosuch")]
    #[case::cors(
        "{cors: {enable: true, allow_origins: ['*'], allow_credentials: true}}",
        "allow_credentials"
    )]
    fn a_middleware_that_cannot_be_built_is_a_problem(
        #[case] middlewares: &str,
        #[case] named: &str,
    ) {
        let mut config = config(Some(RANDOM), None);
        config.server.middlewares = serde_yaml::from_str(middlewares).unwrap();
        let found = problems(&config);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(named), "{found:?}");

        let off = middlewares.replacen("enable: true", "enable: false", 1);
        config.server.middlewares = serde_yaml::from_str(&off).unwrap();
        assert_eq!(problems(&config), [""; 0]);
    }

    #[rstest]
    #[case::empty_list(Some(vec![]), "https://example.com", false)]
    #[case::blank_host(Some(vec![" "]), "https://example.com", false)]
    #[case::no_list_local(None, "http://localhost", false)]
    #[case::no_list_no_host(None, "", false)]
    #[case::no_list_any(None, "https://*", false)]
    #[case::no_list_any_port(None, "https://*:443", false)]
    #[case::no_list_pattern(None, "https://.example.com", false)]
    #[case::no_host(Some(vec!["example.com", "."]), "https://example.com", false)]
    #[case::own_address(None, "https://192.0.2.7", true)]
    #[case::own_v6_address(None, "https://[2001:db8::7]:8443", true)]
    #[case::own_host(None, "https://example.com", true)]
    #[case::listed(Some(vec!["example.com"]), "http://localhost", true)]
    #[case::any_on_purpose(Some(vec!["*"]), "http://localhost", true)]
    fn production_needs_to_know_its_hosts(
        #[case] hosts: Option<Vec<&str>>,
        #[case] host: &str,
        #[case] fine: bool,
    ) {
        let mut config = config(Some(RANDOM), None);
        config.server.host = host.to_string();
        config.server.hosts = hosts.map(|h| h.into_iter().map(ToString::to_string).collect());
        let found = problems(&config);
        assert_eq!(found.is_empty(), fine, "{found:?}");
        if !fine {
            assert!(found[0].starts_with("server.hosts"), "{found:?}");
        }
    }
}
