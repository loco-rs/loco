//! `cargo loco app update`, Rails' `app:update`: see [`loco_gen::app_update`].

use std::fmt::Write as _;
use std::{
    io::{BufRead, Write},
    path::Path,
    process::Command,
};

use clap::Subcommand;
use include_dir::{include_dir, Dir, DirEntry};
use loco_gen::app_update::{self, diff, fix::Fix, template::Templates, FileUpdate};
use serde_json::{json, Value};

use super::{
    output::{self, CliError, OutputArgs, OutputFormat},
    Reply,
};

#[derive(Debug, Subcommand)]
pub(super) enum AppCommands {
    /// Compare the app with what `loco new` of this version writes, file by
    /// file, and apply what you accept
    #[command(after_help = "Examples:
 $ cargo loco app update            ask about each changed file
 $ cargo loco app update --pretend  show the differences, change nothing
 $ cargo loco app update --yes      take every change
 $ cargo loco app update --fix      apply code changes, such as renames")]
    Update {
        /// Compare every file of the template, not only the framework's own
        /// (config, bin, CI and tooling files). Asks about each: not with `--yes`
        #[arg(long, conflicts_with = "fix")]
        all: bool,
        /// Apply mechanical code changes instead of comparing files
        #[arg(long)]
        fix: bool,
        /// Report what would change and change nothing
        #[arg(long)]
        pretend: bool,
    },
}

/// `loco new`'s templates and what its script copies, from the build script.
static TEMPLATES: Dir<'_> = include_dir!("$OUT_DIR/base_template");
const OPERATIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/app_update_ops.json"));

fn templates() -> Result<Templates, CliError> {
    let mut files = std::collections::BTreeMap::new();
    let mut pending = vec![&TEMPLATES];
    while let Some(dir) = pending.pop() {
        for entry in dir.entries() {
            match entry {
                DirEntry::Dir(dir) => pending.push(dir),
                DirEntry::File(file) => {
                    let path = file.path().to_string_lossy().replace('\\', "/");
                    files.insert(path, file.contents().into());
                }
            }
        }
    }
    Templates::new(OPERATIONS, files).map_err(failed)
}

/// Runs the command; the caller prints the outcome.
pub(super) fn run(command: &AppCommands, flags: OutputArgs) -> Result<Reply, CliError> {
    let AppCommands::Update { all, fix, pretend } = command;
    // With `--all` the plan holds the app's own code: taking it unasked would
    // overwrite the routes, the migration list and the rest.
    if *all && flags.yes && !*pretend {
        return Err(CliError::usage(
            "usage",
            "`--all` asks about each file; it cannot take them all with `--yes`",
        )
        .hint(
            "run `app update --all` in a terminal, or `--all --pretend` to see the differences",
        ));
    }
    let mode = if *pretend {
        Mode::Pretend
    } else if flags.yes {
        Mode::Yes
    } else if flags.format() == OutputFormat::Text && output::is_interactive(false) {
        Mode::Ask
    } else {
        Mode::CannotAsk
    };
    let stdin = std::io::stdin();
    let mut prompt = Prompt {
        input: stdin.lock(),
        out: std::io::stdout(),
        all: false,
    };
    let root = std::env::current_dir().map_err(failed)?;
    if *fix {
        run_fixes(&root, mode, &mut prompt)
    } else {
        let plan = app_update::plan(&root, *all, &templates()?).map_err(failed)?;
        run_files(&root, &plan, mode, &mut prompt)
    }
}

