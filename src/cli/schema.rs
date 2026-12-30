//! `cargo loco help --json`: every command, its arguments and the shape of
//! what it prints, for scripts and agents that cannot read `--help`.
//!
//! The commands and arguments come from the clap definition, so they cannot
//! drift. The output shapes are declared here, one [`Spec`] per command; the
//! contract test fails when a command has no spec, or a spec has no command,
//! so adding a command means saying what it prints.

use clap::Command;
use serde_json::{json, Value};

use super::output::ExitCode;

/// What one command promises.
pub struct Spec {
    /// The command path (`db migrate`), or a prefix ending in ` *`
    /// (`generate *`) for a family of commands that print the same shape.
    pub path: &'static str,
    /// The fields of the success object besides `ok`, as `(name, type)`
    /// with a JSON-schema type (`string`, `boolean`, `array`, `object`, `number`), or `any`.
    pub fields: &'static [(&'static str, &'static str)],
    /// The command runs until it is stopped (a server, a watcher). `--json`
    /// then only shapes its failure, and nothing is printed on success.
    pub streaming: bool,
    /// The command opens an editor or asks a question when it has a
    /// terminal. Without one, and under `--json`, it exits 3
    /// ([`ExitCode::NeedsConfirmation`]) and `non_interactive` names the way
    /// to run it anyway. `console` also takes its lines from a pipe.
    pub interactive: bool,
    /// The flag that answers the question without a terminal, or the command
    /// that asks none.
    pub non_interactive: Option<&'static str>,
    /// The command changes the database, the files or the credentials.
    pub mutates: bool,
}

const OUTPUT: &[(&str, &str)] = &[("output", "array")];

const fn spec(path: &'static str, fields: &'static [(&'static str, &'static str)]) -> Spec {
    Spec {
        path,
        fields,
        streaming: false,
        interactive: false,
        non_interactive: None,
        mutates: false,
    }
}

const fn mutating(path: &'static str, fields: &'static [(&'static str, &'static str)]) -> Spec {
    Spec {
        mutates: true,
        ..spec(path, fields)
    }
}

const fn streaming(path: &'static str) -> Spec {
    Spec {
        streaming: true,
        ..spec(path, &[])
    }
}

