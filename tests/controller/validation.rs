//! `Valid` / `ValidWith` through a router: the legacy `400` body, the opt-in
//! `422` envelope, database-backed rules against SQLite, and an HTML form
//! that flashes its rejection and redirects back.

use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::StatusCode;
use loco_rs::{
    app::AppContext,
    config::ValidationResponse,
    controller::{extractor::valid::Rules, AppRoutes},
    prelude::*,
    tests_cfg::db::AppHook,
    validation::{ModelValidationErrors, ValidationError},
    TestServer,
};
use sea_orm::ConnectionTrait;
use serde::{Deserialize, Serialize};
use serde_json::json;

mod categories {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "categories")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
        pub name: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

mod posts {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "posts")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
        pub title: String,
        pub slug: String,
        pub category_id: i32,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Debug, Deserialize, Serialize, Validate)]
struct Signup {
    #[validate(length(min = 1, message = "can't be blank"))]
    title: String,
    #[validate(email(message = "is not an email"))]
    email: String,
}

#[derive(Debug, Deserialize, Serialize, Validate)]
struct CreatePost {
    #[validate(length(min = 1, message = "can't be blank"))]
    title: String,
    slug: String,
    category_id: i32,
}

impl ValidateWith for CreatePost {
    async fn validate_with(&self, r: &mut Rules<'_>) -> Result<()> {
        r.unique("slug", posts::Column::Slug, self.slug.as_str())
            .await?;
        r.exists("category_id", categories::Column::Id, self.category_id)
            .await?;
        Ok(())
    }
}

/// How many times the database rules of [`Counted`] ran.
static COUNTED_RUNS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Deserialize, Serialize, Validate)]
struct Counted {
    #[validate(length(min = 1, message = "can't be blank"))]
    title: String,
}

