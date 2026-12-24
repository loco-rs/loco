//! [`ScopeError`]: a statement that had no database to run on, reported even when its result
//! is dropped.

use std::backtrace::Backtrace;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A statement without `.on(..)` that had nothing to run on: no database is in scope, or a
/// [`Db::begin`](crate::Db::begin) guard it does not name is open.
///
/// It is a mistake in the code, never in the data, and the statement did not run. So it is not
/// lost when nobody looks at it (`tokio::spawn` with the handle dropped, `let _ = ..`): once the
/// last copy is dropped without having been shown (`Display` or `Debug`), it is given to
/// [`on_unseen_scope_error`], or logged with `tracing::error!` when no function is set.
#[derive(Clone)]
pub struct ScopeError(Arc<Unseen>);

struct Unseen {
    message: &'static str,
    raised: Backtrace,
    seen: AtomicBool,
}

type Report = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;

/// What reports an unseen error, and the crates whose functions are not the app's.
static REPORT: RwLock<Option<(Report, &'static [&'static str])>> = RwLock::new(None);

/// Set what a [`ScopeError`] dropped unseen is given to: its message, and the place the
/// statement was run in when the backtrace has it: `app::posts::create (src/posts.rs:12)`, or
/// only `src/posts.rs:12` for a function the compiler inlined. One for the process; the last one set wins.
///
/// `libraries` are the crates between the app and this one, each as `"name::"`: the function
/// named is the first that is in none of them.
pub fn on_unseen_scope_error(
    libraries: &'static [&'static str],
    report: impl Fn(&str, Option<&str>) + Send + Sync + 'static,
) {
    *REPORT.write().unwrap_or_else(PoisonError::into_inner) = Some((Arc::new(report), libraries));
}

impl ScopeError {
    #[cold]
    pub(crate) fn new(message: &'static str) -> Self {
        Self(Arc::new(Unseen {
            message,
            raised: Backtrace::force_capture(),
            seen: AtomicBool::new(false),
        }))
    }

    /// What went wrong and how to fix it.
    #[must_use]
    pub fn message(&self) -> &str {
        self.0.seen.store(true, Ordering::Relaxed);
        self.0.message
    }
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl fmt::Debug for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ScopeError").field(&self.message()).finish()
    }
}

impl Drop for Unseen {
    fn drop(&mut self) {
        // A panic says more than this error, and a second one in here would abort.
        if *self.seen.get_mut() || std::thread::panicking() {
            return;
        }
        let trace = self.raised.to_string();
        let set = REPORT
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((report, libraries)) = set {
            report(self.message, raised_in(&trace, libraries).as_deref());
        } else {
            let place = raised_in(&trace, &[]);
            tracing::error!(place = place.as_deref(), "{}", self.message);
        }
    }
}

/// The crates a frame is not reported for: this one, the runtime's and the standard library's.
const LIBRARIES: [&str; 7] = [
    "loco_orm::",
    "tokio::",
    "futures_util::",
    "futures_core::",
    "std::",
    "core::",
    "alloc::",
];

/// Where Cargo and rustup keep the sources of dependencies and of the standard library.
const DEPENDENCIES: [&str; 3] = ["/rustc/", "/registry/src/", "/git/checkouts/"];

/// The first function of a printed backtrace that is neither this crate's, a runtime's, the
/// standard library's nor in `libraries`, with its line when the build has one: `app::posts::create (src/posts.rs:12)`.
///
/// Debug information gives a function that was inlined no crate, only `create<app::Post>` or
/// `{async_fn#0}`. Its file says whose it is, and is all that is reported: `src/posts.rs:12`.
fn raised_in(trace: &str, libraries: &[&str]) -> Option<String> {
    let frames = frames(trace);
    let is_library = |path: &str| {
        LIBRARIES
            .iter()
            .chain(libraries)
            .any(|library| path.starts_with(library))
    };
    // The folders of the libraries, as this trace prints them. An `impl app::Trait for String` is
    // named after the library's type and lies in the app, so those do not count.
    let folders: Vec<String> = frames
        .iter()
        .filter(|frame| !frame.name.contains(" as "))
        .filter(|frame| crate_path(frame.name).is_some_and(|path| is_library(&path)))
        .filter_map(|frame| {
            let file = frame.at?.replace('\\', "/");
            file.rfind("/src/").map(|end| file[..end + 5].to_string())
        })
        .collect();
    frames.iter().find_map(|frame| {
        if let Some(path) = crate_path(frame.name) {
            // `create::{{closure}}`, or `create::{closure#2}` in the v0 mangling.
            let name = frame.name.split("::{").next().unwrap_or(frame.name);
            return (!is_library(&path)).then(|| {
                frame
                    .at
                    .map_or_else(|| name.to_string(), |at| format!("{name} ({at})"))
            });
        }
        let file = frame.at?.replace('\\', "/");
        let library = DEPENDENCIES.iter().any(|part| file.contains(part))
            || folders.iter().any(|folder| file.starts_with(folder));
        (!library).then(|| frame.at.unwrap_or_default().to_string())
    })
}

