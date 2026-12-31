//! Validating extractors: [`Valid`] runs a params struct's `validator` rules
//! before the handler does, and [`ValidWith`] also runs rules that need the
//! database, such as "this slug is taken".
//!
//! ```rust,ignore (needs an app)
//! use loco_rs::prelude::*;
//!
//! #[derive(Deserialize, Validate)]
//! pub struct CreatePost {
//!     #[validate(length(min = 1, message = "can't be blank"))]
//!     pub title: String,
//!     pub slug: String,
//!     pub category_id: i32,
//! }
//!
//! // Only for rules that need the database.
//! impl ValidateWith for CreatePost {
//!     async fn validate_with(&self, r: &mut Rules<'_>) -> Result<()> {
//!         r.unique("slug", Post::slug.eq(self.slug.clone())).await?;
//!         r.exists("category_id", Category::id.eq(self.category_id)).await?;
//!         Ok(())
//!     }
//! }
//!
//! // `validator` rules only
//! async fn preview(Valid(Json(params)): Valid<Json<CreatePost>>) -> Result<Response> { /* .. */ }
//! // `validator` rules, then the database rules
//! async fn create(
//!     State(ctx): State<AppContext>,
//!     ValidWith(Json(params)): ValidWith<Json<CreatePost>>,
//! ) -> Result<Response> { /* .. */ }
//! ```
//!
//! The wrapped extractor decides where the input comes from: `Json<T>`,
//! `Form<T>` or `Query<T>`. A request that fails is rejected with [`Invalid`],
//! which answers with the app's validation response (see
//! [`ValidationResponse`](crate::config::ValidationResponse)). An HTML form
//! handler takes the rejection instead, to flash the errors and redirect
//! back:
//!
//! ```rust,ignore (needs an app)
//! async fn create(
//!     State(ctx): State<AppContext>,
//!     session: Session,
//!     form: Result<ValidWith<Form<CreatePost>>, Invalid>,
//! ) -> Result<Response> {
//!     let ValidWith(Form(params)) = match form {
//!         Ok(valid) => valid,
//!         Err(invalid) => {
//!             return Ok((invalid.flash(session)?, format::redirect("/posts/new")?).into_response())
//!         }
//!     };
//!     // ..
//! }
//! ```

use std::future::Future;

#[cfg(loco_db)]
use axum::extract::FromRef;
use axum::{
    body::{Body, Bytes},
    extract::{
        rejection::{BytesRejection, FormRejection, JsonRejection},
        FromRequest, FromRequestParts, Request,
    },
    http::{request::Parts, Method, Uri},
    response::{IntoResponse, Response},
};
use serde::de::DeserializeOwned;
use serde_json::Value;

#[cfg(loco_db)]
use crate::app::AppContext;
#[cfg(feature = "auth")]
use crate::auth::session::Session;
#[cfg(feature = "auth")]
use crate::validation::BASE_FIELD;
use crate::{
    validation::{ModelValidationErrors, ValidatorTrait},
    Error,
};

mod sealed {
    pub trait Sealed {}
}

/// An extractor [`Valid`] and [`ValidWith`] can wrap: `Json<T>`, `Form<T>` or
/// `Query<T>`. Sealed; the framework implements it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be wrapped in `Valid` / `ValidWith`",
    label = "expected `Json<T>`, `Form<T>` or `Query<T>`",
    note = "write `Valid<Json<Params>>`, `Valid<Form<Params>>` or `Valid<Query<Params>>`, not `Valid<Params>`"
)]
pub trait ValidPayload: sealed::Sealed + Sized {
    /// The params type the rules are declared on.
    type Inner;

    /// The extracted params.
    fn inner(&self) -> &Self::Inner;

    /// Runs the wrapped extractor, and also returns the raw input it read
    /// (the body, or the query string).
    #[doc(hidden)]
    fn extract<S: Send + Sync>(
        req: Request,
        state: &S,
    ) -> impl Future<Output = Result<(Self, Bytes), Error>> + Send;

