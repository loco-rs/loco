use std::process::{Command, Stdio};

/// In CI, or run by an agent, nobody can answer the questions.
#[test]
fn says_which_flags_replace_the_questions() {
    let dir = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .expect("a folder");
    let out = Command::new(env!("CARGO_BIN_EXE_loco"))
        .args(["new", "blog", "--allow-in-git-repo", "--path"])
        .arg(&dir.root)
        .stdin(Stdio::null())
        .output()
        .expect("run loco");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("--db, --bg and --assets"), "{said}");
    assert!(!said.contains("Dialog("), "{said}");
}
