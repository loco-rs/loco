//! Compiles `db/schema.rs` into the app, for `cargo loco db schema load`.

use std::{fs, path::Path};

use super::{job::indent_of, Result};

const APP: &str = "src/app.rs";

/// Returns the dumped schema from `Hooks::schema` in `src/app.rs`. `false` when
/// it is there already, or there is no `impl Hooks` to add it to.
///
/// # Errors
///
/// When the file cannot be read or written.
pub fn wire(root: &Path) -> Result<bool> {
    let path = root.join(APP);
    let Some(wired) = path
        .exists()
        .then(|| fs::read_to_string(&path))
        .transpose()?
        .and_then(|content| with_schema(&content))
    else {
        return Ok(false);
    };
    fs::write(path, wired)?;
    Ok(true)
}

fn with_schema(content: &str) -> Option<String> {
    if content.contains("fn schema(") {
        return None;
    }
    let mut lines: Vec<&str> = content.lines().collect();
    let hooks = lines
        .iter()
        .position(|line| line.contains("impl Hooks for "))?;
    let indent = indent_of(lines[hooks]).to_string();
    let end = hooks
        + lines[hooks..]
            .iter()
            .position(|line| line.trim_end() == format!("{indent}}}"))?;
    let method = format!(
        "\n{indent}    fn schema() -> Option<fn(&mut loco_rs::orm::migrate::Schema)> {{\n\
         {indent}        Some(schema::schema)\n\
         {indent}    }}"
    );
    let module = format!(
        "\n{indent}/// The database as `cargo loco db schema dump` last wrote it.\n\
         {indent}mod schema {{\n\
         {indent}    #[allow(unused_imports)]\n\
         {indent}    use loco_rs::orm as loco_orm;\n\n\
         {indent}    include!(\"../db/schema.rs\");\n\
         {indent}}}"
    );
    lines.insert(end, &method);
    lines.insert(end + 2, &module);
    let mut out = lines.join("\n");
    if content.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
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
            "pub struct App;\n\nimpl Hooks for App {\n    fn a() {\n    }\n\n    \
             fn schema() -> Option<fn(&mut loco_rs::orm::migrate::Schema)> {\n        \
             Some(schema::schema)\n    }\n}\n\n\
             /// The database as `cargo loco db schema dump` last wrote it.\n\
             mod schema {\n    #[allow(unused_imports)]\n    use loco_rs::orm as loco_orm;\n\n    include!(\"../db/schema.rs\");\n}\n"
        );
        assert_eq!(with_schema(&wired), None);
        assert_eq!(with_schema("fn main() {}\n"), None);
    }
}
