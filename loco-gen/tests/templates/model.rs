use super::utils::{guess_file_by_time, MIGRATION_SRC_LIB};
use insta::{assert_snapshot, with_settings};
use loco_gen::RRgen;
use loco_gen::{collect_messages, generate, AppInfo, Component};
use std::fs;

macro_rules! configure_insta {
    () => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        settings.set_snapshot_suffix("model");
        let _guard = settings.bind_to_scope();
    };
}

#[test]
fn can_generate() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    configure_insta!();
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let component = Component::Model {
        name: "movies".to_string(),
        with_tz: true,
        fields: vec![("title".to_string(), "string".to_string())],
    };

    let gen_result = generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    assert_eq!(
        collect_messages(&gen_result),
        r"* Fixtures for model `Movie` added in `tests/fixtures/movies.yml`.
* Migration for `movies` added! Apply it with `$ cargo loco db migrate`.
* Model `Movie` added in `src/models/movie.rs`.
* A test for model `Movie` was added. Run with `cargo test`.
"
    );

    let migration_path = tree_fs.root.join("src/migrations");
    let migration_file = guess_file_by_time(&migration_path, "m{TIME}_create_movies.rs", 3)
        .expect("Failed to find the generated migration file");

    assert_snapshot!(
        "generate[migration_file]",
        fs::read_to_string(&migration_file).expect("Failed to read the migration file")
    );

    with_settings!({
        filters => vec![(r"\d{8}_\d{6}", "[TIME]")]
    }, {
        assert_snapshot!(
            "inject[migrations_mod]",
            fs::read_to_string(migration_path.join("mod.rs")).expect("Failed to read mod.rs")
        );
    });

    assert_snapshot!(
        "generate[model_file]",
        fs::read_to_string(tree_fs.root.join("src/models/movie.rs")).expect("model file")
    );
    assert_snapshot!(
        "inject[models_mod]",
        fs::read_to_string(tree_fs.root.join("src/models/mod.rs")).expect("models mod")
    );

    let tests_path = tree_fs.root.join("tests/models");
    assert_snapshot!(
        "generate[test_model]",
        fs::read_to_string(tests_path.join("movie.rs")).expect("Failed to read movie.rs")
    );
    assert_snapshot!(
        "inject[test_mod]",
        fs::read_to_string(tests_path.join("mod.rs")).expect("Failed to read mod.rs")
    );
}

// Regression for #1755: a model generated with no fields must still get its
// `id` primary-key column, otherwise sea-orm produces an entity with no primary
// key that fails to compile ("Entity must have a primary key column").
#[test]
fn generate_without_fields_still_emits_primary_key() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let component = Component::Model {
        name: "posts".to_string(),
        with_tz: true,
        fields: vec![],
    };

    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let migration_path = tree_fs.root.join("src/migrations");
    let migration_file = guess_file_by_time(&migration_path, "m{TIME}_create_posts.rs", 3)
        .expect("Failed to find the generated migration file");
    let migration = fs::read_to_string(&migration_file).expect("read migration");

    assert!(
        migration.contains("t.id();"),
        "a field-less model must still emit its id primary key, got:\n{migration}"
    );
}

#[test]
fn fail_when_migration_lib_not_exists() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let component = Component::Model {
        name: "movies".to_string(),
        with_tz: true,
        fields: vec![("title".to_string(), "string".to_string())],
    };

    let err = generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect_err("Expected error when model lib doesn't exist");

    assert_eq!(
        err.to_string(),
        "cannot inject into `src/migrations/mod.rs`: file does not exist"
    );
}

#[test]
fn a_missing_test_folder_is_made_and_declared() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("tests/mod.rs", "mod requests;\n")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "movies".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .unwrap();
    let read = |path: &str| fs::read_to_string(tree_fs.root.join(path)).unwrap();
    assert_eq!(read("tests/mod.rs"), "mod requests;\nmod models;\n");
    assert!(read("tests/models/mod.rs").contains("mod movie;"));
}

