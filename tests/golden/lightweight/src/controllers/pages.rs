use loco_rs::prelude::*;

pub async fn index(State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}

pub async fn home(State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}

pub async fn about(State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}
