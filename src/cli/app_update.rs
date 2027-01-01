//! `cargo loco app update`, Rails' `app:update`: see [`loco_gen::app_update`].

use std::fmt::Write as _;
use std::{
    io::{BufRead, Write},
    path::Path,
    process::Command,
};

use clap::Subcommand;
use include_dir::DirEntry;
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
 $ cargo loco app update --yes      take every change; stops at uncommitted files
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

/// `loco new`'s templates and what its script does with them.
fn templates() -> Result<Templates, CliError> {
    let mut files = std::collections::BTreeMap::new();
    let mut pending = vec![&loco_new::BASE_TEMPLATE];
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
    Templates::new(loco_new::OPERATIONS, files).map_err(failed)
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
        // Before the command, `src/app.rs` may be about to get its `main` with `--all`.
        let left_out = app_update::main_left_out(&root);
        let mut reply =
            run_files(&root, &plan, mode, &mut prompt).map_err(|e| unanswered(e, *all))?;
        drop(prompt);
        if let Some(why) = left_out {
            reply.text = format!("{}\n\n{why}", reply.text);
            reply.json["left_out"] = json!([{ "path": "src/bin/main.rs", "reason": why }]);
        }
        Ok(reply)
    }
}

/// `--all` does not take `--yes`: do not name it as the way out.
fn unanswered(error: CliError, all: bool) -> CliError {
    if all && error.code == "needs_confirmation" {
        error.hint("run it in a terminal, or with --all --pretend to see the differences")
    } else {
        error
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
    /// `a`: yes to everything left that replaces nothing of the app's.
    all: bool,
}

impl<R: BufRead, W: Write> Prompt<R, W> {
    /// Rails' `(y)es (n)o (d)iff (m)erge`, plus `a`ll and `q`uit. A change that
    /// `replaces` a file of the app shows its diff first and is asked about
    /// after `a` too: nothing records what `loco new` wrote, so any difference
    /// may be an edit.
    fn ask(
        &mut self,
        question: &str,
        shown_diff: impl Fn() -> String,
        mergeable: bool,
        replaces: bool,
    ) -> std::io::Result<Answer> {
        if replaces {
            writeln!(self.out, "{}", shown_diff().trim_end())?;
        } else if self.all {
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
                     and every later one that replaces no file of yours\n  q - quit, change nothing more\n  d - diff, show \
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

/// A file `merge` left for a person to finish. The template's own text may
/// hold such lines.
fn has_conflict_markers(file: &FileUpdate) -> bool {
    let marked = |text: &[u8]| {
        let starts = |marker: &[u8]| text.split(|b| *b == b'\n').any(|l| l.starts_with(marker));
        starts(b"<<<<<<< ") && starts(b">>>>>>> ")
    };
    file.current.as_deref().is_some_and(marked) && !marked(&file.updated)
}

/// Those of `paths` whose content git does not have: edited, untracked or ignored, or reached through
/// a link that leaves the repository. All of them when the app is not in a git repository.
fn uncommitted<'a>(root: &Path, paths: &[&'a str]) -> Vec<&'a str> {
    let git = |dir: &Path, args: &[&str]| {
        let out = Command::new("git")
            .current_dir(dir)
            .arg("--literal-pathspecs")
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let Some(top) = git(root, &["rev-parse", "--show-toplevel"])
        .and_then(|top| Path::new(top.trim_end_matches('\n')).canonicalize().ok())
    else {
        return paths.to_vec();
    };
    // Where each file really is, from the repository's root.
    let inside: Vec<(&str, Option<String>)> = paths
        .iter()
        .map(|path| {
            let real = root.join(path).canonicalize().ok();
            let real = real.and_then(|real| Some(real.strip_prefix(&top).ok()?.to_owned()));
            (
                *path,
                real.map(|real| real.to_string_lossy().replace('\\', "/")),
            )
        })
        .collect();
    let mut args = vec![
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--ignored=matching",
        "--",
    ];
    args.extend(inside.iter().filter_map(|(_, real)| real.as_deref()));
    // `XY path`; a folder is one git ignores, or a submodule.
    let Some(status) = git(&top, &args) else {
        return paths.to_vec();
    };
    let dirty: Vec<&str> = status
        .split('\0')
        .filter_map(|entry| Some(entry.get(3..)?.trim_end_matches('/')))
        .collect();
    inside
        .iter()
        .filter(|(_, real)| {
            real.as_ref().is_none_or(|real| {
                dirty.iter().any(|dirty| {
                    real.strip_prefix(dirty)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
            })
        })
        .map(|(path, _)| *path)
        .collect()
}

/// Stops when `--yes` would overwrite what nobody could get back.
fn check_committed(root: &Path, paths: &[&str]) -> Result<(), CliError> {
    let lost = uncommitted(root, paths);
    if lost.is_empty() {
        return Ok(());
    }
    Err(CliError::new(
        "uncommitted_changes",
        format!(
            "--yes would overwrite changes git does not have, in: {}",
            lost.join(", ")
        ),
    )
    .exit(output::ExitCode::NeedsConfirmation)
    .hint(
        "nothing was changed; commit these files first, or run without --yes in a terminal to be \
         asked about each",
    ))
}

/// Stops before the first write when a file must not be replaced.
fn check_replaced(root: &Path, plan: &[FileUpdate], mode: Mode) -> Result<(), CliError> {
    let replaced = || {
        plan.iter()
            .filter(|f| f.current.is_some() && !f.identical())
    };
    let marked: Vec<&str> = replaced()
        .filter(|f| has_conflict_markers(f))
        .map(|f| f.path.as_str())
        .collect();
    if !marked.is_empty() {
        return Err(CliError::new(
            "conflict_markers",
            format!("unresolved conflict markers in: {}", marked.join(", ")),
        )
        .hint("nothing was changed; resolve them, then run `cargo loco app update` again"));
    }
    let in_the_way: Vec<&str> = plan
        .iter()
        .filter(|f| !f.identical() && !can_hold_a_file(root, &f.path))
        .map(|f| f.path.as_str())
        .collect();
    if !in_the_way.is_empty() {
        return Err(failed(format!(
            "something that is not a file is in the place of: {}",
            in_the_way.join(", ")
        ))
        .hint("nothing was changed; move it away, then run `cargo loco app update` again"));
    }
    if mode == Mode::Yes {
        let paths: Vec<&str> = replaced().map(|f| f.path.as_str()).collect();
        check_committed(root, &paths)?;
    }
    Ok(())
}

/// Whether `path` of the app is a file or can become one.
fn can_hold_a_file(root: &Path, path: &str) -> bool {
    let target = root.join(path);
    if target.exists() {
        return target.is_file();
    }
    target
        .ancestors()
        .skip(1)
        .find(|dir| dir.exists())
        .is_some_and(Path::is_dir)
}

/// Writes one file of the plan. An error names it, and the files that were written before it.
fn write_one(root: &Path, file: &FileUpdate, done: &[Value]) -> Result<&'static str, CliError> {
    file.write(root).map_err(|error| {
        let before: Vec<&str> = done
            .iter()
            .filter(|f| matches!(f["status"].as_str(), Some("created" | "updated")))
            .filter_map(|f| f["path"].as_str())
            .collect();
        let error = failed(format!("cannot write {}: {error}", file.path));
        if before.is_empty() {
            error.hint("nothing was changed")
        } else {
            error.hint(format!("already written: {}", before.join(", ")))
        }
    })?;
    Ok(if file.current.is_none() {
        "created"
    } else {
        "updated"
    })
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
    if matches!(mode, Mode::Yes | Mode::Ask) {
        check_replaced(root, plan, mode)?;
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
                Mode::Yes => write_one(root, file, &files)?,
                Mode::Ask | Mode::CannotAsk => {
                    let question = if new {
                        format!("Create {}?", file.path)
                    } else {
                        format!("Overwrite {}?", file.path)
                    };
                    let mergeable = file.merged().is_some();
                    match prompt
                        .ask(&question, || file.diff(), mergeable, !new)
                        .map_err(failed)?
                    {
                        Answer::Yes => write_one(root, file, &files)?,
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
        // What `--yes` replaced was not shown before.
        if !file.identical() && (mode == Mode::Pretend || (mode == Mode::Yes && !new)) {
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

    if mode == Mode::Yes {
        let paths: Vec<&str> = found
            .iter()
            .filter(|fix| fix.blocked.is_none())
            .flat_map(|fix| &fix.edits)
            .filter_map(|edit| edit.path.to_str())
            .collect();
        check_committed(root, &paths)?;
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
                    .ask(&question, || fix_diff(change), false, true)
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
        // As for the files: what `--yes` changed was not shown before.
        if matches!(mode, Mode::Pretend | Mode::Yes) {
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
    fn an_overwrite_shows_what_it_replaces_before_it_asks() {
        let tree = app();
        let mut asked = prompt("y\nn\nn\n");
        run_files(&tree.root, &plan(), Mode::Ask, &mut asked).unwrap();
        let shown = String::from_utf8(asked.out).unwrap();
        let diff = shown.find("-old\n+new\n").expect("the diff is shown");
        assert!(diff < shown.find("Overwrite a?").unwrap(), "{shown}");
        let (_, second) = shown.split_once("Overwrite a?").unwrap();
        assert!(
            second.find("-old\n+new\n") < second.find("Overwrite b?"),
            "{shown}"
        );
    }

    #[test]
    fn all_takes_new_files_and_stops_at_changed_ones() {
        let tree = app();
        let mut plan = plan();
        plan.insert(0, update("0", None, "made\n"));
        plan.push(update("f", None, "made\n"));
        // `a` at a new file, no to `a`, `a` again at `b`: the end of the input
        // is not reached because the new files after it are not asked about.
        let mut asked = prompt("a\nn\na\n");
        let report = run_files(&tree.root, &plan, Mode::Ask, &mut asked).unwrap();
        assert_eq!(
            statuses(&report, "files"),
            [
                "created",
                "skipped",
                "updated",
                "identical",
                "created",
                "created"
            ]
        );
        assert_eq!(fs::read_to_string(tree.root.join("a")).unwrap(), "old\n");
    }

    #[test]
    fn a_file_with_conflict_markers_is_refused() {
        for mode in [Mode::Ask, Mode::Yes] {
            let tree = app();
            let left = "<<<<<<< yours\nold\n=======\nnew\n>>>>>>> loco\n";
            fs::write(tree.root.join("b"), left).unwrap();
            let mut plan = plan();
            plan[1].current = Some(left.into());
            let error = run_files(&tree.root, &plan, mode, &mut prompt("m\nm\nm\n"))
                .err()
                .expect("refused");
            assert_eq!(error.code, "conflict_markers");
            assert!(error.message.contains(" b"), "{error}");
            assert_eq!(fs::read_to_string(tree.root.join("a")).unwrap(), "old\n");
            assert_eq!(fs::read_to_string(tree.root.join("b")).unwrap(), left);
            assert!(!tree.root.join("d/e").exists());
            // Looking is allowed.
            run_files(&tree.root, &plan, Mode::Pretend, &mut prompt("")).unwrap();
        }
    }

    fn git(root: &Path, args: &[&str]) {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }

    fn commit(root: &Path) {
        git(root, &["init", "-q"]);
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "a"]);
    }

    fn refused(root: &Path, plan: &[FileUpdate]) -> CliError {
        run_files(root, plan, Mode::Yes, &mut prompt(""))
            .err()
            .expect("refused")
    }

    /// The temporary directory is in no repository.
    #[test]
    fn yes_refuses_without_git() {
        let tree = app();
        let error = refused(&tree.root, &plan());
        assert_eq!(error.code, "uncommitted_changes");
        assert!(error.message.ends_with(": a, b"), "{error}");
        assert!(!tree.root.join("d/e").exists());
        // New files replace nothing.
        run_files(&tree.root, &plan()[3..], Mode::Yes, &mut prompt("")).unwrap();
    }

    #[cfg(unix)] // makes a symbolic link
    #[test]
    fn yes_refuses_a_link_out_of_the_repository() {
        use std::os::unix::fs::symlink;
        let tree = app();
        let root = tree.root.join("app");
        fs::create_dir_all(root.join("kept")).unwrap();
        fs::write(root.join("kept/b"), "old\n").unwrap();
        // `a` leaves the app, `b` does not.
        symlink("../a", root.join("a")).unwrap();
        symlink("kept/b", root.join("b")).unwrap();
        commit(&root);
        let error = refused(&root, &plan()[..2]);
        assert!(error.message.ends_with(": a"), "{error}");
        assert_eq!(fs::read_to_string(tree.root.join("a")).unwrap(), "old\n");

        fs::write(root.join("kept/b"), "edited\n").unwrap();
        let error = refused(&root, &plan()[1..2]);
        assert!(error.message.ends_with(": b"), "{error}");
    }

    #[test]
    fn nothing_is_written_when_a_folder_is_in_the_way() {
        let tree = app();
        commit(&tree.root);
        // `d/e` needs a folder where a file is, `c` a file where a folder is.
        fs::write(tree.root.join("d"), "").unwrap();
        fs::remove_file(tree.root.join("c")).unwrap();
        fs::create_dir(tree.root.join("c")).unwrap();
        let mut plan = plan();
        plan[2].current = None;
        let error = refused(&tree.root, &plan);
        assert!(error.message.ends_with(": c, d/e"), "{error}");
        assert_eq!(fs::read_to_string(tree.root.join("a")).unwrap(), "old\n");
    }

    #[test]
    fn a_fix_is_shown_and_does_not_lose_edits() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("Cargo.toml", "[package]\nname = \"demo\"\n")
            .add("src/lib.rs", "pub mod workers;\n")
            .add("src/workers/a.rs", "pub struct A;\n")
            .create()
            .unwrap();
        commit(&tree.root);
        let mut asked = prompt("n\n");
        run_fixes(&tree.root, Mode::Ask, &mut asked).unwrap();
        let shown = String::from_utf8(asked.out).unwrap();
        assert!(shown.contains("+pub mod jobs;"), "{shown}");

        fs::write(tree.root.join("src/lib.rs"), "pub mod workers;\n// mine\n").unwrap();
        let error = run_fixes(&tree.root, Mode::Yes, &mut prompt(""))
            .err()
            .expect("refused");
        assert!(error.message.ends_with(": src/lib.rs"), "{error}");
        assert!(tree.root.join("src/workers/a.rs").exists());

        commit(&tree.root);
        let report = run_fixes(&tree.root, Mode::Yes, &mut prompt("")).unwrap();
        assert!(report.text.contains("+pub mod jobs;"), "{}", report.text);
        assert!(tree.root.join("src/jobs/a.rs").exists());
    }

    #[test]
    fn yes_refuses_files_with_changes_git_does_not_have() {
        // The app is a folder of the repository, as in a monorepo.
        let tree = app();
        let root = tree.root.join("app");
        fs::create_dir(&root).unwrap();
        for file in ["a", "b"] {
            fs::write(root.join(file), "old\n").unwrap();
        }
        git(&tree.root, &["init", "-q"]);
        git(&tree.root, &["add", "app/a"]);
        git(&tree.root, &["commit", "-qm", "a"]);
        let two = &plan()[..2];

        // `b` is untracked.
        let error = run_files(&root, two, Mode::Yes, &mut prompt(""))
            .err()
            .expect("refused");
        assert_eq!(error.code, "uncommitted_changes");
        assert_eq!(error.exit, output::ExitCode::NeedsConfirmation);
        assert!(error.message.ends_with(": b"), "{error}");
        assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "old\n");

        // Ignored: git does not have it either.
        fs::write(root.join(".gitignore"), "b\n").unwrap();
        let error = run_files(&root, two, Mode::Yes, &mut prompt(""))
            .err()
            .expect("refused");
        assert!(error.message.ends_with(": b"), "{error}");

        // Edited since the commit.
        git(&tree.root, &["add", "-f", "app/b"]);
        git(&tree.root, &["commit", "-qm", "b"]);
        fs::write(root.join("a"), "edited\n").unwrap();
        let error = run_files(&root, two, Mode::Yes, &mut prompt(""))
            .err()
            .expect("refused");
        assert!(error.message.ends_with(": a"), "{error}");

        fs::write(root.join("a"), "old\n").unwrap();
        let report = run_files(&root, two, Mode::Yes, &mut prompt("")).unwrap();
        assert_eq!(statuses(&report, "files"), ["updated", "updated"]);
    }

    #[test]
    fn yes_reports_what_it_replaced() {
        let tree = app();
        commit(&tree.root);
        let report = run_files(&tree.root, &plan(), Mode::Yes, &mut prompt("")).unwrap();
        assert!(report.text.contains("-old\n+new\n"), "{}", report.text);
        assert!(report.json["files"][0]["diff"].is_string());
        assert!(report.json["files"][3].get("diff").is_none());
    }

    #[test]
    fn quit_stops() {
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
        // `--all` refuses `--yes`.
        assert!(error.hint.as_deref().unwrap().contains("--yes"));
        assert!(!unanswered(error, true).hint.unwrap().contains("--yes"));
    }
}
