//! What the pages of a React scaffold use of the app's own `frontend/`. `loco new` writes it all;
//! an app made with Loco 1.x lacks some.

use std::path::{Path, PathBuf};

use crate::{files, Error, Result};

const PAGER_PATH: &str = "frontend/src/pager.ts";
const CLIENT_PATH: &str = "frontend/src/api/client.ts";
const PAGER: &str = include_str!("frontend/pager.ts");
/// `ApiClientError` with `errors`, and what fills it.
const ERRORS: &str = include_str!("frontend/client_errors.ts");
/// The same part of the client Loco 1.x wrote.
const ERRORS_1X: &str = include_str!("frontend/client_errors_1x.ts");
/// How the rest of that client uses it, then and now.
const USES: [(&str, &str); 2] = [
    (
        "  const errorBody = await parseErrorBody(res);\n",
        "  const parsed = await parseErrorBody(res);\n",
    ),
    (
        "  throw new ApiClientError(res.status, errorBody);\n",
        "  throw new ApiClientError(\n    res.status,\n    parsed.body,\n    parsed.errors,\n    \
         parsed.message,\n  );\n",
    ),
];

/// A file to write, and what to say about it.
pub(crate) struct Missing {
    pub(crate) path: PathBuf,
    pub(crate) content: String,
    pub(crate) message: String,
}

/// The files the pages need and the app lacks; none in an app `loco new` of this version wrote.
///
/// # Errors
///
/// When the API client has no `errors` and is not the one Loco 1.x wrote, so that it is for the
/// app's author to change.
pub(crate) fn missing(root: &Path, client: bool) -> Result<Vec<Missing>> {
    let mut out = Vec::new();
    let pager = root.join(PAGER_PATH);
    if !pager.exists() {
        out.push(Missing {
            path: pager,
            content: PAGER.to_string(),
            message: format!("Frontend type `Pager` was added in `{PAGER_PATH}`."),
        });
    }
    let path = root.join(CLIENT_PATH);
    if client && let Some(content) = with_errors(files::read_to_string(&path).ok())? {
        out.push(Missing {
            path,
            content,
            message: format!(
                "`ApiClientError` in `{CLIENT_PATH}` now has `errors`, the messages of a \
                 validation per field."
            ),
        });
    }
    Ok(out)
}

/// The API client with `ApiClientError.errors`; `None` when it has it.
fn with_errors(client: Option<String>) -> Result<Option<String>> {
    let refused = |what: &str| {
        Err(Error::Message(format!(
            "nothing was generated: {what}. The pages show the messages of a validation from \
             `ApiClientError.errors` (`Partial<Record<string, string[]>>`, a public field of the \
             class in `{CLIENT_PATH}`, `{{}}` when there are none). Add it and generate again; \
             `loco new --assets clientside` writes a client that has it"
        )))
    };
    let Some(client) = client else {
        return refused(&format!("there is no `{CLIENT_PATH}`"));
    };
    let text = client.replace("\r\n", "\n");
    let Some((_, class)) = text.split_once("class ApiClientError") else {
        return refused(&format!("`{CLIENT_PATH}` has no class `ApiClientError`"));
    };
    let class = class.split_once("\n}").map_or(class, |(class, _)| class);
    if class
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| word == "errors")
    {
        return Ok(None);
    }
    let is_1x = text.contains(ERRORS_1X) && USES.iter().all(|(old, _)| text.contains(old));
    if !is_1x {
        return refused(&format!(
            "`ApiClientError` in `{CLIENT_PATH}` has no `errors`, and the file is not the one Loco \
             wrote, so it is left as it is"
        ));
    }
    let mut out = text.replacen(ERRORS_1X, ERRORS, 1);
    for (old, new) in USES {
        out = out.replacen(old, new, 1);
    }
    Ok(Some(if client.contains("\r\n") {
        out.replace('\n', "\r\n")
    } else {
        out
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT_1X: &str = include_str!("../tests/fixtures/client_1x.ts");

    fn new_app(path: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../loco-new/base_template");
        std::fs::read_to_string(root.join(path)).unwrap()
    }

    #[test]
    fn it_is_what_a_new_app_has() {
        assert_eq!(new_app(PAGER_PATH), PAGER);
        let client = new_app(CLIENT_PATH);
        assert!(client.contains(ERRORS));
        assert!(with_errors(Some(client)).unwrap().is_none());
    }

    /// The client of 1.x becomes the new one, but for the address it signs in at.
    #[test]
    fn a_client_of_1x_gets_the_errors() {
        let client = with_errors(Some(CLIENT_1X.to_string())).unwrap().unwrap();
        let sign_in = |line: &&str| !line.contains("isSignIn") && !line.contains("from signing in");
        let new = new_app(CLIENT_PATH);
        let new: Vec<&str> = new.lines().filter(sign_in).collect();
        let old = client.replace("  if (res.status === 401) {\n", "");
        assert_eq!(old.lines().collect::<Vec<_>>(), new);
        assert!(with_errors(Some(client)).unwrap().is_none());

        let crlf = CLIENT_1X.replace('\n', "\r\n");
        let crlf = with_errors(Some(crlf)).unwrap().unwrap();
        assert!(!crlf.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn a_client_of_the_apps_own_is_left_to_its_author() {
        let edited = CLIENT_1X.replace("in data &&", "in data ||");
        for client in [None, Some(edited), Some("export {}\n".to_string())] {
            let error = with_errors(client).unwrap_err().to_string();
            assert!(error.contains("nothing was generated"), "{error}");
            assert!(error.contains("ApiClientError"), "{error}");
        }
    }
}