    /// The raw input as JSON, for [`Invalid::Fields`].
    #[doc(hidden)]
    fn input(raw: &[u8]) -> Value;
}

/// The extractors [`Valid`] reads a body with: `Json<T>` and `Form<T>`.
/// `Valid<Query<T>>` is a `FromRequestParts` instead, so it may sit anywhere
/// in the argument list. Sealed through [`ValidPayload`].
#[doc(hidden)]
pub trait ValidBody: ValidPayload {}

/// Reads the body once, within the configured body limit, and hands back a
/// request that still has it.
async fn buffer_body<S: Send + Sync>(
    req: Request,
    state: &S,
) -> Result<(Request, Bytes), BytesRejection> {
    let (parts, body) = req.into_parts();
    let bytes = Bytes::from_request(Request::from_parts(parts.clone(), body), state).await?;
    Ok((Request::from_parts(parts, Body::from(bytes.clone())), bytes))
}

/// A urlencoded form or query string as a JSON object of strings. A repeated
/// key keeps its last value.
fn urlencoded_input(raw: &[u8]) -> Value {
    Value::Object(
        url::form_urlencoded::parse(raw)
            .map(|(name, value)| (name.into_owned(), Value::String(value.into_owned())))
            .collect(),
    )
}

impl<T> sealed::Sealed for axum::Json<T> {}
impl<T: DeserializeOwned> ValidBody for axum::Json<T> {}
impl<T: DeserializeOwned> ValidBody for crate::controller::Json<T> {}
impl<T: DeserializeOwned> ValidBody for axum::Form<T> {}
impl<T: DeserializeOwned> ValidPayload for axum::Json<T> {
    type Inner = T;

    fn inner(&self) -> &T {
        &self.0
    }

    async fn extract<S: Send + Sync>(req: Request, state: &S) -> Result<(Self, Bytes), Error> {
        let (req, raw) = buffer_body(req, state)
            .await
            .map_err(|err| Error::JsonRejection(JsonRejection::from(err)))?;
        let payload = Self::from_request(req, state).await?;
        Ok((payload, raw))
    }

    fn input(raw: &[u8]) -> Value {
        serde_json::from_slice(raw).unwrap_or(Value::Null)
    }
}

impl<T> sealed::Sealed for crate::controller::Json<T> {}
impl<T: DeserializeOwned> ValidPayload for crate::controller::Json<T> {
    type Inner = T;

    fn inner(&self) -> &T {
        &self.0
    }

    async fn extract<S: Send + Sync>(req: Request, state: &S) -> Result<(Self, Bytes), Error> {
        let (axum::Json(value), raw) = <axum::Json<T> as ValidPayload>::extract(req, state).await?;
        Ok((Self(value), raw))
    }

    fn input(raw: &[u8]) -> Value {
        <axum::Json<T> as ValidPayload>::input(raw)
    }
}

impl<T> sealed::Sealed for axum::Form<T> {}
impl<T: DeserializeOwned> ValidPayload for axum::Form<T> {
    type Inner = T;

    fn inner(&self) -> &T {
        &self.0
    }

    async fn extract<S: Send + Sync>(req: Request, state: &S) -> Result<(Self, Bytes), Error> {
        // As axum's `Form` does: GET and HEAD carry the form in the query
        // string, everything else in the body.
        if req.method() == Method::GET || req.method() == Method::HEAD {
            let raw = Bytes::copy_from_slice(req.uri().query().unwrap_or_default().as_bytes());
            let payload = Self::from_request(req, state).await?;
            return Ok((payload, raw));
        }
        let (req, raw) = buffer_body(req, state)
            .await
            .map_err(|err| Error::AxumFormRejection(FormRejection::from(err)))?;
        let payload = Self::from_request(req, state).await?;
        Ok((payload, raw))
    }

    fn input(raw: &[u8]) -> Value {
        urlencoded_input(raw)
    }
}