/// A migrator whose list cannot be found must fail loudly, and write nothing:
/// a migration that is not listed never runs.
#[test]
fn generating_a_model_fails_when_the_migrator_has_no_list() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let migrator_without_list = "pub fn all() {}\n";

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", migrator_without_list)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();

    let err = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "movies".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect_err("a migration that cannot be registered must not report success");

    let message = err.to_string();
    assert!(
        message.contains("src/migrations/mod.rs"),
        "the error must name the file it could not edit, got: {message}"
    );
    assert!(
        message.contains("migrations!(..)"),
        "the error must name the list that is missing, got: {message}"
    );
    assert!(
        message.contains("_create_movies,"),
        "the error must show the registration that was dropped, got: {message}"
    );

    // Nothing may be left behind. A migration file written by the failed run
    // would make the retry hit `skip_glob` and return before ever reaching the
    // injection — the one state that could never repair itself.
    let migrations = std::fs::read_dir(tree_fs.root.join("src/migrations"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "mod.rs")
        .collect::<Vec<_>>();
    assert!(
        migrations.is_empty(),
        "the failed generation left migrations behind: {migrations:?}"
    );
    assert_eq!(
        std::fs::read_to_string(tree_fs.root.join("src/migrations/mod.rs")).unwrap(),
        migrator_without_list,
        "the failed generation rewrote the migrator"
    );
}

/// The check looks at the whole migration directory, so a registration that
/// went missing during an earlier run is caught on the next generation rather
/// than staying broken forever.
#[test]
fn generating_a_model_fails_when_an_earlier_migration_is_unregistered() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        // Present on disk, absent from the migrator.
        .add("src/migrations/m20240101_000000_orphans.rs", "// orphan")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();

    let err = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "movies".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect_err("an unregistered migration must be reported");

    assert!(
        err.to_string().contains("m20240101_000000_orphans"),
        "got: {err}"
    );
}

/// The enum's name is part of `Option`: only the enum is renamed.
#[test]
fn a_nullable_enum_may_be_named_like_option() {
    for (field, wanted) in [
        ("option", "pub option: Option<PollOption>,"),
        ("opt", "pub opt: Option<PollOpt>,"),
        ("o", "pub o: Option<PollO>,"),
    ] {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
            .add("src/models/mod.rs", "")
            .add_empty("tests/models/mod.rs")
            .create()
            .unwrap();
        generate(
            &RRgen::with_working_dir(&tree_fs.root),
            Component::Model {
                name: "poll".to_string(),
                with_tz: true,
                fields: vec![(field.to_string(), "enum:a,b".to_string())],
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree_fs.root.clone(),
            },
        )
        .expect("Generation failed");
        let made = fs::read_to_string(tree_fs.root.join("src/models/poll.rs")).unwrap();
        assert!(made.contains(wanted), "{made}");
    }
}

/// A reference becomes an `Id<Target>` field plus `#[belongs_to]`, a
/// `foreign_key(true)` column in the migration, and a `#[has_many]` on the
/// target model when that model already exists in the app.
#[test]
fn references_and_enums_generate_associations() {
    configure_insta!();
    let users = "use loco_rs::prelude::*;\n\n#[model(crate = loco_rs::orm)]\n#[derive(serde::Deserialize)]\npub struct User {\n    pub id: Id<User>,\n    pub email: String,\n}\n";
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "pub mod users;\n")
        .add("src/models/users.rs", users)
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();

    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![
                ("title".to_string(), "string^".to_string()),
                ("body".to_string(), "text!".to_string()),
                ("status".to_string(), "enum:draft,published".to_string()),
                ("user".to_string(), "references".to_string()),
                (
                    "editor".to_string(),
                    "references:editor_id{to_table=users}".to_string(),
                ),
            ],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    assert_snapshot!(
        "associations[model_file]",
        fs::read_to_string(tree_fs.root.join("src/models/post.rs")).unwrap()
    );
    assert_snapshot!(
        "associations[users_file]",
        fs::read_to_string(tree_fs.root.join("src/models/users.rs")).unwrap()
    );
    let migration_file = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_create_posts.rs",
        3,
    )
    .expect("migration file");
    assert_snapshot!(
        "associations[migration_file]",
        fs::read_to_string(migration_file).unwrap()
    );
}

