//! Compiles `db/schema.rs` into the app, for `cargo loco db schema load`.

use std::path::Path;

use crate::{
    files,
    wiring::{self, Place},
    Result,
};

const APP: &str = "src/app.rs";

/// Returns the dumped schema from `Hooks::schema` in `src/app.rs`. `false` when
/// it is there already, or there is no `impl Hooks` to add it to.
///
/// # Errors
///
/// When the file cannot be read or written.
pub fn wire(root: &Path) -> Result<bool> {
    let path = root.join(APP);
    if !files::exists(&path) {
        return Ok(false);
    }
    let Some(wired) = with_schema(&files::read_to_string(&path)?) else {
        return Ok(false);
    };
    files::transaction(|| -> Result<()> { Ok(files::write(&path, wired)?) })?;
    Ok(true)
}

const METHOD: &str = "\
fn schema() -> Option<fn(&mut loco_rs::orm::migrate::Schema)> {
    Some(schema::schema)
}";

const MODULE: &str = "
/// The database as `cargo loco db schema dump` last wrote it.
mod schema {
    #[allow(unused_imports)]
    use loco_rs::orm as loco_orm;

    include!(\"../db/schema.rs\");
}
";

fn with_schema(content: &str) -> Option<String> {
    if content.contains("fn schema(") {
        return None;
    }
    let wired = wiring::add(content, &Place::Hooks, METHOD).ok()?;
    Some(wired.trim_end().to_string() + "\n" + MODULE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dump_is_returned_from_hooks_once() {
        let app = "pub struct App;\n\nimpl Hooks for App {\n    fn a() {\n    }\n}\n";
        let wired = with_schema(app).unwrap();
        assert_eq!(
            wired,
            "pub struct App;\n\nimpl Hooks for App {\n    \
             fn schema() -> Option<fn(&mut loco_rs::orm::migrate::Schema)> {\n        \
             Some(schema::schema)\n    }\n\n    fn a() {\n    }\n}\n\n\
             /// The database as `cargo loco db schema dump` last wrote it.\n\
             mod schema {\n    #[allow(unused_imports)]\n    use loco_rs::orm as loco_orm;\n\n    include!(\"../db/schema.rs\");\n}\n"
        );
        assert_eq!(with_schema(&wired), None);
        assert_eq!(with_schema("fn main() {}\n"), None);
    }
}