/// The query string of `uri`, parsed.
fn query_payload<T: DeserializeOwned>(
    uri: &Uri,
) -> Result<(axum::extract::Query<T>, Bytes), Error> {
    let raw = Bytes::copy_from_slice(uri.query().unwrap_or_default().as_bytes());
    let payload = axum::extract::Query::<T>::try_from_uri(uri)?;
    Ok((payload, raw))
}

impl<T> sealed::Sealed for axum::extract::Query<T> {}
impl<T: DeserializeOwned> ValidPayload for axum::extract::Query<T> {
    type Inner = T;

    fn inner(&self) -> &T {
        &self.0
    }

    // The trait method is `async`; nothing here awaits.
    async fn extract<S: Send + Sync>(req: Request, _state: &S) -> Result<(Self, Bytes), Error> {
        query_payload(req.uri())
    }

    fn input(raw: &[u8]) -> Value {
        urlencoded_input(raw)
    }
}

/// Why [`Valid`] or [`ValidWith`] rejected a request.
///
/// Returned as is, it answers with the app's validation response: `422` with
/// `{"error": "unprocessable_entity", "description": "Validation failed",
/// "errors": {"title": ["can't be blank"]}}` by default, and the 1.x `400`
/// body when `errors.validation_response` is `bad_request`. To handle it yourself, take
/// `Result<Valid<Form<T>>, Invalid>` in the handler.
#[non_exhaustive]
pub enum Invalid {
    /// The input parsed, and one or more rules failed.
    Fields {
        /// The failed rules, per field.
        errors: ModelValidationErrors,
        /// What was submitted, for refilling a form
        /// (`Session::flash_input`). A JSON body as it was sent; a form
        /// or query string as an object of strings.
        input: Value,
    },
    /// The input could not be read or parsed: a malformed body, a missing
    /// field, the wrong content type.
    Body(Error),
    /// A [`ValidateWith`] rule could not be checked, for example because the
    /// database query failed. This is a server error, not the caller's.
    ///
    /// It carries the underlying error, and converting the rejection into a
    /// response (or an [`Error`]) yields that error's own status, normally a
    /// `500`. Unlike [`Invalid::Fields`] there is nothing to show the user, so
    /// a form handler should not flash it: [`Invalid::flash`] returns it as
    /// `Err` so that `?` surfaces the failure instead of redirecting back to a
    /// form that would fail the same way.
    Failed(Error),
}

impl std::fmt::Debug for Invalid {
    /// Without the values of the names in `logger.filter_parameters`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::instrumentation::{filter::filtered, scrub::text_about};
        match self {
            Self::Fields { errors, input } => {
                let errors = text_about(&format!("{errors:?}"), input);
                f.debug_struct("Fields")
                    .field("errors", &format_args!("{errors}"))
                    .field("input", &filtered(input.clone()))
                    .finish()
            }
            Self::Body(error) => {
                let error = crate::instrumentation::scrub::text(&format!("{error:?}"));
                f.debug_tuple("Body")
                    .field(&format_args!("{error}"))
                    .finish()
            }
            Self::Failed(error) => {
                let error = crate::instrumentation::scrub::text(&format!("{error:?}"));
                f.debug_tuple("Failed")
                    .field(&format_args!("{error}"))
                    .finish()
            }
        }
    }
}

impl Invalid {
    /// The failed rules, when the input parsed and failed them.
    #[must_use]
    pub const fn errors(&self) -> Option<&ModelValidationErrors> {
        match self {
            Self::Fields { errors, .. } => Some(errors),
            Self::Body(_) | Self::Failed(_) => None,
        }
    }

    /// Flashes the errors and the submitted input for the next page, where
    /// templates read them with `field_errors(name="title")` and
    /// `old(name="title")`. Return the session with a redirect back to the
    /// form.
    ///
    /// Input that could not be parsed at all is flashed as one error under
    /// `base`.
    ///
    /// # Errors
    ///
    /// When the flash would not fit in a cookie, and when a rule could not
    /// be checked ([`Invalid::Failed`]): that error is returned, so `?` turns
    /// it into the `500` it is.
    #[cfg(feature = "auth")]
    pub fn flash(self, session: Session) -> crate::Result<Session> {
        let input = match &self {
            Self::Fields { input, .. } if input.is_object() => Some(input.clone()),
            _ => None,
        };
        let session = self.flash_errors(session)?;
        match input {
            Some(input) => session.flash_input(&input),
            None => Ok(session),
        }
    }

