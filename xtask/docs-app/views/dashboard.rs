use loco_rs::prelude::*;

pub fn home(v: impl ViewRenderer) -> Result<impl IntoResponse> {
    format::view(&v, "home/hello.html", data!({}))
}
