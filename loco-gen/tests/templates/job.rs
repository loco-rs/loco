use insta::assert_snapshot;
use loco_gen::{collect_messages, generate, AppInfo, Component, RRgen};
use std::fs;

const APP: &str = r#"#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<DownloadJob>();
    }
}
"#;

fn run(tree: tree_fs::TreeBuilder, name: &str) -> (tree_fs::Tree, String) {
    let tree_fs = tree.create().expect("Failed to create tree_fs structure");
    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let result = generate(
        &rrgen,
        Component::Job {
            name: name.to_string(),
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Failed to generate components");
    let messages = collect_messages(&result);
    (tree_fs, messages)
}

#[test]
fn can_generate() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("job");
    let _guard = settings.bind_to_scope();

    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\n")
        .add("tests/mod.rs", "mod requests;\n")
        .add("src/app.rs", APP)
        .add(
            "config/development.yaml",
            "workers:\n  mode: BackgroundQueue\n",
        );
    let (tree_fs, messages) = run(tree, "NotifyCommenters");
    assert_eq!(
        messages,
        "* A job `NotifyCommentersJob` was added successfully. Queue it with \
         `NotifyCommentersJob::perform_later(&ctx, &args).await?`. Run it with \
         `cargo loco start --worker`.\n\
         * Test for job `NotifyCommentersJob` was added successfully. Run `cargo test`.\n"
    );

    let read = |path: &str| fs::read_to_string(tree_fs.root.join(path)).expect(path);
    assert_snapshot!(
        "generate[job_file]",
        read("src/jobs/notify_commenters_job.rs")
    );
    assert_snapshot!(
        "generate[test_file]",
        read("tests/jobs/notify_commenters_job.rs")
    );
    assert_snapshot!("inject[app_rs]", read("src/app.rs"));
    assert_eq!(
        read("src/jobs/mod.rs"),
        "//! Background jobs: `cargo loco generate job <name>`.\n\npub mod notify_commenters_job;\n"
    );
    assert!(read("src/lib.rs").contains("pub mod jobs;"));
    assert!(read("tests/jobs/mod.rs").contains("pub mod notify_commenters_job;"));
    assert!(read("tests/mod.rs").contains("mod jobs;"));
}

#[test]
fn adds_hooks_jobs_to_an_app_without_it() {
    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\npub mod jobs;\n")
        .add_empty("src/jobs/mod.rs")
        .add(
            "src/app.rs",
            "#[async_trait]\nimpl Hooks for App {\n    fn app_name() -> &'static str {\n        \"x\"\n    }\n}\n",
        );
    let (tree_fs, _) = run(tree, "resize_job");
    let app = fs::read_to_string(tree_fs.root.join("src/app.rs")).unwrap();
    assert!(
        app.contains(
            "    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {\n        \
             jobs.register::<crate::jobs::resize_job::ResizeJob>();\n    }\n"
        ),
        "{app}"
    );
    let lib = fs::read_to_string(tree_fs.root.join("src/lib.rs")).unwrap();
    assert_eq!(lib.matches("pub mod jobs;").count(), 1, "{lib}");
}

#[test]
fn worker_process_hint_follows_the_queue_mode() {
    let message = |yaml: &str| {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/lib.rs", "pub mod app;\n")
            .add("src/app.rs", APP)
            .add("config/development.yaml", yaml);
        run(tree, "register_email").1
    };
    let queue = message("workers:\n  mode: BackgroundQueue\n");
    assert!(queue.contains("cargo loco start --worker"), "{queue}");

    let async_mode = message("workers:\n  mode: BackgroundAsync\n");
    assert!(!async_mode.contains("--worker"), "{async_mode}");
    assert!(
        async_mode.contains("was added successfully."),
        "{async_mode}"
    );
}
