use loco_rs::prelude::*;

/// Serves the server-side rendered home page at `/`.
///
/// `format::render().view(..)` renders a template of `assets/views` with the
/// data you pass it.
#[debug_handler]
pub async fn index(ViewEngine(v): ViewEngine<TeraView>) -> Result<Response> {
    format::render().view(&v, "home/hello.html", data!({}))
}