    /// [`Invalid::flash`] without the submitted input, for a client that
    /// still has the form on the page, such as
    /// [Inertia](crate::controller::inertia). A long text then does not have
    /// to fit in the flash cookie.
    ///
    /// # Errors
    ///
    /// As [`Invalid::flash`].
    #[cfg(feature = "auth")]
    pub fn flash_errors(self, session: Session) -> crate::Result<Session> {
        match self {
            Self::Fields { errors, .. } => session.flash_errors(&errors),
            Self::Body(err) => {
                let description = match err {
                    Error::BadRequest(msg) if !msg.is_empty() => msg,
                    Error::AxumQueryRejection(_) => crate::controller::QUERY_REFUSED.to_string(),
                    _ => "Bad Request".to_string(),
                };
                let mut errors = ModelValidationErrors {
                    errors: std::collections::BTreeMap::new(),
                };
                errors.errors.insert(
                    BASE_FIELD.to_string(),
                    vec![crate::validation::ValidationError {
                        code: "invalid".to_string(),
                        message: Some(description),
                        params: std::collections::HashMap::new(),
                    }],
                );
                session.flash_errors(&errors)
            }
            Self::Failed(err) => Err(err),
        }
    }
}

impl From<Invalid> for Error {
    fn from(invalid: Invalid) -> Self {
        match invalid {
            Invalid::Fields { errors, .. } => Self::Validation(errors),
            Invalid::Body(err) | Invalid::Failed(err) => err,
        }
    }
}

impl IntoResponse for Invalid {
    fn into_response(self) -> Response {
        Error::from(self).into_response()
    }
}

/// Extracts `E` (`Json<T>`, `Form<T>` or `Query<T>`) and runs `T`'s
/// `validator` rules, so the handler only runs with valid params.
///
/// ```rust,ignore (needs an app)
/// #[derive(Deserialize, Validate)]
/// pub struct CreatePost {
///     #[validate(length(min = 1, message = "can't be blank"))]
///     pub title: String,
/// }
///
/// async fn create(
///     State(ctx): State<AppContext>,
///     Valid(Json(params)): Valid<Json<CreatePost>>,
/// ) -> Result<Response> { /* .. */ }
/// ```
///
/// A request that fails is rejected with [`Invalid`]. For rules that need
/// the database, use [`ValidWith`].
#[derive(Clone, Copy, Default)]
pub struct Valid<E>(pub E);

impl<E: std::fmt::Debug> std::fmt::Debug for Valid<E> {
    /// `Valid(..)`, without the values of the names in `logger.filter_parameters`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::logger::filter::debug_wrapper(f, "Valid", &self.0)
    }
}

impl<S, E> FromRequest<S> for Valid<E>
where
    S: Send + Sync,
    E: ValidBody,
    E::Inner: ValidatorTrait,
{
    type Rejection = Invalid;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (payload, raw) = E::extract(req, state).await.map_err(Invalid::Body)?;
        if let Err(errors) = payload.inner().validate() {
            return Err(Invalid::Fields {
                errors,
                input: E::input(&raw),
            });
        }
        Ok(Self(payload))
    }
}

/// `Valid<Query<T>>` reads the URI only, so it is a `FromRequestParts` and may
/// sit anywhere in the argument list, not just last.
impl<S, T> FromRequestParts<S> for Valid<axum::extract::Query<T>>
where
    S: Send + Sync,
    T: DeserializeOwned + ValidatorTrait,
{
    type Rejection = Invalid;

    // Nothing here awaits; the trait method is `async`.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let (payload, raw) = query_payload::<T>(&parts.uri).map_err(Invalid::Body)?;
        if let Err(errors) = payload.inner().validate() {
            return Err(Invalid::Fields {
                errors,
                input: <axum::extract::Query<T> as ValidPayload>::input(&raw),
            });
        }
        Ok(Self(payload))
    }
}

