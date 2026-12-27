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

/// Set what a [`ScopeError`] dropped unseen is given to: its message, and the function the
/// statement was run in when the backtrace names it. One for the process; the last one set wins.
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

/// A backtrace prints a file below the working directory as `./src/posts.rs`.
fn absolute(at: &str) -> String {
    at.strip_prefix("./")
        .and_then(|rest| Some(std::env::current_dir().ok()?.join(rest)))
        .map_or_else(|| at.to_string(), |path| path.display().to_string())
}

/// The first function of a printed backtrace that is neither this crate's, a runtime's, the
/// standard library's nor in `libraries`, with its line when the build has one: `app::posts::create (src/posts.rs:12)`.
fn raised_in(trace: &str, libraries: &[&str]) -> Option<String> {
    frames(trace, libraries)
        .into_iter()
        .next()
        .map(Frame::named)
}

/// The app's functions that led here, innermost first, as Ruby prints a frame:
/// `src/posts.rs:12:in app::posts::create`. A build without line tables has the names only; `called_at` is the
/// line of the innermost one.
#[cold]
pub(crate) fn app_frames(called_at: Option<&std::panic::Location<'_>>) -> Vec<String> {
    let trace = Backtrace::force_capture().to_string();
    let mut frames = frames(&trace, &[]);
    if let (Some(first), Some(called)) = (frames.first_mut(), called_at)
        && first.at.is_none()
    {
        first.at = Some(format!("{}:{}", called.file(), called.line()));
    }
    let mut lines: Vec<String> = frames.into_iter().map(Frame::ruby).collect();
    // A closure and the function it is in have one name.
    lines.dedup();
    lines
}

/// A frame of the app: its function, and `file:line` when the build has it.
struct Frame {
    name: String,
    at: Option<String>,
}

impl Frame {
    fn named(self) -> String {
        match self.at {
            // `{async_fn#0}` says nothing.
            Some(at) if self.name.starts_with('{') => at,
            Some(at) => format!("{} ({at})", self.name),
            None => self.name,
        }
    }

    fn ruby(self) -> String {
        match self.at {
            Some(at) => format!("{at}:in {}", self.name),
            None => self.name,
        }
    }
}

/// The frames of a printed backtrace that [`raised_in`] chooses from.
fn frames(trace: &str, libraries: &[&str]) -> Vec<Frame> {
    const LIBRARIES: [&str; 7] = [
        "loco_orm::",
        "tokio::",
        "futures_util::",
        "futures_core::",
        "std::",
        "core::",
        "alloc::",
    ];
    // Where the sources of the standard library and of an app's dependencies are.
    const DEPENDENCIES: [&str; 4] = [
        "/rustc/",
        "/rustlib/src/",
        "/registry/src/",
        "/git/checkouts/",
    ];
    let own_source = file!().replace('\\', "/");
    let own_source = own_source.trim_end_matches("error/scope.rs").to_string();
    let mut found = Vec::new();
    let mut lines = trace.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        let Some((number, name)) = line.split_once(": ") else {
            continue;
        };
        if number.parse::<u32>().is_err() {
            continue;
        }
        // `<T as Trait>::method`: `T` is whose code it is. `name[hash]::..` is a crate of the
        // v0 mangling.
        let owner = name.trim_start_matches(['<', '&']);
        let owner = match owner.split_once('[') {
            Some((name, rest)) if rest.find("]::").is_some_and(|at| at <= 16) => {
                format!("{name}::")
            }
            _ => owner.to_string(),
        };
        let at = lines
            .peek()
            .and_then(|next| next.strip_prefix("at "))
            .map(|at| {
                // `path:line:column`, without the column.
                at.rsplit_once(':').map_or(at, |(place, _)| place)
            });
        if LIBRARIES
            .iter()
            .chain(libraries)
            .any(|library| owner.starts_with(library))
        {
            continue;
        }
        // An inlined frame names no crate (`{async_fn#0}`, `count<app::Post>`): its file says
        // whose it is. So it does for `<Post as Model>::count`, which is on the app's type but
        // is this crate's code when the trait provides it; a build without line tables only has
        // the trait's name to go by.
        let names_a_crate =
            !name.starts_with('{') && name.split('<').next().is_some_and(|n| n.contains("::"));
        let foreign = match at {
            Some(at) if !names_a_crate => {
                let at = absolute(at).replace('\\', "/");
                at.contains(&own_source) || DEPENDENCIES.iter().any(|dir| at.contains(dir))
            }
            Some(_) => false,
            None => !owner.contains("::") || name.contains(" as loco_orm"),
        };
        if foreign {
            continue;
        }
        // `create::{{closure}}`, or `create::{closure#2}` in the v0 mangling.
        let name = name.split("::{").next().unwrap_or(name).to_string();
        found.push(Frame {
            name,
            at: at.map(ToOwned::to_owned),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::raised_in;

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

    /// The names a build with line tables, and one without, print for this crate's own code.
    #[test]
    fn this_crates_code_on_the_apps_type_is_not_named() {
        let source = file!();
        let trace = format!(
            "   0: {{async_block#0}}<app::models::Post>\n\
             \x20            at {source}:109:9\n\
             \x20  1: count<app::models::Post>\n\
             \x20            at {source}:12:9\n\
             \x20  2: <app::models::Post as loco_orm::model::Model>::count\n\
             \x20            at {source}:14:9\n\
             \x20  3: <app::models::Post as loco_orm::model::Model>::count\n\
             \x20  4: <app::models::Post as loco_orm::callbacks::Callbacks>::after_save\n\
             \x20            at /srv/app/src/models/post.rs:7:5\n"
        );
        let inlined = format!(
            "   0: {{async_block#0}}<app::models::Post>\n\
             \x20            at {source}:109:9\n\
             \x20  1: {{impl#4}}::create<app::models::Post>\n\
             \x20            at {source}:110:9\n\
             \x20  1: poll<alloc::boxed::Box<app::models::Post>>\n\
             \x20            at /rustc/88d9/library/core/src/future/future.rs:133:9\n\
             \x20  2: with_mut<app::models::Post>\n\
             \x20            at /root/.cargo/registry/src/index/tokio-1.55.0/src/loom.rs:16:9\n\
             \x20  3: {{async_fn#0}}\n\
             \x20            at /srv/app/src/jobs/tidy.rs:21:9\n"
        );
        assert_eq!(
            raised_in(&inlined, &[]).as_deref(),
            Some("/srv/app/src/jobs/tidy.rs:21")
        );
        assert_eq!(
            raised_in(&trace, &[]).as_deref(),
            Some("<app::models::Post as loco_orm::callbacks::Callbacks>::after_save (/srv/app/src/models/post.rs:7)")
        );
    }
}
