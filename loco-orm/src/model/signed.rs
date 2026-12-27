//! Signed ids and `generates_token_for`: Rails' `ActiveRecord::SignedId` and
//! `ActiveRecord::TokenFor` over [`MessageVerifier`](crate::exec::MessageVerifier).
//!
//! A purpose is a type ([`purpose!`](crate::purpose), [`token_for!`](crate::token_for)), so an
//! unknown one does not compile; only a [`Keyed`] model has either feature (Rails raises
//! `UnknownPrimaryKey` for a keyless one); only a stored record has a signed id (a builder has no
//! `signed_id`).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::exec::{Clock, Current, Executor, Expiry, MessageVerifiers, Signing, SystemClock};
use crate::load::LoadSet;
use crate::model::Keyed;
use crate::query::Query;
use crate::types::Timestamp;

/// `snake_case(M::NAME)`, Rails' `base_class.name.underscore`.
pub fn underscore(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (at, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if at > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Rails `combine_signed_id_purposes`: the base class and the purpose, so a family accepts the ids of its subtypes.
fn combined_purpose<M: Keyed>(purpose: Option<&str>) -> String {
    let base = underscore(M::base_class_name());
    match purpose {
        Some(purpose) if !purpose.is_empty() => format!("{base}/{purpose}"),
        _ => base,
    }
}

/// The verifiers in force for `db`: its pool's own when it was given any, else the process-wide
/// ones ([`MessageVerifiers::install`]).
fn verifiers_of<E: Executor>(db: &E) -> Arc<MessageVerifiers> {
    db.__hooks()
        .map(|hooks| hooks.verifiers())
        .filter(|verifiers| !verifiers.is_empty())
        .unwrap_or_else(MessageVerifiers::installed)
}

/// What signing reads: the verifiers and the time of the database in scope when one resolves,
/// else the process-wide verifiers and the system clock (Rails' `Time.now`). Signing touches no
/// database, so it needs none in scope.
fn signer() -> (Arc<MessageVerifiers>, Timestamp) {
    match Current::__peek() {
        Some(db) => (verifiers_of(&db), db.now()),
        None => (MessageVerifiers::installed(), SystemClock.now()),
    }
}

fn expires_at(now: Timestamp, expiry: Option<Expiry>) -> Result<Option<Timestamp>> {
    Ok(match expiry {
        None => None,
        Some(Expiry::At(at)) => Some(at),
        Some(Expiry::In(span)) => Some(
            now + chrono::Duration::from_std(span)
                .map_err(|_| Error::Configuration("expires_in is too long".to_owned()))?,
        ),
    })
}

/// `signed_id`, `find_signed` and `find_signed!` (Rails `ActiveRecord::SignedId`). Implemented for
/// every keyed model whose key travels as JSON (numbers, strings, composite tuples).
#[loco_orm_macros::terminals]
pub trait SignedId: Keyed
where
    Self::Key: Serialize + DeserializeOwned,
{
    /// `record.signed_id`: a token for this record's key, signed with the process-wide verifiers
    /// (or those of the pool in scope, when it has its own). Needs no database.
    fn signed_id(&self) -> Result<String> {
        self.signed_id_with(Signing::new())
    }

    /// `record.signed_id(purpose: .., expires_in: .., expires_at: ..)`.
    fn signed_id_with(&self, options: Signing) -> Result<String> {
        let (verifiers, now) = signer();
        let verifier = verifiers.signed_id_for::<Self>()?;
        let key = serde_json::to_value(self.key()).map_err(|e| {
            Error::Configuration(format!("a key that is not JSON cannot be signed: {e}"))
        })?;
        verifier.generate(
            &key,
            Some(&combined_purpose::<Self>(options.purpose)),
            expires_at(now, options.expiry)?,
        )
    }

    /// `Model.find_signed(token)`: the record, or `None` for a token that does not verify or a
    /// record that is gone.
    fn find_signed<E: Executor>(
        token: &str,
        db: &E,
    ) -> impl Future<Output = Result<Option<Self>>> + Send {
        Self::__in_find_signed_with(token, Signing::new(), db)
    }

    /// `Model.find_signed(token, purpose: .., on_rotation: ..)`.
    fn find_signed_with<E: Executor>(
        token: &str,
        options: Signing,
        db: &E,
    ) -> impl Future<Output = Result<Option<Self>>> + Send {
        crate::query::Query::<Self>::new().__in_find_signed_with(token, options, db)
    }

    /// `Model.find_signed!(token)`: `Error::InvalidSignature` for a token that does not verify,
    /// `Error::NotFound` for a record that is gone.
    fn find_signed_or_fail<E: Executor>(
        token: &str,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send {
        Self::__in_find_signed_or_fail_with(token, Signing::new(), db)
    }

    /// `Model.find_signed!(token, purpose: .., on_rotation: ..)`.
    fn find_signed_or_fail_with<E: Executor>(
        token: &str,
        options: Signing,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send {
        crate::query::Query::<Self>::new().__in_find_signed_or_fail_with(token, options, db)
    }
}

impl<M: crate::model::Model> crate::exec::SignedFamily for M {
    fn name_of() -> &'static str {
        M::NAME
    }
    fn is_base() -> bool {
        M::base_class()
    }
    fn base_name() -> &'static str {
        M::__sti_family_name()
    }
}

impl<M: Keyed> SignedId for M where M::Key: Serialize + DeserializeOwned {}

#[loco_orm_macros::terminals]
impl<M: Keyed, S, L> Query<M, S, L>
where
    M::Key: Serialize + DeserializeOwned,
{
    fn signed_key<E: Executor>(token: &str, options: &Signing, db: &E) -> Result<M::Key> {
        let verifier = verifiers_of(db).signed_id_for::<M>()?;
        let value: serde_json::Value = verifier.verify(
            token,
            Some(&combined_purpose::<M>(options.purpose)),
            db.now(),
            options.on_rotation.as_deref(),
        )?;
        serde_json::from_value(value).map_err(|_| Error::InvalidSignature("invalid message"))
    }

    /// `relation.find_signed(token)`: the record when it is in this relation.
    pub async fn find_signed<E: Executor>(self, token: &str, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.__in_find_signed_with(token, Signing::new(), db).await
    }

    /// `relation.find_signed(token, purpose: .., on_rotation: ..)`.
    pub async fn find_signed_with<E: Executor>(
        self,
        token: &str,
        options: Signing,
        db: &E,
    ) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        let key = match Self::signed_key(token, &options, db) {
            Ok(key) => key,
            Err(Error::InvalidSignature(_)) => return Ok(None),
            Err(other) => return Err(other),
        };
        match self.__in_find(key, db).await {
            Ok(record) => Ok(Some(record)),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// `relation.find_signed!(token)`.
    pub async fn find_signed_or_fail<E: Executor>(self, token: &str, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        self.__in_find_signed_or_fail_with(token, Signing::new(), db)
            .await
    }

    /// `relation.find_signed!(token, purpose: .., on_rotation: ..)`.
    pub async fn find_signed_or_fail_with<E: Executor>(
        self,
        token: &str,
        options: Signing,
        db: &E,
    ) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let key = Self::signed_key(token, &options, db)?;
        self.__in_find(key, db).await
    }
}

// ---- generates_token_for ---------------------------------------------------------------------

/// One `generates_token_for` definition of model `M`, declared as a type with
/// [`token_for!`](crate::token_for) (or implemented by hand). Its [`NAME`](Self::NAME) and
/// [`EXPIRES_IN`](Self::EXPIRES_IN) are signed into the token with the model's name; its
/// [`data`](Self::data) is embedded and compared again when the token is used, so a token stops
/// working once the data it embedded changes.
pub trait TokenFor<M: Keyed>: 'static {
    /// The purpose name (`:password_reset`).
    const NAME: &'static str;
    /// `expires_in:`; `None` never expires.
    const EXPIRES_IN: Option<Duration> = None;
    /// What the block returns, as JSON.
    type Data: Serialize;
    /// The block (`password_digest.to_s[-(31 + 22), 10]`).
    fn data(record: &M) -> Self::Data;
}

/// Declares a [`TokenFor`] marker:
/// `token_for!(pub PasswordReset for User = "password_reset", expires_in = Duration::from_secs(900),
/// data = |user| -> String { user.password_digest.clone() });`
/// (`expires_in` and `data` are both optional; without `data` nothing is embedded).
#[macro_export]
macro_rules! token_for {
    ($vis:vis $name:ident for $model:ty = $text:literal $(, expires_in = $expires:expr)?, data = |$record:ident| -> $data:ty $body:block $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        $vis struct $name;
        impl $crate::model::TokenFor<$model> for $name {
            const NAME: &'static str = $text;
            $(const EXPIRES_IN: Option<::std::time::Duration> = Some($expires);)?
            type Data = $data;
            fn data($record: &$model) -> $data $body
        }
    };
    ($vis:vis $name:ident for $model:ty = $text:literal $(, expires_in = $expires:expr)? $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        $vis struct $name;
        impl $crate::model::TokenFor<$model> for $name {
            const NAME: &'static str = $text;
            $(const EXPIRES_IN: Option<::std::time::Duration> = Some($expires);)?
            type Data = ();
            fn data(_record: &$model) {}
        }
    };
}

fn full_purpose<M: Keyed, P: TokenFor<M>>() -> String {
    let expires = P::EXPIRES_IN
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default();
    // Rails keys a token to the class that declares it, so a subtype accepts what its family issued.
    format!("{}\n{}\n{expires}", M::__sti_family_name(), P::NAME)
}

fn payload<M: Keyed, P: TokenFor<M>>(record: &M) -> Result<serde_json::Value>
where
    M::Key: Serialize,
{
    let to_json =
        |e: serde_json::Error| Error::Configuration(format!("token data is not JSON: {e}"));
    Ok(serde_json::Value::Array(vec![
        serde_json::to_value(record.key()).map_err(to_json)?,
        serde_json::to_value(P::data(record)).map_err(to_json)?,
    ]))
}

/// `generate_token_for`, `find_by_token_for` and `find_by_token_for!` (Rails
/// `ActiveRecord::TokenFor`).
#[loco_orm_macros::terminals]
pub trait GeneratesTokens: Keyed
where
    Self::Key: Serialize + DeserializeOwned,
{
    /// `record.generate_token_for(:purpose)`. Needs no database, as [`signed_id`](SignedId::signed_id).
    fn generate_token_for<P: TokenFor<Self>>(&self) -> Result<String> {
        let (verifiers, now) = signer();
        let verifier = verifiers.token_for()?;
        let expires = expires_at(now, P::EXPIRES_IN.map(Expiry::In))?;
        verifier.generate(
            &payload::<Self, P>(self)?,
            Some(&full_purpose::<Self, P>()),
            expires,
        )
    }

    /// `Model.find_by_token_for(:purpose, token)`.
    fn find_by_token_for<P: TokenFor<Self>, E: Executor>(
        token: &str,
        db: &E,
    ) -> impl Future<Output = Result<Option<Self>>> + Send {
        crate::query::Query::<Self>::new().__in_find_by_token_for::<P, E>(token, db)
    }

    /// `Model.find_by_token_for!(:purpose, token)`.
    fn find_by_token_for_or_fail<P: TokenFor<Self>, E: Executor>(
        token: &str,
        db: &E,
    ) -> impl Future<Output = Result<Self>> + Send {
        crate::query::Query::<Self>::new().__in_find_by_token_for_or_fail::<P, E>(token, db)
    }
}

impl<M: Keyed> GeneratesTokens for M where M::Key: Serialize + DeserializeOwned {}

#[loco_orm_macros::terminals]
impl<M: Keyed, S> Query<M, S, ()>
where
    M::Key: Serialize + DeserializeOwned,
{
    fn token_payload<P: TokenFor<M>, E: Executor>(
        token: &str,
        db: &E,
    ) -> Result<(M::Key, serde_json::Value)> {
        let verifier = verifiers_of(db).token_for()?;
        let payload: serde_json::Value =
            verifier.verify(token, Some(&full_purpose::<M, P>()), db.now(), None)?;
        let key = payload
            .get(0)
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .ok_or(Error::InvalidSignature("invalid message"))?;
        Ok((key, payload))
    }

    /// `relation.find_by_token_for(:purpose, token)`: the record when the token verifies, the
    /// row is in this relation and the data the token embedded still holds.
    pub async fn find_by_token_for<P: TokenFor<M>, E: Executor>(
        self,
        token: &str,
        db: &E,
    ) -> Result<Option<M>> {
        let (key, embedded) = match Self::token_payload::<P, E>(token, db) {
            Ok(found) => found,
            Err(Error::InvalidSignature(_)) => return Ok(None),
            Err(other) => return Err(other),
        };
        match self.__in_find(key, db).await {
            Ok(record) if payload::<M, P>(&record)? == embedded => Ok(Some(record)),
            Ok(_) | Err(Error::NotFound { .. }) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// `relation.find_by_token_for!(:purpose, token)`: `Error::NotFound` for a vanished row,
    /// `Error::InvalidSignature` for anything else that does not hold.
    pub async fn find_by_token_for_or_fail<P: TokenFor<M>, E: Executor>(
        self,
        token: &str,
        db: &E,
    ) -> Result<M> {
        let (key, embedded) = Self::token_payload::<P, E>(token, db)?;
        let record = self.__in_find(key, db).await?;
        if payload::<M, P>(&record)? == embedded {
            Ok(record)
        } else {
            Err(Error::InvalidSignature("invalid message"))
        }
    }
}