fn failed(error: impl std::fmt::Display) -> CliError {
    CliError::new("app_update_failed", error.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Report only.
    Pretend,
    /// Take every change.
    Yes,
    /// Ask about each.
    Ask,
    /// A change would need an answer nobody can give.
    CannotAsk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    No,
    Merge,
    Quit,
}

struct Prompt<R, W> {
    input: R,
    out: W,
    /// `a`: yes to everything left.
    all: bool,
}

impl<R: BufRead, W: Write> Prompt<R, W> {
    /// Rails' `(y)es (n)o (d)iff (m)erge`, plus `a`ll and `q`uit.
    fn ask(
        &mut self,
        question: &str,
        shown_diff: impl Fn() -> String,
        mergeable: bool,
    ) -> std::io::Result<Answer> {
        if self.all {
            return Ok(Answer::Yes);
        }
        let merge = if mergeable { "m" } else { "" };
        loop {
            write!(self.out, "{question} [ynaqd{merge}h] ")?;
            self.out.flush()?;
            let mut line = String::new();
            // End of input: stop rather than guess.
            if self.input.read_line(&mut line)? == 0 {
                return Ok(Answer::Quit);
            }
            match line.trim() {
                "y" | "yes" => return Ok(Answer::Yes),
                "n" | "no" => return Ok(Answer::No),
                "a" | "all" => {
                    self.all = true;
                    return Ok(Answer::Yes);
                }
                "q" | "quit" => return Ok(Answer::Quit),
                "m" | "merge" if mergeable => return Ok(Answer::Merge),
                "d" | "diff" => writeln!(self.out, "{}", shown_diff())?,
                _ => writeln!(
                    self.out,
                    "  y - yes, take this change\n  n - no, keep yours\n  a - all, take this \
                     and every later change\n  q - quit, change nothing more\n  d - diff, show \
                     what differs{}\n  h - help",
                    if mergeable {
                        "\n  m - merge, keep both (LOCO_MERGE names a merge tool)"
                    } else {
                        ""
                    }
                )?,
            }
        }
    }
}

/// `$LOCO_MERGE new yours` (or `$THOR_MERGE`, as Rails) when set, else conflict
/// markers in the file.
fn merge(root: &Path, file: &FileUpdate) -> Result<&'static str, CliError> {
    let tool = ["LOCO_MERGE", "THOR_MERGE"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()));
    let Some(tool) = tool else {
        let merged = file
            .merged()
            .ok_or_else(|| failed(format!("{} is not text", file.path)))?;
        app_update::write(root, &file.path, merged.as_bytes()).map_err(failed)?;
        return Ok("conflicts");
    };
    let mut words = shlex::split(&tool)
        .filter(|w| !w.is_empty())
        .ok_or_else(|| failed("LOCO_MERGE is not a command"))?
        .into_iter();
    let program = words.next().ok_or_else(|| failed("LOCO_MERGE is empty"))?;
    let scratch = std::env::temp_dir().join(format!("loco-update-{}", uuid::Uuid::new_v4()));
    std::fs::write(&scratch, &file.updated).map_err(failed)?;
    let status = Command::new(program)
        .args(words)
        .arg(&scratch)
        .arg(root.join(&file.path))
        .status();
    std::fs::remove_file(&scratch).ok();
    if status.map_err(failed)?.success() {
        Ok("merged")
    } else {
        Err(failed(format!("the merge tool failed on {}", file.path)))
    }
}

fn run_files<R: BufRead, W: Write>(
    root: &Path,
    plan: &[FileUpdate],
    mode: Mode,
    prompt: &mut Prompt<R, W>,
) -> Result<Reply, CliError> {
    let changed = plan.iter().filter(|f| !f.identical()).count();
    if mode == Mode::CannotAsk && changed > 0 {
        return Err(CliError::needs_confirmation(format!(
            "{changed} files differ from the templates"
        ))
        .hint("rerun with --pretend to see them, or --yes to take every change"));
    }

    let mut files = Vec::new();
    let mut text = Vec::new();
    let mut quit = false;
    for file in plan {
        let new = file.current.is_none();
        let status = if file.identical() {
            "identical"
        } else if quit {
            "skipped"
        } else {
            match mode {
                Mode::Pretend if new => "would_create",
                Mode::Pretend => "would_update",
                Mode::Yes => {
                    file.write(root).map_err(failed)?;
                    if new {
                        "created"
                    } else {
                        "updated"
                    }
                }
                Mode::Ask | Mode::CannotAsk => {
                    let question = if new {
                        format!("Create {}?", file.path)
                    } else {
                        format!("Overwrite {}?", file.path)
                    };
                    let mergeable = file.merged().is_some();
                    match prompt
                        .ask(&question, || file.diff(), mergeable)
                        .map_err(failed)?
                    {
                        Answer::Yes => {
                            file.write(root).map_err(failed)?;
                            if new {
                                "created"
                            } else {
                                "updated"
                            }
                        }
                        Answer::No => "skipped",
                        Answer::Merge => merge(root, file)?,
                        Answer::Quit => {
                            quit = true;
                            "skipped"
                        }
                    }
                }
            }
        };
        let mut entry = json!({ "path": file.path, "status": status });
        text.push(format!("{status:>12}  {}", file.path));
        if mode == Mode::Pretend && !file.identical() {
            let shown = file.diff();
            text.push(shown.trim_end().to_string());
            entry["diff"] = Value::String(shown);
        }
        files.push(entry);
    }
    if files.iter().any(|f| f["status"] == "conflicts") {
        text.push("\nResolve the conflict markers before building.".to_string());
    }
    Ok(Reply {
        json: json!({ "files": files }),
        text: text.join("\n"),
    })
}

