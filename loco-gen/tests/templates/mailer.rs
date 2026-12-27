use insta::assert_snapshot;
use loco_gen::RRgen;
use loco_gen::{collect_messages, generate, AppInfo, Component};
use std::fs;

#[test]
fn can_generate() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("mailer");
    let _guard = settings.bind_to_scope();

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\n")
        .add("tests/mod.rs", "mod requests;\n")
        .create()
        .unwrap();
    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let mailer = |name: &str, actions: &[&str]| {
        generate(
            &rrgen,
            Component::Mailer {
                name: name.to_string(),
                actions: actions.iter().map(ToString::to_string).collect(),
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree_fs.root.clone(),
            },
        )
    };

    let result = mailer("UserMailer", &["welcome", "PasswordReset"]).expect("Generation failed");
    assert_eq!(
        collect_messages(&result),
        "* Mailer `UserMailer` added in `src/mailers/user_mailer.rs`.\n\
         * Tests for `UserMailer` added in `tests/mailers/user_mailer.rs`. Run `cargo test`.\n"
    );
    let read = |path: &str| {
        fs::read_to_string(tree_fs.root.join(path)).unwrap_or_else(|_| panic!("{path} missing"))
    };
    for (name, path) in [
        ("mailer", "src/mailers/user_mailer.rs"),
        ("html", "assets/views/user_mailer/welcome.html.tera"),
        ("text", "assets/views/user_mailer/password_reset.text.tera"),
        ("test", "tests/mailers/user_mailer.rs"),
        ("layout_html", "assets/views/layouts/mailer.html.tera"),
        ("layout_text", "assets/views/layouts/mailer.text.tera"),
    ] {
        assert_snapshot!(name, read(path));
    }

    // Without an action there is a mailer and no mail, as in Rails.
    mailer("invoice", &[]).expect("Generation failed");
    assert_snapshot!(
        "mailer_without_actions",
        read("src/mailers/invoice_mailer.rs")
    );
    assert_eq!(
        read("src/mailers/mod.rs").trim(),
        "pub mod user_mailer;\npub mod invoice_mailer;"
    );
    assert_eq!(read("src/lib.rs"), "pub mod app;\npub mod mailers;\n");

    assert_eq!(read("tests/mod.rs"), "mod requests;\nmod mailers;\n");
    // There is nothing to test in the second one.
    assert_eq!(read("tests/mailers/mod.rs").trim(), "mod user_mailer;");

    assert!(mailer("order", &["type"]).is_err());
}