/// `author:references` used to invent an `authors` table and
/// `use super::author::Author` (E0432). A reference must point at a model
/// that exists; the error names the fix.
#[test]
fn a_reference_to_a_missing_model_is_an_error_with_a_hint() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "")
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    let err = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![("author".to_string(), "references".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect_err("author has no model");
    let msg = err.to_string();
    assert!(msg.contains("src/models/author.rs"), "{msg}");
    assert!(msg.contains("{to_table=<table>}"), "{msg}");
    assert!(!tree_fs.root.join("src/models/post.rs").exists());
}

/// `author:references{to_table=users}` points the relation `author` (key
/// `author_id`) at the existing `users` model.
#[test]
fn to_table_points_a_reference_at_an_existing_model() {
    let users = "use loco_rs::prelude::*;\n\n#[model(crate = loco_rs::orm)]\n#[derive(serde::Deserialize)]\npub struct User {\n    pub id: Id<User>,\n    pub email: String,\n}\n";
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "pub mod users;\n")
        .add("src/models/users.rs", users)
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![(
                "author".to_string(),
                "references{to_table=users}".to_string(),
            )],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let post = fs::read_to_string(tree_fs.root.join("src/models/post.rs")).unwrap();
    assert!(post.contains("use super::users::User;"), "{post}");
    assert!(
        post.contains("#[belongs_to(author: User, foreign_key = author_id)]"),
        "{post}"
    );
    // `belongs_to` adds the `author_id` field itself.
    assert!(!post.contains("pub author_id"), "{post}");
    let users = fs::read_to_string(tree_fs.root.join("src/models/users.rs")).unwrap();
    assert!(
        users.contains("#[has_many(posts: crate::models::post::Post, foreign_key = author_id)]"),
        "{users}"
    );
    let mig = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_create_posts.rs",
        3,
    )
    .expect("migration file");
    let mig = fs::read_to_string(mig).unwrap();
    assert!(
        mig.contains(r#"t.references("author_id", "users").foreign_key(true);"#),
        "{mig}"
    );
}

/// `parent:references?{to_table=categories}` on `categories` itself.
#[test]
fn a_model_can_refer_to_its_own_table() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("src/models/mod.rs")
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "category".to_string(),
            with_tz: true,
            fields: vec![(
                "parent".to_string(),
                "references?{to_table=categories}".to_string(),
            )],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let model = fs::read_to_string(tree_fs.root.join("src/models/category.rs")).unwrap();
    assert!(
        model.contains("#[belongs_to(parent: Category, foreign_key = parent_id, optional)]"),
        "{model}"
    );
    assert!(!model.contains("use super::"), "{model}");
}