/// Every command's spec.
pub const SPECS: &[Spec] = &[
    streaming("start"),
    streaming("watch"),
    streaming("scheduler"),
    // `more` entries were left out.
    spec("logs", &[("logs", "array"), ("more", "number")]),
    #[cfg(loco_db)]
    mutating("db create", &[("created", "boolean")]),
    #[cfg(loco_db)]
    mutating("db drop", &[("dropped", "boolean")]),
    #[cfg(loco_db)]
    spec("db status", OUTPUT),
    #[cfg(loco_db)]
    spec("db version", OUTPUT),
    #[cfg(loco_db)]
    spec("db abort-if-pending-migrations", OUTPUT),
    #[cfg(loco_db)]
    mutating("db *", OUTPUT),
    spec("routes", &[("routes", "array")]),
    spec("middleware", &[("middleware", "array")]),
    // A task's own `println!` goes to stderr under `--json`.
    mutating("task", OUTPUT),
    spec("jobs list", &[("jobs", "array"), ("more", "number")]),
    spec("jobs show", &[("job", "object")]),
    mutating("jobs retry", &[("retried", "number")]),
    mutating("jobs dump", &[("path", "string")]),
    // `path` with `--dump`.
    mutating("jobs purge", &[("output", "array"), ("path", "string")]),
    mutating("jobs *", OUTPUT),
    mutating("generate *", OUTPUT),
    mutating(
        "destroy",
        &[
            ("deleted", "array"),
            ("restored", "array"),
            ("left", "array"),
        ],
    ),
    spec(
        "doctor",
        &[
            ("checks", "array"),
            ("environment", "string"),
            ("config", "object"),
        ],
    ),
    spec("version", &[("version", "string")]),
    spec(
        "describe",
        &[
            ("app", "string"),
            ("models", "array"),
            ("routes", "array"),
            ("jobs", "array"),
            ("tasks", "array"),
        ],
    ),
    mutating("skills", &[("written", "array")]),
    #[cfg(all(feature = "console", loco_db))]
    Spec {
        interactive: true,
        non_interactive: Some("eval"),
        ..streaming("console")
    },
    #[cfg(all(feature = "console", loco_db))]
    spec(
        "eval",
        &[
            ("value", "any"),
            // Rows left out of `value`.
            ("more", "number"),
            ("sql", "array"),
            ("ms", "number"),
        ],
    ),
    #[cfg(all(feature = "console", loco_db))]
    mutating("runner", OUTPUT),
    #[cfg(loco_db)]
    Spec {
        interactive: true,
        non_interactive: Some("eval"),
        ..streaming("dbconsole")
    },
    #[cfg(debug_assertions)]
    spec("test", &[]),
    // `--fix` answers with `fixes`, the file comparison with `files`.
    Spec {
        interactive: true,
        non_interactive: Some("--yes"),
        mutates: true,
        ..spec(
            "app update",
            &[
                ("files", "array"),
                ("fixes", "array"),
                ("left_out", "array"),
            ],
        )
    },
    Spec {
        interactive: true,
        non_interactive: Some("--from-file"),
        mutates: true,
        ..spec(
            "credentials edit",
            &[
                ("environment", "string"),
                ("file", "string"),
                ("changed", "boolean"),
                ("key_created", "boolean"),
            ],
        )
    },
    spec(
        "credentials show",
        &[("environment", "string"), ("credentials", "object")],
    ),
    spec(
        "credentials fetch",
        &[
            ("environment", "string"),
            ("name", "string"),
            ("value", "any"),
        ],
    ),
    spec(
        "config show",
        &[("environment", "string"), ("config", "object")],
    ),
    spec(
        "help",
        &[
            ("version", "string"),
            ("exit_codes", "object"),
            ("error", "object"),
            ("global_args", "array"),
            ("commands", "array"),
        ],
    ),
];

/// The spec of a command path, an exact entry before a `family *` one.
#[must_use]
pub fn find(path: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.path == path).or_else(|| {
        SPECS.iter().find(|s| {
            s.path
                .strip_suffix(" *")
                .is_some_and(|family| path.split(' ').next() == Some(family))
        })
    })
}