/// Rules that need the database: "this slug is taken", "that category
/// exists". Implement it on a params struct and extract with [`ValidWith`].
///
/// ```rust,ignore (needs an app)
/// impl ValidateWith for CreatePost {
///     async fn validate_with(&self, r: &mut Rules<'_>) -> Result<()> {
///         r.unique("slug", Post::slug.eq(self.slug.clone())).await?;
///         r.exists("category_id", Category::id.eq(self.category_id)).await?;
///         Ok(())
///     }
/// }
/// ```
///
/// Return `Err` only when a rule could not be checked. A rule that was
/// checked and failed is recorded on [`Rules`], and the method returns
/// `Ok(())`.
#[cfg(loco_db)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no database-backed rules: it does not implement `ValidateWith`",
    label = "`ValidWith` needs `impl ValidateWith for {Self}`",
    note = "if `{Self}` only has `#[validate(...)]` rules, extract it with `Valid<..>` instead of `ValidWith<..>`",
    note = "otherwise add `impl ValidateWith for {Self} {{ async fn validate_with(&self, r: &mut Rules<'_>) -> Result<()> {{ .. }} }}`"
)]
pub trait ValidateWith: Send + Sync {
    /// Checks the rules, recording each failure on `rules`.
    fn validate_with(
        &self,
        rules: &mut Rules<'_>,
    ) -> impl Future<Output = crate::Result<()>> + Send;
}

/// Collects the failures of database-backed rules.
///
/// [`ValidWith`] hands one
/// to [`ValidateWith::validate_with`]; build one yourself with
/// [`Rules::new`] for a check the extractor cannot make, such as an update
/// that needs the id from the path.
///
/// ```rust,ignore (needs an app)
/// let mut rules = Rules::new(&ctx.db);
/// rules.unique_except("slug", Post::slug.eq(params.slug.clone()), Post::id.eq(id)).await?;
/// rules.finish()?;
/// ```
#[cfg(loco_db)]
#[derive(Debug)]
pub struct Rules<'a> {
    db: &'a loco_orm::Db,
    errors: ModelValidationErrors,
}

#[cfg(loco_db)]
impl<'a> Rules<'a> {
    /// An empty set of failures, checking against `db`.
    #[must_use]
    pub const fn new(db: &'a loco_orm::Db) -> Self {
        Self {
            db,
            errors: ModelValidationErrors {
                errors: std::collections::BTreeMap::new(),
            },
        }
    }