/// `references?` is a nullable key: `belongs_to(.., optional)` makes the field it adds an
/// `Option<Id<User>>`, so the model declares no field of its own.
#[test]
fn a_nullable_reference_is_an_optional_belongs_to() {
    let users = "use loco_rs::prelude::*;\n\n#[model(crate = loco_rs::orm)]\n#[derive(serde::Deserialize)]\npub struct User {\n    pub id: Id<User>,\n}\n";
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "pub mod users;\n")
        .add("src/models/users.rs", users)
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![("user".to_string(), "references?".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let post = fs::read_to_string(tree_fs.root.join("src/models/post.rs")).unwrap();
    assert!(
        post.contains("#[belongs_to(user: User, optional)]"),
        "{post}"
    );
    assert!(!post.contains("pub user_id"), "{post}");
}

/// `comments_count:int` is a counter: `NOT NULL DEFAULT 0` in the migration
/// and `#[column(default)]` on the model (so a create need not set it). The
/// type stays `i64`: the column DSL's `int` is 64-bit.
#[test]
fn counter_columns_default_to_zero_and_timestamps_use_the_attribute() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "")
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![
                ("title".to_string(), "string!".to_string()),
                ("comments_count".to_string(), "int".to_string()),
            ],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let post = fs::read_to_string(tree_fs.root.join("src/models/post.rs")).unwrap();
    assert!(
        post.contains("#[model(crate = loco_rs::orm, timestamps)]"),
        "{post}"
    );
    assert!(
        !post.contains("created_at"),
        "timestamps come from the attribute:\n{post}"
    );
    assert!(
        post.contains("#[column(default)]\n    pub comments_count: i64,"),
        "{post}"
    );
    let mig = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_create_posts.rs",
        3,
    )
    .expect("migration file");
    let mig = fs::read_to_string(mig).unwrap();
    assert!(
        mig.contains(r#"t.bigint("comments_count").default(0);"#),
        "{mig}"
    );
}

/// The migration's table and the model's derived table (`pluralize` of the struct name, what
/// `#[model]` does) are the same word.
#[test]
fn generated_table_matches_the_model_macros_table() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    for (name, table, strukt) in [
        ("delta", "delta", "Deltum"),
        ("beta", "beta", "Betum"),
        ("alpha", "alphas", "Alpha"),
        ("person", "people", "Person"),
        ("octopus", "octopi", "Octopus"),
        ("status", "statuses", "Status"),
        ("betas", "beta", "Beta"),
        ("deltas", "delta", "Delta"),
        ("zetas", "zeta", "Zeta"),
        ("posts", "posts", "Post"),
    ] {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
            .add_empty("tests/models/mod.rs")
            .add_empty("src/models/mod.rs")
            .create()
            .unwrap();
        let component = Component::Model {
            name: name.to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string".to_string())],
        };
        generate(
            &RRgen::with_working_dir(&tree_fs.root),
            component,
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree_fs.root.clone(),
            },
        )
        .expect("Generation failed");

        let migration = guess_file_by_time(
            &tree_fs.root.join("src/migrations"),
            &format!("m{{TIME}}_create_{table}.rs"),
            3,
        )
        .unwrap_or_else(|| panic!("no migration for `{table}`"));
        let migration = fs::read_to_string(migration).unwrap();
        assert!(
            migration.contains(&format!("create_table(\"{table}\"")),
            "{name}: {migration}"
        );
        let file = strukt.to_lowercase();
        let model = fs::read_to_string(tree_fs.root.join(format!("src/models/{file}.rs")))
            .unwrap_or_else(|_| panic!("no model file for `{table}`"));
        assert!(
            tree_fs
                .root
                .join(format!("tests/models/{file}.rs"))
                .exists(),
            "{name}"
        );
        assert!(
            fs::read_to_string(tree_fs.root.join("src/models/mod.rs"))
                .unwrap()
                .contains(&format!("pub mod {file};")),
            "{name}"
        );
        assert!(
            model.contains(&format!("pub struct {strukt} {{")),
            "{name}: {model}"
        );
        assert_eq!(loco_inflector::pluralize(&strukt.to_lowercase()), table);
    }
}