impl ValidateWith for Counted {
    async fn validate_with(&self, _r: &mut Rules<'_>) -> Result<()> {
        COUNTED_RUNS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn title_too_short() -> ModelValidationErrors {
    ModelValidationErrors {
        errors: std::collections::BTreeMap::from([(
            "title".to_string(),
            vec![ValidationError {
                code: "length".to_string(),
                message: Some("can't be blank".to_string()),
                params: std::collections::HashMap::new(),
            }],
        )]),
    }
}

async fn signup(Valid(Json(_params)): Valid<Json<Signup>>) -> Result<Response> {
    format::json(json!({ "ok": true }))
}

#[allow(deprecated)]
async fn signup_deprecated(
    JsonValidateWithMessage(_params): JsonValidateWithMessage<Signup>,
) -> Result<Response> {
    format::json(json!({ "ok": true }))
}

async fn create_post(
    State(_ctx): State<AppContext>,
    ValidWith(Json(_params)): ValidWith<Json<CreatePost>>,
) -> Result<Response> {
    format::json(json!({ "ok": true }))
}

async fn counted(ValidWith(Json(_params)): ValidWith<Json<Counted>>) -> Result<Response> {
    format::json(json!({ "ok": true }))
}

async fn top_level_error() -> Result<Response> {
    Err(Error::Validation(title_too_short()))
}

async fn model_error() -> Result<Response> {
    Err(Error::Model(ModelError::Validation(title_too_short())))
}

/// One connection, so every query sees the same in-memory database.
async fn database() -> sea_orm::DatabaseConnection {
    let mut opt = sea_orm::ConnectOptions::new("sqlite::memory:");
    opt.min_connections(1).max_connections(1);
    let db = sea_orm::Database::connect(opt).await.expect("connect");
    for sql in [
        "CREATE TABLE categories (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, slug \
         TEXT NOT NULL UNIQUE, category_id INTEGER NOT NULL)",
        "INSERT INTO categories (id, name) VALUES (1, 'news')",
        "INSERT INTO posts (id, title, slug, category_id) VALUES (1, 'Hello', 'hello', 1)",
        "INSERT INTO posts (id, title, slug, category_id) VALUES (2, 'Other', 'other', 1)",
    ] {
        db.execute_unprepared(sql).await.expect("seed");
    }
    db
}

async fn context(mode: ValidationResponse) -> AppContext {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    ctx.db = database().await;
    ctx.config.errors.validation_response = mode;
    ctx
}

fn serve(ctx: AppContext) -> TestServer {
    let router = AppRoutes::empty()
        .add_route(
            Routes::new()
                .add("/signup", post(signup))
                .add("/signup_deprecated", post(signup_deprecated))
                .add("/posts", post(create_post))
                .add("/counted", post(counted))
                .add("/top_level_error", get(top_level_error))
                .add("/model_error", get(model_error)),
        )
        .to_router::<AppHook>(ctx, axum::Router::new())
        .unwrap();
    TestServer::builder().save_cookies().build(router).unwrap()
}

#[tokio::test]
async fn legacy_mode_keeps_400_body_byte_identical() {
    let server = serve(context(ValidationResponse::Legacy).await);

    for path in ["/signup", "/signup_deprecated"] {
        let res = server
            .post(path)
            .json(&json!({ "title": "Hello", "email": "nope" }))
            .await;
        assert_eq!(res.status_code(), StatusCode::BAD_REQUEST, "{path}");
        assert_eq!(
            res.text(),
            r#"{"errors":{"email":[{"code":"email","message":"is not an email","params":{"value":"nope"}}]}}"#,
            "{path}"
        );
    }

    let res = server
        .post("/signup")
        .json(&json!({ "title": "Hello", "email": "a@example.com" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
}

#[tokio::test]
async fn the_default_config_is_legacy() {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    ctx.db = database().await;
    let server = serve(ctx);
    let res = server
        .post("/signup")
        .json(&json!({ "title": "", "email": "a@example.com" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unprocessable_mode_returns_422_envelope() {
    let server = serve(context(ValidationResponse::UnprocessableEntity).await);

    let res = server
        .post("/signup")
        .json(&json!({ "title": "", "email": "nope" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res.text(),
        r#"{"error":"unprocessable_entity","description":"Validation failed","errors":{"email":["is not an email"],"title":["can't be blank"]}}"#
    );

    // A body that cannot be parsed is not a validation failure.
    let res = server
        .post("/signup")
        .json(&json!({ "title": "Hello" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res.text(), r#"{"error":"Bad Request"}"#);
}

#[tokio::test]
async fn model_validation_error_uses_same_envelope() {
    let server = serve(context(ValidationResponse::UnprocessableEntity).await);
    let expected = r#"{"error":"unprocessable_entity","description":"Validation failed","errors":{"title":["can't be blank"]}}"#;

    for path in ["/top_level_error", "/model_error"] {
        let res = server.get(path).await;
        assert_eq!(
            res.status_code(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{path}"
        );
        assert_eq!(res.text(), expected, "{path}");
    }

    let legacy = serve(context(ValidationResponse::Legacy).await);
    for path in ["/top_level_error", "/model_error"] {
        let res = legacy.get(path).await;
        assert_eq!(res.status_code(), StatusCode::BAD_REQUEST, "{path}");
        assert_eq!(
            res.text(),
            r#"{"errors":{"title":[{"code":"length","message":"can't be blank"}]}}"#,
            "{path}"
        );
    }
}

#[tokio::test]
async fn valid_with_unique_and_exists_hit_db() {
    let server = serve(context(ValidationResponse::UnprocessableEntity).await);

    let res = server
        .post("/posts")
        .json(&json!({ "title": "Again", "slug": "hello", "category_id": 99 }))
        .await;
    assert_eq!(res.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res.json::<serde_json::Value>(),
        json!({
            "error": "unprocessable_entity",
            "description": "Validation failed",
            "errors": {
                "slug": ["has already been taken"],
                "category_id": ["does not exist"],
            }
        })
    );

    let res = server
        .post("/posts")
        .json(&json!({ "title": "New", "slug": "brand-new", "category_id": 1 }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
}

#[tokio::test]
async fn unique_except_ignores_self() {
    let db = database().await;

    // Post 1 keeping its own slug is fine.
    let mut rules = Rules::new(&db);
    rules
        .unique_except("slug", posts::Column::Slug, "hello", posts::Column::Id, 1)
        .await
        .unwrap();
    assert!(rules.is_empty());
    assert!(rules.finish().is_ok());

    // Post 2 taking post 1's slug is not.
    let mut rules = Rules::new(&db);
    rules
        .unique_except("slug", posts::Column::Slug, "hello", posts::Column::Id, 2)
        .await
        .unwrap();
    let errors = rules.finish().unwrap_err();
    assert_eq!(
        errors.messages().get("slug"),
        Some(&vec!["has already been taken".to_string()])
    );

    // Without the exception, a row collides with itself.
    let mut rules = Rules::new(&db);
    rules
        .unique("slug", posts::Column::Slug, "hello")
        .await
        .unwrap();
    assert!(!rules.is_empty());
}

#[tokio::test]
async fn unique_skips_a_null_value() {
    let db = database().await;
    let mut rules = Rules::new(&db);
    rules
        .unique("slug", posts::Column::Slug, None::<String>)
        .await
        .unwrap();
    rules
        .unique_except(
            "slug",
            posts::Column::Slug,
            None::<String>,
            posts::Column::Id,
            1,
        )
        .await
        .unwrap();
    assert!(rules.is_empty());
}

#[tokio::test]
async fn a_rule_that_cannot_be_checked_is_a_500() {
    let mut ctx = context(ValidationResponse::UnprocessableEntity).await;
    ctx.db
        .execute_unprepared("DROP TABLE posts")
        .await
        .expect("drop");
    ctx.config.logger.enable = false;
    let server = serve(ctx);
    let res = server
        .post("/posts")
        .json(&json!({ "title": "New", "slug": "brand-new", "category_id": 1 }))
        .await;
    assert_eq!(res.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn async_rules_skipped_when_sync_fail() {
    let server = serve(context(ValidationResponse::UnprocessableEntity).await);

    let res = server.post("/counted").json(&json!({ "title": "" })).await;
    assert_eq!(res.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(COUNTED_RUNS.load(Ordering::SeqCst), 0);

    let res = server
        .post("/counted")
        .json(&json!({ "title": "Hello" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    assert_eq!(COUNTED_RUNS.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "auth_session")]
mod html {
    use loco_rs::{
        auth::session::Session,
        config::{Auth, SessionConfig},
    };

    use super::*;

    #[derive(Debug, Deserialize, Serialize, Validate)]
    struct PostForm {
        #[validate(length(min = 3, message = "is too short"))]
        title: String,
        #[serde(default)]
        password: String,
    }

    async fn page() -> Result<Response> {
        let html = loco_rs::controller::views::template(
            r#"<main>{% for kind, msg in flash() %}<p class="{{ kind }}">{{ msg }}</p>{% endfor %}<input name="title" value="{{ old(name="title") }}">{% for e in field_errors(name="title") %}<i>{{ e }}</i>{% endfor %}{% for e in field_errors(name="base") %}<b>{{ e }}</b>{% endfor %}[{{ old(name="password") }}]</main>"#,
            json!({}),
        )?;
        format::html(&html)
    }

    async fn create(
        session: Session,
        form: Result<Valid<Form<PostForm>>, Invalid>,
    ) -> Result<Response> {
        let Valid(Form(_params)) = match form {
            Ok(valid) => valid,
            Err(invalid) => {
                return Ok((invalid.flash(session)?, format::redirect("/page")?).into_response())
            }
        };
        Ok((
            session.flash("notice", "Saved")?,
            format::redirect("/page")?,
        )
            .into_response())
    }

    async fn server() -> TestServer {
        let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
        ctx.config.auth = Some(Auth {
            session: Some(SessionConfig {
                secret: Some("an-integration-test-secret-that-is-long-enough".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        });
        let router = AppRoutes::empty()
            .add_route(
                Routes::new()
                    .add("/page", get(page))
                    .add("/posts", post(create)),
            )
            .to_router::<AppHook>(ctx, axum::Router::new())
            .unwrap();
        TestServer::builder().save_cookies().build(router).unwrap()
    }

    #[tokio::test]
    async fn html_form_rejection_flashes_and_redirects() {
        let server = server().await;

        let res = server
            .post("/posts")
            .form(&[("title", "ab"), ("password", "hunter2")])
            .await;
        assert_eq!(res.status_code(), StatusCode::SEE_OTHER);

        let shown = server.get("/page").await.text();
        assert!(shown.contains("<i>is too short</i>"), "{shown}");
        assert!(
            shown.contains(r#"<input name="title" value="ab">"#),
            "{shown}"
        );
        assert!(
            shown.contains("[]"),
            "the password is never refilled: {shown}"
        );

        // Shown once.
        let again = server.get("/page").await.text();
        assert!(!again.contains("is too short"), "{again}");
    }

    #[tokio::test]
    async fn html_form_that_passes_reaches_the_handler() {
        let server = server().await;
        let res = server.post("/posts").form(&[("title", "Hello")]).await;
        assert_eq!(res.status_code(), StatusCode::SEE_OTHER);
        let shown = server.get("/page").await.text();
        assert!(shown.contains(r#"<p class="notice">Saved</p>"#), "{shown}");
    }

    #[tokio::test]
    async fn html_form_that_cannot_be_parsed_flashes_a_base_error() {
        let server = server().await;
        // No `title` at all: the form does not deserialize.
        let res = server.post("/posts").form(&[("other", "x")]).await;
        assert_eq!(res.status_code(), StatusCode::SEE_OTHER);
        let shown = server.get("/page").await.text();
        assert!(shown.contains("<b>Bad Request</b>"), "{shown}");
    }
}