    /// The connection, for a check the built-in rules do not cover. Record
    /// its failure with [`add`](Self::add).
    #[must_use]
    pub const fn db(&self) -> &'a loco_orm::Db {
        self.db
    }

    /// Fails `field` with "has already been taken" when a row of `M` matches
    /// `condition` (Rails: `validates :slug, uniqueness: true`), as in
    /// `r.unique("slug", Post::slug.eq(self.slug.clone()))`.
    ///
    /// The check ignores default scopes, as Rails' does. For an optional field,
    /// call it only when the value is present: unique indexes do not count
    /// `NULL`s as equal either.
    ///
    /// This check is a courtesy to the user, not the guarantee: two requests
    /// can both pass it. Keep the unique index; the request that loses that
    /// race gets a `409` from the insert.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn unique<M: loco_orm::Model>(
        &mut self,
        field: &str,
        condition: loco_orm::Cond<M>,
    ) -> crate::Result<()> {
        if self.any(condition).await? {
            self.add(field, taken());
        }
        Ok(())
    }

    /// [`unique`](Self::unique) for an update: the row matching `this` (usually
    /// `Post::id.eq(id)`) is not counted, so a record does not collide with
    /// itself.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn unique_except<M: loco_orm::Model>(
        &mut self,
        field: &str,
        condition: loco_orm::Cond<M>,
        this: loco_orm::Cond<M>,
    ) -> crate::Result<()> {
        self.unique(field, loco_orm::Cond::all_of([condition, !this]))
            .await
    }

    /// Fails `field` with "does not exist" when no row of `M` matches
    /// `condition`: the check for a foreign key, as in
    /// `r.exists("category_id", Category::id.eq(self.category_id))`.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn exists<M: loco_orm::Model>(
        &mut self,
        field: &str,
        condition: loco_orm::Cond<M>,
    ) -> crate::Result<()> {
        if !self.any(condition).await? {
            self.add(
                field,
                crate::validation::ValidationError {
                    code: "exists".to_string(),
                    message: Some("does not exist".to_string()),
                    params: std::collections::HashMap::new(),
                },
            );
        }
        Ok(())
    }

    /// Records a failure on `field`, for a custom check.
    pub fn add(&mut self, field: &str, error: crate::validation::ValidationError) {
        self.errors
            .errors
            .entry(field.to_string())
            .or_default()
            .push(error);
    }

    /// `true` when no rule has failed so far.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// The outcome: `Ok` when every rule passed, the failures otherwise. In
    /// a handler, `rules.finish()?` answers with the validation response.
    ///
    /// # Errors
    ///
    /// The recorded failures, when there are any.
    pub fn finish(self) -> Result<(), ModelValidationErrors> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors)
        }
    }

    /// Whether any row of `M` matches `condition`, default scopes aside.
    async fn any<M: loco_orm::Model>(&self, condition: loco_orm::Cond<M>) -> crate::Result<bool> {
        Ok(M::unscoped().filter(condition).exists().on(self.db).await?)
    }
}

#[cfg(loco_db)]
fn taken() -> crate::validation::ValidationError {
    crate::validation::ValidationError {
        code: "unique".to_string(),
        message: Some("has already been taken".to_string()),
        params: std::collections::HashMap::new(),
    }
}

/// [`Valid`], plus the database-backed rules of [`ValidateWith`].
///
/// The `validator` rules run first. The database rules only run when those
/// pass, so malformed input costs no query.
///
/// ```rust,ignore (needs an app)
/// async fn create(
///     State(ctx): State<AppContext>,
///     ValidWith(Json(params)): ValidWith<Json<CreatePost>>,
/// ) -> Result<Response> { /* .. */ }
/// ```
#[cfg(loco_db)]
#[derive(Clone, Copy, Default)]
pub struct ValidWith<E>(pub E);

#[cfg(loco_db)]
impl<E: std::fmt::Debug> std::fmt::Debug for ValidWith<E> {
    /// `ValidWith(..)`, without the values of the names in `logger.filter_parameters`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::logger::filter::debug_wrapper(f, "ValidWith", &self.0)
    }
}

