//! A queue whose server or file does not take the connection.

use crate::Error;

/// The queue could not be connected to: where it is, without its password,
/// and why. Carried in [`Error::Any`].
#[derive(Debug)]
pub struct QueueUnreachable {
    at: String,
    source: Error,
}

impl std::fmt::Display for QueueUnreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "could not connect to the queue at {}: {}",
            self.at, self.source
        )
    }
}

impl std::error::Error for QueueUnreachable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

impl QueueUnreachable {
    /// `source`, met while connecting to `uri`.
    pub(super) fn wrap(uri: &str, source: impl Into<Error>) -> Error {
        Error::Any(Box::new(Self {
            at: address(uri),
            source: source.into(),
        }))
    }

    /// The one `err` carries.
    pub fn of(err: &Error) -> Option<&Self> {
        match err {
            Error::Any(err) => err.downcast_ref(),
            Error::WithBacktrace { inner, .. } => Self::of(inner),
            _ => None,
        }
    }

    /// The error of the driver.
    #[cfg(feature = "redis")]
    pub(super) const fn cause(&self) -> &Error {
        &self.source
    }

    /// What to do about it.
    pub fn hint(&self) -> &'static str {
        const LOGIN: &str = "check the user and password in `queue.uri` (config/<env>.yaml)";
        const URI: &str = "correct `queue.uri` in config/<env>.yaml";
        match &self.source {
            #[cfg(feature = "redis")]
            Error::Redis(err) => match (err.kind(), err.code()) {
                (redis::ErrorKind::AuthenticationFailed, _)
                | (_, Some("NOAUTH" | "WRONGPASS" | "NOPERM")) => return LOGIN,
                (redis::ErrorKind::InvalidClientConfig, _) => return URI,
                _ => {}
            },
            #[cfg(any(feature = "postgres", feature = "sqlite"))]
            Error::Sqlx(sqlx::Error::Configuration(_)) => return URI,
            #[cfg(any(feature = "postgres", feature = "sqlite"))]
            Error::Sqlx(sqlx::Error::Database(db)) if !self.at.starts_with("sqlite") => {
                match db.code().as_deref() {
                    Some(code) if code.starts_with("28") => return LOGIN,
                    Some("3D000") => {
                        return "create the queue's database, or correct `queue.uri` in \
                                config/<env>.yaml"
                    }
                    Some("53300") => {
                        return "stop other clients, or lower `queue.max_connections` \
                                (config/<env>.yaml)"
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if self.at.starts_with("sqlite") {
            "check that the folder of the file exists; `?mode=rwc` in `queue.uri` \
             (config/<env>.yaml) creates the file"
        } else {
            "start the queue's server, or correct `queue.uri` in config/<env>.yaml"
        }
    }
}

/// `uri` without its credentials and its parameters, which can hold a
/// password too. One that is no URI is not repeated.
fn address(uri: &str) -> String {
    let uri = crate::credentials::mask_passwords(uri);
    let Some((scheme, rest)) = uri.split_once("://") else {
        return "`queue.uri`".to_string();
    };
    let rest = rest.split_once('?').map_or(rest, |(path, _)| path);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    format!("{scheme}://{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_never_holds_a_password() {
        for (uri, shown) in [
            ("redis://127.0.0.1:6379/1", "redis://127.0.0.1:6379/1"),
            ("redis://:s3cret@cache:6379", "redis://cache:6379"),
            ("postgres://me:s3@cret@db/jobs", "postgres://db/jobs"),
            ("postgres://db/jobs?password=s3cret", "postgres://db/jobs"),
            ("postgres://db/jobs?password=s3@cret", "postgres://db/jobs"),
            ("sqlite://q.sqlite?mode=rwc", "sqlite://q.sqlite"),
            ("s3cret", "`queue.uri`"),
            ("postgres:/me:s3cret@db/jobs", "`queue.uri`"),
            ("postgres:///me:s3cret@db/jobs", "postgres://db/jobs"),
            ("postgres://me:s3cret", "postgres://me:[secret]"),
            ("redis://:s3/cret", "redis://:[secret]"),
        ] {
            assert_eq!(address(uri), shown, "{uri}");
        }
    }
}