/// What a fix would do to each of its files.
fn fix_diff(fix: &Fix) -> String {
    let mut out = String::new();
    for edit in &fix.edits {
        let path = edit.path.display().to_string();
        if let Some(to) = &edit.to {
            let _ = writeln!(out, "rename {path} -> {}", to.display());
        }
        out.push_str(&diff::unified(&edit.before, &edit.after, &path));
    }
    out
}

fn run_fixes<R: BufRead, W: Write>(
    root: &Path,
    mode: Mode,
    prompt: &mut Prompt<R, W>,
) -> Result<Reply, CliError> {
    let found = app_update::fix::detect(root).map_err(failed)?;
    if mode == Mode::CannotAsk && found.iter().any(|f| f.blocked.is_none()) {
        return Err(
            CliError::needs_confirmation(format!("{} code changes to apply", found.len()))
                .hint("rerun with --fix --pretend to see them, or --fix --yes to apply them"),
        );
    }

    let mut fixes = Vec::new();
    let mut text = Vec::new();
    for change in &found {
        // An app may keep `workers` beside `jobs`: that is reported, not a
        // failure, however the command was asked.
        if let Some(why) = &change.blocked {
            text.push(format!("     blocked  {}: {why}", change.id));
            fixes.push(json!({
                "id": change.id,
                "description": change.description,
                "status": "blocked",
                "blocked": why,
            }));
            continue;
        }
        let status = match mode {
            Mode::Pretend => "would_apply",
            Mode::Yes => {
                app_update::fix::apply(root, change).map_err(failed)?;
                "applied"
            }
            Mode::Ask | Mode::CannotAsk => {
                let question = format!("{}?", change.description);
                match prompt
                    .ask(&question, || fix_diff(change), false)
                    .map_err(failed)?
                {
                    Answer::Yes => {
                        app_update::fix::apply(root, change).map_err(failed)?;
                        "applied"
                    }
                    Answer::Quit => break,
                    Answer::No | Answer::Merge => "skipped",
                }
            }
        };
        let paths: Vec<Value> = change
            .edits
            .iter()
            .map(|e| json!({ "path": e.path, "to": e.to }))
            .collect();
        text.push(format!(
            "{status:>12}  {}: {}",
            change.id, change.description
        ));
        let mut entry = json!({
            "id": change.id,
            "description": change.description,
            "status": status,
            "files": paths,
        });
        if mode == Mode::Pretend {
            text.push(fix_diff(change).trim_end().to_string());
            entry["diff"] = json!(fix_diff(change));
        }
        fixes.push(entry);
    }
    if found.is_empty() {
        text.push("Nothing to fix.".to_string());
    }
    Ok(Reply {
        json: json!({ "fixes": fixes }),
        text: text.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Cursor};

    use super::*;

    fn update(path: &str, current: Option<&str>, updated: &str) -> FileUpdate {
        FileUpdate {
            path: path.to_string(),
            current: current.map(|c| c.as_bytes().to_vec()),
            updated: updated.as_bytes().to_vec(),
        }
    }

    fn prompt(answers: &str) -> Prompt<Cursor<Vec<u8>>, Vec<u8>> {
        Prompt {
            input: Cursor::new(answers.as_bytes().to_vec()),
            out: Vec::new(),
            all: false,
        }
    }

    fn statuses(report: &Reply, key: &str) -> Vec<String> {
        report.json[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["status"].as_str().unwrap().to_string())
            .collect()
    }

    fn app() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default()
            .drop(true)
            .add("a", "old\n")
            .add("b", "old\n")
            .add("c", "same\n")
            .create()
            .unwrap()
    }

    fn plan() -> Vec<FileUpdate> {
        vec![
            update("a", Some("old\n"), "new\n"),
            update("b", Some("old\n"), "new\n"),
            update("c", Some("same\n"), "same\n"),
            update("d/e", None, "made\n"),
        ]
    }

    #[test]
    fn each_answer_does_what_it_says() {
        let tree = app();
        // diff, help, then yes; no; yes to the new file.
        let mut asked = prompt("d\nh\ny\nn\ny\n");
        let report = run_files(&tree.root, &plan(), Mode::Ask, &mut asked).unwrap();
        assert_eq!(
            statuses(&report, "files"),
            ["updated", "skipped", "identical", "created"]
        );
        let read = |p: &str| fs::read_to_string(tree.root.join(p)).unwrap();
        assert_eq!(read("a"), "new\n");
        assert_eq!(read("b"), "old\n");
        assert_eq!(read("d/e"), "made\n");
        let shown = String::from_utf8(asked.out).unwrap();
        assert!(shown.contains("-old\n+new\n"), "{shown}");
        assert!(shown.contains("merge, keep both"), "{shown}");
    }

    #[test]
    fn all_takes_the_rest_and_quit_stops() {
        let tree = app();
        let report = run_files(&tree.root, &plan(), Mode::Ask, &mut prompt("a\n")).unwrap();
        assert_eq!(
            statuses(&report, "files"),
            ["updated", "updated", "identical", "created"]
        );

        let tree = app();
        let report = run_files(&tree.root, &plan(), Mode::Ask, &mut prompt("q\n")).unwrap();
        assert_eq!(
            statuses(&report, "files"),
            ["skipped", "skipped", "identical", "skipped"]
        );
        assert!(!tree.root.join("d/e").exists());
    }

    #[test]
    #[serial_test::serial(loco_merge)]
    fn merge_without_a_tool_leaves_markers() {
        let tree = app();
        let report = run_files(&tree.root, &plan(), Mode::Ask, &mut prompt("m\nq\n")).unwrap();
        assert_eq!(statuses(&report, "files")[0], "conflicts");
        assert_eq!(
            fs::read_to_string(tree.root.join("a")).unwrap(),
            "<<<<<<< yours\nold\n=======\nnew\n>>>>>>> loco\n"
        );
    }

    #[test]
    fn a_fix_the_app_cannot_take_is_reported_not_failed() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/workers/a.rs", "")
            .add("src/jobs/b.rs", "")
            .create()
            .unwrap();
        for mode in [Mode::Yes, Mode::Pretend, Mode::CannotAsk] {
            let report = run_fixes(&tree.root, mode, &mut prompt("")).unwrap();
            assert_eq!(statuses(&report, "fixes"), ["blocked"]);
        }
        assert!(tree.root.join("src/workers/a.rs").exists());
    }

    #[test]
    fn pretend_writes_nothing_and_cannot_ask_refuses() {
        let tree = app();
        let report = run_files(&tree.root, &plan(), Mode::Pretend, &mut prompt("")).unwrap();
        assert_eq!(
            statuses(&report, "files"),
            ["would_update", "would_update", "identical", "would_create"]
        );
        assert!(report.json["files"][0]["diff"].as_str().is_some());

        let error = run_files(&tree.root, &plan(), Mode::CannotAsk, &mut prompt(""))
            .err()
            .expect("needs an answer");
        assert_eq!(error.exit, output::ExitCode::NeedsConfirmation);
        assert_eq!(fs::read_to_string(tree.root.join("a")).unwrap(), "old\n");
    }
}