/// One function of a printed backtrace, and its `path:line` when the build has it.
struct Frame<'a> {
    name: &'a str,
    at: Option<&'a str>,
}

fn frames(trace: &str) -> Vec<Frame<'_>> {
    let mut lines = trace.lines().map(str::trim).peekable();
    let mut frames = Vec::new();
    while let Some(line) = lines.next() {
        let Some((number, name)) = line.split_once(": ") else {
            continue;
        };
        if number.parse::<u32>().is_err() {
            continue;
        }
        let at = lines
            .peek()
            .and_then(|next| next.strip_prefix("at "))
            .map(|at| {
                // `path:line:column`, without the column.
                at.rsplit_once(':').map_or(at, |(place, _)| place)
            });
        frames.push(Frame { name, at });
    }
    frames
}

/// The path of the function or of its type, from the crate on; `None` when the name has no crate.
fn crate_path(name: &str) -> Option<String> {
    // `<T as Trait>::method`: `T` is whose code it is. `name[hash]::..` is a crate of the v0
    // mangling.
    let owner = name.trim_start_matches(['<', '&']);
    let owner = match owner.split_once('[') {
        Some((name, rest)) if rest.find("]::").is_some_and(|at| at <= 16) => {
            format!("{name}::")
        }
        _ => owner.to_string(),
    };
    // Generic arguments may name other crates.
    let path = owner.split('<').next().unwrap_or_default();
    (path.contains("::") && !path.starts_with('{')).then(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::raised_in;

    #[test]
    fn a_function_without_its_crate_is_judged_by_its_file() {
        for library_frame in [
            "{async_block#0}<app::models::Post>",
            "{impl#4}::create<app::models::Post>",
            "create<app::models::Post, app::models::Post>",
            "{closure#0}",
        ] {
            let library = format!(
                "   0: <loco_orm::error::scope::ScopeError>::new\n\
                 \x20            at /deps/loco-orm/src/error/scope.rs:47:21\n\
                 \x20  1: {library_frame}\n\
                 \x20            at /deps/loco-orm/src/write/build.rs:109:1\n\
                 \x20  2: poll<app::models::Post>\n\
                 \x20            at /rustc/48a2/library/core/src/future/future.rs:133:9\n\
                 \x20  3: poll<app::models::Post>\n\
                 \x20            at /home/.cargo/registry/src/index/pin-1.0.0/src/lib.rs:3:9\n\
                 \x20  4: <alloc::string::String as app::Shout>::shout\n\
                 \x20            at ./src/shout.rs:3:9\n"
            );
            // The app's own function, with and without its name.
            let inlined = format!(
                "{library}   5: {{async_fn#0}}\n             at ./src/controllers/posts.rs:44:48\n   \
                 6: app::controllers::outer\n             at ./src/controllers/outer.rs:2:1\n"
            );
            assert_eq!(
                raised_in(&inlined, &[]).as_deref(),
                Some("./src/controllers/posts.rs:44"),
                "{library_frame}"
            );
            let named = format!(
                "{library}   5: <app::Wrapper<loco_orm::Page>>::load::{{closure#0}}\n             \
                 at ./src/models/post.rs:7:5\n"
            );
            assert_eq!(
                raised_in(&named, &[]).as_deref(),
                Some("<app::Wrapper<loco_orm::Page>>::load (./src/models/post.rs:7)"),
                "{library_frame}"
            );
        }
    }

    #[test]
    fn the_first_frame_of_the_app_is_named() {
        let trace = "   0: std::backtrace::Backtrace::create\n\
                     \x20  1: loco_orm::error::scope::ScopeError::new\n\
                     \x20            at /src/scope.rs:40:21\n\
                     \x20  2: <loco_orm::query::Query<M> as core::future::Future>::poll\n\
                     \x20  3: framework::controller::run\n\
                     \x20  4: app::controllers::posts::create::{{closure}}::{{closure}}\n\
                     \x20            at ./src/controllers/posts.rs:12:30\n\
                     \x20  5: tokio::runtime::task::core::poll\n";
        assert_eq!(
            raised_in(trace, &["framework::"]).as_deref(),
            Some("app::controllers::posts::create (./src/controllers/posts.rs:12)")
        );
        assert_eq!(
            raised_in("   0: std::thread::start\n   1: __clone\n", &[]),
            None
        );
        assert_eq!(raised_in("disabled backtrace", &[]), None);
    }
}