/// The leaf commands of `root` as paths (`db migrate`), without clap's own
/// `help` subcommand.
#[must_use]
pub fn leaves(root: &Command) -> Vec<(String, &Command)> {
    fn walk<'a>(cmd: &'a Command, prefix: &str, out: &mut Vec<(String, &'a Command)>) {
        let subs: Vec<&Command> = cmd
            .get_subcommands()
            // clap adds a `help` subcommand to every command that has
            // subcommands; the root's own `help` is ours.
            .filter(|c| c.get_name() != "help" || prefix.is_empty())
            .collect();
        if subs.is_empty() && !prefix.is_empty() {
            out.push((prefix.to_string(), cmd));
        }
        for sub in subs {
            let path = if prefix.is_empty() {
                sub.get_name().to_string()
            } else {
                format!("{prefix} {}", sub.get_name())
            };
            walk(sub, &path, out);
        }
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out
}

fn schema_of(spec: &Spec) -> Value {
    if spec.streaming {
        return json!({ "streaming": true, "note": "runs until stopped and prints no object while it runs (`scheduler --list` prints {output}); --json shapes failures, and {\"ok\":true} only if it returns" });
    }
    let mut props = serde_json::Map::new();
    props.insert("ok".into(), json!({ "const": true }));
    for (name, ty) in spec.fields {
        // `any` has no JSON-schema type: the empty schema takes every value.
        let schema = if *ty == "any" {
            json!({})
        } else {
            json!({ "type": ty })
        };
        props.insert((*name).into(), schema);
    }
    json!({ "type": "object", "required": ["ok"], "properties": props })
}

/// The failure object every command prints under `--json`.
#[must_use]
pub fn error_schema() -> Value {
    json!({
        "type": "object",
        "required": ["ok", "error"],
        "properties": {
            "ok": { "const": false },
            "error": {
                "type": "object",
                "required": ["code", "message", "hint"],
                "properties": {
                    "code": { "type": "string", "pattern": "^[a-z][a-z0-9_]*$" },
                    "message": { "type": "string" },
                    "hint": { "type": "string" },
                },
            },
        },
    })
}

fn arg_json(arg: &clap::Arg) -> Value {
    let mut default: Vec<String> = arg
        .get_default_values()
        .iter()
        .map(|v| v.to_string_lossy().to_string())
        .collect();
    // A default that the command applies itself (`LOCO_ENV` comes before that of
    // `--environment`) is only in the help text.
    let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
    if let Some((_, rest)) = help.split_once("[default: ")
        && let Some((value, _)) = rest.split_once(']')
    {
        default.push(value.to_string());
    }
    json!({
        "name": arg.get_id().as_str(),
        "long": arg.get_long(),
        "short": arg.get_short().map(|c| c.to_string()),
        "help": arg.get_help().map(ToString::to_string),
        "required": arg.is_required_set(),
        "positional": arg.is_positional(),
        "takes_value": arg.get_action().takes_values(),
        "multiple": arg.get_num_args().is_some_and(|r| r.max_values() > 1),
        "value_name": arg.get_value_names().map(|v| v.iter().map(ToString::to_string).collect::<Vec<_>>()),
        "default": default,
        "possible_values": arg.get_possible_values().iter().map(|v| v.get_name().to_string()).collect::<Vec<_>>(),
    })
}

/// The arguments of the command at `path`: its own, and those that its parents
/// give to every command under them (`db -v`).
fn user_args(root: &Command, path: &str) -> Vec<Value> {
    let mut args = Vec::new();
    let mut cmd = root;
    let mut names = path.split(' ').peekable();
    while let Some(sub) = names.next().and_then(|name| cmd.find_subcommand(name)) {
        let last = names.peek().is_none();
        args.extend(
            sub.get_arguments()
                .filter(|a| last || a.is_global_set())
                .filter(|a| !a.is_hide_set())
                .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
                .map(arg_json),
        );
        cmd = sub;
    }
    args
}

/// The document `help --json` prints: of the command `of` and those under it,
/// or of them all when `of` is empty.
#[must_use]
pub fn document(root: &Command, version: &str, of: &str) -> Value {
    let global_args: Vec<Value> = root
        .get_arguments()
        .filter(|a| a.is_global_set() && !matches!(a.get_id().as_str(), "help" | "version"))
        .map(arg_json)
        .collect();
    let commands: Vec<Value> = leaves(root)
        .into_iter()
        .filter(|(path, _)| {
            of.is_empty()
                || path
                    .strip_prefix(of)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
        .map(|(path, cmd)| {
            let spec = find(&path);
            json!({
                "name": path,
                "about": cmd.get_about().map(ToString::to_string),
                "args": user_args(root, &path).into_iter()
                    .filter(|a| !a["long"].as_str().is_some_and(|l| l == "json" || l == "yes" || l == "environment"))
                    .collect::<Vec<_>>(),
                "output": spec.map(schema_of),
                "streaming": spec.is_some_and(|s| s.streaming),
                "interactive": spec.is_some_and(|s| s.interactive),
                "non_interactive": spec.and_then(|s| s.non_interactive),
                "mutates": spec.is_some_and(|s| s.mutates),
            })
        })
        .collect();
    json!({
        "version": version,
        "exit_codes": {
            "0": "ok",
            "1": "error: the command ran and failed",
            "2": "usage: an unknown command or flag, or an argument that cannot be used",
            "3": "needs confirmation: it would prompt (see non_interactive), or it would write without --write",
            "4": "not found: the named task, generator, record or file does not exist",
        },
        "error": error_schema(),
        "global_args": global_args,
        "commands": commands,
    })
}

/// The exit codes, for the contract test.
#[must_use]
pub const fn exit_codes() -> [ExitCode; 5] {
    [
        ExitCode::Ok,
        ExitCode::Error,
        ExitCode::Usage,
        ExitCode::NeedsConfirmation,
        ExitCode::NotFound,
    ]
}