/// `commentable:morph{Post,Article}` writes the `#[polymorphic]` targets and the morph migration;
/// `commentable:references{polymorphic}` (Rails' spelling) names none, and is refused.
#[test]
fn polymorphic_references_generate_morph_columns() {
    let model = |name: &str| {
        format!("use loco_rs::prelude::*;\n\n#[model(crate = loco_rs::orm)]\n#[derive(serde::Deserialize)]\npub struct {name} {{\n    pub id: Id<{name}>,\n}}\n")
    };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/models/mod.rs", "pub mod post;\npub mod articles;\n")
        .add("src/models/post.rs", model("Post").as_str())
        .add("src/models/articles.rs", model("Article").as_str())
        .add_empty("tests/models/mod.rs")
        .create()
        .unwrap();
    let app = AppInfo {
        app_name: "tester".to_string(),
        working_dir: tree_fs.root.clone(),
    };
    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        Component::Model {
            name: "comment".to_string(),
            with_tz: false,
            fields: vec![
                ("body".to_string(), "text!".to_string()),
                ("commentable".to_string(), "morph{Post,Article}".to_string()),
            ],
        },
        &app,
    )
    .expect("Generation failed");
    let comment = fs::read_to_string(tree_fs.root.join("src/models/comment.rs")).unwrap();
    assert!(
        comment.contains("use super::articles::Article;\nuse super::post::Post;\n"),
        "{comment}"
    );
    // The generated `Commentable` enum is not `Deserialize`, so neither can the model derive it.
    assert!(!comment.contains("serde::Deserialize"), "{comment}");
    assert!(
        comment.contains("    #[polymorphic(Post, Article)]\n    pub commentable: Commentable,\n}"),
        "{comment}"
    );
    let mig = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_create_comments.rs",
        3,
    )
    .expect("migration file");
    let mig = fs::read_to_string(mig).unwrap();
    assert!(mig.contains("t.morph(\"commentable\");"), "{mig}");
    assert!(!mig.contains("references"), "{mig}");

    let err = generate(
        &rrgen,
        Component::Model {
            name: "like".to_string(),
            with_tz: false,
            fields: vec![(
                "likeable".to_string(),
                "references{polymorphic}".to_string(),
            )],
        },
        &app,
    )
    .expect_err("a model has to name the targets")
    .to_string();
    assert!(err.contains("'likeable:morph{Post,Article}'"), "{err}");
    assert!(!tree_fs.root.join("src/models/like.rs").exists());

    let err = generate(
        &rrgen,
        Component::Model {
            name: "tag".to_string(),
            with_tz: false,
            fields: vec![("taggable".to_string(), "morph{Nothing}".to_string())],
        },
        &app,
    )
    .expect_err("a missing target is an error")
    .to_string();
    assert!(err.contains("no model `src/models/nothing.rs`"), "{err}");
}

const APP_MODELS: &str = r"impl Hooks for App {
    fn models(models: &mut Models) {
        // models-inject (do not remove)
        models.register::<User>();
    }
}
";

/// Generates `movies` into an app whose `src/app.rs` is `app`, and returns that
/// file afterwards. A second run is refused and leaves it alone.
fn app_after_generating(app: &str) -> String {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/app.rs", app)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();
    let run = || {
        generate(
            &RRgen::with_working_dir(&tree_fs.root),
            Component::Model {
                name: "movies".to_string(),
                with_tz: true,
                fields: vec![("title".to_string(), "string".to_string())],
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree_fs.root.clone(),
            },
        )
    };
    run().expect("Generation failed");
    let app = fs::read_to_string(tree_fs.root.join("src/app.rs")).expect("app.rs");
    run().expect_err("the app has the model");
    assert_eq!(
        fs::read_to_string(tree_fs.root.join("src/app.rs")).expect("app.rs"),
        app
    );
    app
}

#[test]
fn lists_the_model_in_the_app_once() {
    let app = app_after_generating(APP_MODELS);
    let line =
        "        models.register::<crate::models::movie::Movie>();\n        // models-inject";
    assert_eq!(app.matches("models::movie::Movie").count(), 1, "{app}");
    assert!(app.contains(line), "{app}");
}

