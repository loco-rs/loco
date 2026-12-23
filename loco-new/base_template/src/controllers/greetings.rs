//! The page at `/`, an Inertia page with a form.

use loco_rs::prelude::*;
use serde::Deserialize;

/// What the form sends.
#[derive(FilteredDebug, Deserialize, Validate)]
#[validate(crate = "loco_rs::validator")]
pub struct GreetingParams {
    #[validate(length(min = 2, max = 50, message = "must be 2 to 50 characters long"))]
    pub name: String,
}

/// `GET /` renders `frontend/src/pages/Home.tsx` with these props.
#[debug_handler(state = AppContext)]
pub async fn index(State(ctx): State<AppContext>, inertia: Inertia) -> Result<Response> {
    inertia.render("Home", data!({ "server_time": ctx.clock.now() }))
}

/// `POST /greetings` goes back to the page, with a message for a valid name
/// and the validation errors for any other.
#[debug_handler(state = AppContext)]
pub async fn create(
    inertia: Inertia,
    session: Session,
    form: Result<Valid<Json<GreetingParams>>, Invalid>,
) -> Result<Response> {
    let session = match form {
        Ok(Valid(Json(params))) => session.flash("notice", format!("Hello, {}!", params.name))?,
        Err(invalid) => invalid.flash_errors(session)?,
    };
    Ok((session, inertia.redirect("/")?).into_response())
}