#[cfg(loco_db)]
impl<S, E> FromRequest<S> for ValidWith<E>
where
    S: Send + Sync,
    AppContext: FromRef<S>,
    E: ValidPayload + Send + Sync,
    E::Inner: ValidatorTrait + ValidateWith,
{
    type Rejection = Invalid;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (payload, raw) = E::extract(req, state).await.map_err(Invalid::Body)?;
        if let Err(errors) = payload.inner().validate() {
            return Err(Invalid::Fields {
                errors,
                input: E::input(&raw),
            });
        }
        let ctx = AppContext::from_ref(state);
        let mut rules = Rules::new(&ctx.db);
        payload
            .inner()
            .validate_with(&mut rules)
            .await
            .map_err(Invalid::Failed)?;
        if let Err(errors) = rules.finish() {
            return Err(Invalid::Fields {
                errors,
                input: E::input(&raw),
            });
        }
        Ok(Self(payload))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{self, Request as HttpRequest, StatusCode};
    use serde::Deserialize;
    use serde_json::json;
    use validator::Validate;

    use super::*;

    #[derive(Debug, Deserialize, Validate)]
    struct Signup {
        #[validate(length(min = 3, message = "is too short"))]
        username: String,
        #[validate(email)]
        email: String,
    }

    fn json_request(body: &str) -> HttpRequest<Body> {
        HttpRequest::builder()
            .method(http::Method::POST)
            .uri("/")
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn form_request(body: &str) -> HttpRequest<Body> {
        HttpRequest::builder()
            .method(http::Method::POST)
            .uri("/")
            .header(
                http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn query_request(query: &str) -> HttpRequest<Body> {
        HttpRequest::builder()
            .method(http::Method::GET)
            .uri(format!("/?{query}"))
            .body(Body::empty())
            .unwrap()
    }

    async fn query_valid(
        req: HttpRequest<Body>,
    ) -> Result<Valid<axum::extract::Query<Signup>>, Invalid> {
        let (mut parts, _) = req.into_parts();
        Valid::<axum::extract::Query<Signup>>::from_request_parts(&mut parts, &()).await
    }

    fn fields(invalid: Invalid) -> (ModelValidationErrors, Value) {
        match invalid {
            Invalid::Fields { errors, input } => (errors, input),
            other => panic!("expected `Invalid::Fields`, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn json_passes() {
        let req = json_request(r#"{"username":"alice","email":"alice@example.com"}"#);
        let Valid(axum::Json(signup)) = Valid::<axum::Json<Signup>>::from_request(req, &())
            .await
            .unwrap();
        assert_eq!(signup.username, "alice");
        assert_eq!(signup.email, "alice@example.com");
    }

    #[tokio::test]
    async fn loco_json_passes() {
        let req = json_request(r#"{"username":"alice","email":"alice@example.com"}"#);
        let Valid(crate::controller::Json(signup)) =
            Valid::<crate::controller::Json<Signup>>::from_request(req, &())
                .await
                .unwrap();
        assert_eq!(signup.username, "alice");
    }

    #[tokio::test]
    async fn json_field_failure_carries_errors_and_input() {
        let req = json_request(r#"{"username":"al","email":"nope"}"#);
        let invalid = Valid::<axum::Json<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        let (errors, input) = fields(invalid);
        assert_eq!(
            errors.messages(),
            std::collections::BTreeMap::from([
                ("email".to_string(), vec!["is invalid".to_string()]),
                ("username".to_string(), vec!["is too short".to_string()]),
            ])
        );
        assert_eq!(input, json!({"username": "al", "email": "nope"}));
    }

    #[tokio::test]
    async fn json_malformed_body_is_a_body_rejection() {
        let req = json_request(r#"{"username":"#);
        let invalid = Valid::<axum::Json<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        assert!(
            matches!(invalid, Invalid::Body(Error::JsonRejection(_))),
            "{invalid:?}"
        );
        assert!(invalid.errors().is_none());
        assert!(invalid.into_response().status().is_client_error());
    }

    #[tokio::test]
    async fn json_without_content_type_is_a_body_rejection() {
        let req = HttpRequest::builder()
            .method(http::Method::POST)
            .uri("/")
            .body(Body::from(r#"{"username":"alice","email":"a@b.co"}"#))
            .unwrap();
        let invalid = Valid::<axum::Json<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        assert_eq!(
            invalid.into_response().status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
    }

    #[tokio::test]
    async fn form_passes() {
        let req = form_request("username=alice&email=alice%40example.com");
        let Valid(axum::Form(signup)) = Valid::<axum::Form<Signup>>::from_request(req, &())
            .await
            .unwrap();
        assert_eq!(signup.email, "alice@example.com");
    }

    #[tokio::test]
    async fn form_field_failure_carries_errors_and_input() {
        let req = form_request("username=al&email=alice%40example.com");
        let invalid = Valid::<axum::Form<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        let (errors, input) = fields(invalid);
        assert_eq!(
            errors.messages(),
            std::collections::BTreeMap::from([(
                "username".to_string(),
                vec!["is too short".to_string()]
            )])
        );
        assert_eq!(
            input,
            json!({"username": "al", "email": "alice@example.com"})
        );
    }

    #[tokio::test]
    async fn form_missing_field_is_a_body_rejection() {
        let req = form_request("username=alice");
        let invalid = Valid::<axum::Form<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        assert!(
            matches!(invalid, Invalid::Body(Error::AxumFormRejection(_))),
            "{invalid:?}"
        );
    }

    /// Implements the trait by hand, without the `validator` crate.
    #[derive(Debug, Deserialize)]
    struct HandWritten {
        username: String,
    }

    impl ValidatorTrait for HandWritten {
        fn validate(&self) -> Result<(), ModelValidationErrors> {
            if self.username.len() >= 3 {
                return Ok(());
            }
            Err(ModelValidationErrors {
                errors: std::collections::BTreeMap::from([(
                    "username".to_string(),
                    vec![crate::validation::ValidationError {
                        code: "length".to_string(),
                        message: Some("username must be at least 3 characters".to_string()),
                        params: std::collections::HashMap::new(),
                    }],
                )]),
            })
        }
    }

    #[tokio::test]
    async fn a_hand_written_validator_is_used() {
        let ok = json_request(r#"{"username": "valid_user"}"#);
        assert!(Valid::<axum::Json<HandWritten>>::from_request(ok, &())
            .await
            .is_ok());

        let bad = json_request(r#"{"username": "ab"}"#);
        let invalid = Valid::<axum::Json<HandWritten>>::from_request(bad, &())
            .await
            .unwrap_err();
        let (errors, _) = fields(invalid);
        assert_eq!(
            errors.errors["username"][0].message.as_deref(),
            Some("username must be at least 3 characters")
        );
    }

    #[tokio::test]
    async fn form_malformed_body_is_a_body_rejection() {
        let bad = form_request("username=valid_user&email%invalid_format");
        assert!(matches!(
            Valid::<axum::Form<Signup>>::from_request(bad, &()).await,
            Err(Invalid::Body(Error::AxumFormRejection(_)))
        ));
    }

    #[tokio::test]
    async fn query_passes() {
        let req = query_request("username=alice&email=alice%40example.com");
        let Valid(axum::extract::Query(signup)) = query_valid(req).await.unwrap();
        assert_eq!(signup.username, "alice");
    }

    #[tokio::test]
    async fn query_field_failure_carries_errors_and_input() {
        let req = query_request("username=al&email=alice%40example.com");
        let invalid = query_valid(req).await.unwrap_err();
        let (errors, input) = fields(invalid);
        assert!(errors.errors.contains_key("username"));
        assert_eq!(
            input,
            json!({"username": "al", "email": "alice@example.com"})
        );
    }

    #[tokio::test]
    async fn query_missing_field_is_a_body_rejection() {
        let req = query_request("username=alice");
        let invalid = query_valid(req).await.unwrap_err();
        assert!(
            matches!(invalid, Invalid::Body(Error::AxumQueryRejection(_))),
            "{invalid:?}"
        );
        assert_eq!(invalid.into_response().status(), StatusCode::BAD_REQUEST);
    }

    /// `Valid<Query<T>>` is a `FromRequestParts`, so it may precede a body
    /// extractor.
    #[tokio::test]
    async fn query_may_come_before_the_body() {
        use axum::{routing::post, Router};
        use tower::ServiceExt;

        async fn handler(
            Valid(axum::extract::Query(q)): Valid<axum::extract::Query<Signup>>,
            body: String,
        ) -> String {
            format!("{}:{body}", q.username)
        }
        let app = Router::new().route("/", post(handler));
        let req = HttpRequest::builder()
            .method(http::Method::POST)
            .uri("/?username=alice&email=alice%40example.com")
            .body(Body::from("payload"))
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn field_failure_outside_a_request_answers_with_the_default_422() {
        let req = json_request(r#"{"username":"al","email":"alice@example.com"}"#);
        let invalid = Valid::<axum::Json<Signup>>::from_request(req, &())
            .await
            .unwrap_err();
        let response = invalid.into_response();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            body,
            json!({
                "error": "unprocessable_entity",
                "description": "Validation failed",
                "errors": {"username": ["is too short"]},
            })
        );
    }
}