#[test]
fn an_app_without_the_models_hook_gets_it() {
    let app = app_after_generating("impl Hooks for App {}\n");
    assert_eq!(
        app,
        "impl Hooks for App {\n    fn models(models: &mut loco_rs::describe::Models) {\n        \
         models.register::<crate::models::movie::Movie>();\n    }\n}\n"
    );
}

/// A field over a `decimal(p, s)` column names the scale, so what it is given is rounded as the
/// column rounds it.
#[test]
fn a_decimal_field_names_its_scale() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();
    let field = |name: &str, kind: &str| (name.to_string(), kind.to_string());
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "invoices".to_string(),
            with_tz: true,
            fields: vec![
                field("price", "decimal_len!:10:2"),
                field("fee", "money"),
                field("rate", "decimal"),
            ],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let model = fs::read_to_string(tree_fs.root.join("src/models/invoice.rs")).expect("model");
    assert!(
        model.contains(
            "    pub id: Id<Invoice>,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    #[column(decimal(19, 4))]
    pub fee: Option<Decimal>,
    pub rate: Option<Decimal>,
"
        ),
        "{model}"
    );
}

/// `#[model]` writes a module of the model's own name, which `type` cannot be,
/// wherever the file is.
#[test]
fn a_model_named_by_a_keyword_is_refused() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .create()
        .unwrap();
    let error = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Model {
            name: "type".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string".to_string())],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("a word of Rust itself"), "{error}");
    assert!(!tree_fs.root.join("src/models/types.rs").exists());
}

/// Generates `name` in an app that has a `User` with a fixture, and a `Tag`
/// without one, and returns the fixture file written for the table.
fn fixture_of(name: &str, table: &str, fields: &[(&str, &str)]) -> String {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/tag.rs", "pub struct Tag {\n}\n")
        .add(
            "tests/fixtures/users.yml",
            "# The user.\nann:\n  email: a@b.c\n",
        )
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Model {
            name: name.to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(name, spec)| ((*name).to_string(), (*spec).to_string()))
                .collect(),
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    )
    .expect("Generation failed");
    fs::read_to_string(tree.root.join(format!("tests/fixtures/{table}.yml")))
        .expect("the fixture file")
}

/// Rails writes `test/fixtures/<table>.yml` with the rows `one` and `two`.
#[test]
fn a_model_gets_two_fixtures() {
    let yaml = fixture_of(
        "movie_review",
        "movie_reviews",
        &[
            ("title", "string^"),
            ("stars", "int!"),
            ("price", "decimal{8,3}!"),
            ("status", "enum:draft,null!"),
            ("seen_at", "tstz"),
            ("author", "references{to_table=users}!"),
            ("tag", "references?"),
            ("subject", "morph{User}"),
        ],
    );
    insta::assert_snapshot!(yaml, @r#"
    # Rows every test starts with: https://loco.rs/docs/how-to/model-tests
    one:
      title: one
      stars: 2
      price: "0.002"
      status: "draft"
      seen_at: "2024-03-02T12:30:00Z"
      author: ann
      subject: ann (User)
    two:
      title: two
      stars: 3
      price: "0.003"
      status: "null"
      seen_at: "2024-03-03T12:30:00Z"
      author: ann
      subject: ann (User)
    "#);
}

/// A row that cannot be made up is not written: it would fail every test.
#[test]
fn a_fixture_that_needs_a_missing_row_says_so() {
    let yaml = fixture_of(
        "movie",
        "movies",
        &[("tag", "references"), ("name", "string")],
    );
    insta::assert_snapshot!(yaml, @r"
    # Rows every test starts with: https://loco.rs/docs/how-to/model-tests
    # A row needs a value for: tag.
    #
    # one:
    #   tag:
    ");
    assert_eq!(
        serde_yaml::from_str::<serde_yaml::Value>(&yaml).unwrap(),
        serde_yaml::Value::Null
    );

    let yaml = fixture_of("movie", "movies", &[]);
    assert!(yaml.ends_with("\none: {}\ntwo: {}\n"), "{yaml}");
}
