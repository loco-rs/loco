//! `path(handler, params)` in a handler and `path(to=..)` in a Tera view both
//! read the route table of the app that is serving the request.
use loco_rs::{boot, prelude::*, tests_cfg, tests_cfg::db::AppHook};

use crate::infra_cfg;

mod posts {
    use loco_rs::prelude::*;
    use serde_json::json;

    pub async fn show(Path(id): Path<i64>) -> Result<Response> {
        format::text(&format!("post {id}"))
    }

    pub async fn comment(Path((id, comment_id)): Path<(i64, i64)>) -> Result<Response> {
        format::text(&format!("post {id} comment {comment_id}"))
    }

    /// Answers with the path of [`show`], built from the route itself.
    pub async fn link(Path(id): Path<i64>) -> Result<Response> {
        format::text(&path(show, id)?)
    }

    pub async fn literal_link() -> Result<Response> {
        format::text(&path(show, 7)?)
    }

    pub async fn named_link() -> Result<Response> {
        format::text(&path(comment, [("id", 7), ("comment_id", 3)])?)
    }

    pub async fn view() -> Result<Response> {
        format::template(
            "<a href=\"{{ path(to='posts::show', id=7) }}\">post</a>",
            json!({}),
        )
    }

    pub async fn unknown_view() -> Result<Response> {
        format::template("{{ path(to='posts::nope', id=7) }}", json!({}))
    }

    pub fn draw(routes: &mut RouteSet) {
        routes.scope("/api/posts", |posts| {
            posts.get("/{id}", show);
            posts.get("/{id}/comments/{comment_id}", comment);
            posts.get("/{id}/link", link);
            posts.get("/links/literal", literal_link);
            posts.get("/links/named", named_link);
            posts.get("/links/view", view);
            posts.get("/links/unknown", unknown_view);
        });
    }
}

async fn start(port: i32) -> (AppContext, tokio::task::JoinHandle<()>) {
    let mut ctx = tests_cfg::app::get_app_context().await;
    let mut routes = RouteSet::new();
    posts::draw(&mut routes);
    ctx.routes = RouteTable::from_routes(&routes);
    let router =
        boot::build_router::<AppHook>(routes, ctx.clone(), axum::Router::new()).expect("to router");
    let boot = boot::BootResult {
        app_context: ctx.clone(),
        router: Some(router),
        worker: None,
        run_scheduler: false,
    };
    let handle = infra_cfg::server::start_from_boot(boot, Some(port)).await;
    (ctx, handle)
}

async fn get_text(port: i32, path: &str) -> (u16, String) {
    let res = reqwest::get(format!(
        "{}{}",
        get_base_url_port(port),
        path.trim_start_matches('/')
    ))
    .await
    .expect("Valid response");
    let status = res.status().as_u16();
    (status, res.text().await.expect("text response"))
}

#[tokio::test]
async fn path_in_a_handler_and_in_a_view() {
    let port = get_available_port().await;
    let (ctx, handle) = start(port).await;

    assert_eq!(
        get_text(port, "/api/posts/links/literal").await,
        (200, "/api/posts/7".to_string())
    );
    assert_eq!(
        get_text(port, "/api/posts/42/link").await,
        (200, "/api/posts/42".to_string())
    );
    assert_eq!(
        get_text(port, "/api/posts/links/named").await,
        (200, "/api/posts/7/comments/3".to_string())
    );
    // The path the handler built is one the router answers.
    assert_eq!(
        get_text(port, "/api/posts/7").await,
        (200, "post 7".to_string())
    );

    assert_eq!(
        get_text(port, "/api/posts/links/view").await,
        (200, "<a href=\"/api/posts/7\">post</a>".to_string())
    );
    // An unknown name is an error of the render, not an empty href.
    assert_eq!(get_text(port, "/api/posts/links/unknown").await.0, 500);

    // The same table, outside a request, through the context.
    assert_eq!(ctx.path(posts::show, 7).unwrap(), "/api/posts/7");
    assert_eq!(
        ctx.url_for(posts::show, 7).unwrap(),
        format!("{}/api/posts/7", ctx.config.server.full_url())
    );
    // Outside a request there is no table for the free function to read.
    assert!(path(posts::show, 7).is_err());

    handle.abort();
}
