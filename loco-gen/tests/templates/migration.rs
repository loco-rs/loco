use super::utils::{guess_file_by_time, MIGRATION_SRC_LIB};
use insta::{assert_snapshot, with_settings};
use loco_gen::RRgen;
use loco_gen::{collect_messages, generate, AppInfo, Component};
use rstest::rstest;
use std::fs;

#[rstest]
#[case("create_table", Component::Migration {
        name: "CreateMovies".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string".to_string()),
            ("user".to_string(), "references".to_string()),
        ],
    }, "create_movies.rs")]
#[case("create_table_without_tz", Component::Migration {
        name: "CreateMovies".to_string(),
        with_tz: false,
        fields: vec![
            ("title".to_string(), "string".to_string()),
            ("user".to_string(), "references".to_string()),
        ],
    }, "create_movies.rs")]
#[case("add_column", Component::Migration {
        name: "AddNameAndAgeToUsers".to_string(),
        with_tz: true,
        fields: vec![
            ("name".to_string(), "string".to_string()),
            ("age".to_string(), "int".to_string()),
        ],
    }, "add_name_and_age_to_users.rs")]
#[case("remove_columns", Component::Migration {
        name: "RemoveNameAndAgeFromUsers".to_string(),
        with_tz: true,
        fields: vec![
            ("name".to_string(), "string".to_string()),
            ("age".to_string(), "int".to_string()),
        ],
    }, "remove_name_and_age_from_users.rs")]
#[case("add_reference", Component::Migration {
        name: "AddUserRefToPosts".to_string(),
        with_tz: true,
        fields: vec![
            ("user".to_string(), "references".to_string()),
        ],
    }, "add_user_ref_to_posts.rs")]
#[case("create_join_table_without_tz", Component::Migration {
        name: "CreateJoinTableUsersAndGroups".to_string(),
        with_tz: false,
        fields: vec![
            ("count".to_string(), "int".to_string()),
        ],
    }, "create_join_table_users_and_groups.rs")]
#[case("create_join_table", Component::Migration {
        name: "CreateJoinTableUsersAndGroups".to_string(),
        with_tz: true,
        fields: vec![
            ("count".to_string(), "int".to_string()),
        ],
    }, "create_join_table_users_and_groups.rs")]
#[case("create_join_table_from_arguments", Component::Migration {
        name: "CreateJoinTablePostTag".to_string(),
        with_tz: false,
        fields: vec![
            ("post".to_string(), String::new()),
            ("tag".to_string(), String::new()),
        ],
    }, "create_join_table_post_tag.rs")]
#[case("rails_field_spellings", Component::Migration {
        name: "AddDetailsToMovies".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), String::new()),
            ("slug".to_string(), "string:uniq".to_string()),
            ("year".to_string(), "integer:index".to_string()),
            ("seen".to_string(), "boolean!".to_string()),
            ("released_at".to_string(), "datetime".to_string()),
            ("studio".to_string(), "references:uniq".to_string()),
        ],
    }, "add_details_to_movies.rs")]
#[case("rename_column", Component::Migration {
        name: "RenameTitleToNameOnMovies".to_string(),
        with_tz: true,
        fields: vec![],
    }, "rename_title_to_name_on_movies.rs")]
#[case("empty", Component::Migration {
        name: "FixUsersTable".to_string(),
        with_tz: true,
        fields: vec![],
    }, "fix_users_table.rs")]
#[test]
fn can_generate(
    #[case] test_name: &str,
    #[case] component: Component,
    #[case] suffix_generate_file: &str,
) {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix(format!("{test_name}_migration"));
    let _guard = settings.bind_to_scope();

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("src/models/movie.rs")
        .add_empty("src/models/post.rs")
        .add_empty("src/models/studio.rs")
        .add_empty("src/models/user.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    let gen_result = generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    with_settings!({
        filters => vec![(r"\d{8}_\d{6}", "[TIME]")]
    }, {
        assert_snapshot!("generate_result", collect_messages(&gen_result));
    });

    let migration_path = tree_fs.root.join("src").join("migrations");
    let migration_file = guess_file_by_time(
        &migration_path,
        &format!("m{{TIME}}_{suffix_generate_file}"),
        3,
    )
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
}

#[rstest]
#[case(Component::Migration {
        name: "CreateMovies".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string".to_string()),
            ("user".to_string(), "references".to_string()),
        ],
    })]
#[case(Component::Migration {
        name: "AddNameAndAgeToUsers".to_string(),
        with_tz: true,
        fields: vec![
            ("name".to_string(), "string".to_string()),
            ("age".to_string(), "int".to_string()),
        ],
    })]
#[case(Component::Migration {
        name: "RemoveNameAndAgeFromUsers".to_string(),
        with_tz: true,
        fields: vec![
            ("name".to_string(), "string".to_string()),
            ("age".to_string(), "int".to_string()),
        ],
    })]
#[case(Component::Migration {
        name: "AddUserRefToPosts".to_string(),
        with_tz: true,
        fields: vec![
            ("user".to_string(), "references".to_string()),
        ],
    })]
#[case(Component::Migration {
        name: "CreateJoinTableUsersAndGroups".to_string(),
        with_tz: true,
        fields: vec![
            ("count".to_string(), "int".to_string()),
        ],
    })]
#[case(Component::Migration {
        name: "FixUsersTable".to_string(),
        with_tz: true,
        fields: vec![],
    })]
#[test]
fn fail_when_migration_lib_not_exists(#[case] component: Component) {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/user.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    let err = generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect_err("Expected error when migration lib doesn't exist");

    assert_eq!(
        err.to_string(),
        "cannot inject into `src/migrations/mod.rs`: file does not exist"
    );
}

/// A name Loco does not understand gives an empty change, as in Rails: it says
/// that there is something to write, and which names *are* understood.
#[test]
fn an_uninferrable_migration_is_an_empty_change() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("src/models/studio.rs")
        .add_empty("src/models/user.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    let gen_result = generate(
        &rrgen,
        Component::Migration {
            name: "FixUsersTable".to_string(),
            with_tz: true,
            fields: vec![],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let messages = collect_messages(&gen_result);

    assert!(
        messages.contains("Empty migration") && messages.contains("before you run"),
        "the message should say there is something to write: {messages}"
    );
    assert!(
        messages.contains("RenameTitleToNameOnMovies"),
        "the message should list the names Loco can infer: {messages}"
    );

    let file = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_fix_users_table.rs",
        3,
    )
    .expect("the migration");
    let source = fs::read_to_string(file).expect("the migration");
    assert!(
        source.contains("fn change(&self, _s: &mut Schema)"),
        "{source}"
    );
    assert!(!source.contains("todo!"), "{source}");
}

/// The inferrable forms must not regress into the empty fallback.
#[rstest]
#[case("CreateMovies", vec![("title".to_string(), "string".to_string())])]
#[case("AddNameToUsers", vec![("name".to_string(), "string".to_string())])]
#[case("RemoveNameFromUsers", vec![("name".to_string(), "string".to_string())])]
#[case("AddUserRefToPosts", vec![("user".to_string(), "references".to_string())])]
#[case("RenameTitleToNameOnMovies", vec![])]
#[case("CreateJoinTableUsersAndGroups", vec![])]
#[test]
fn an_inferrable_migration_is_never_a_todo(
    #[case] name: &str,
    #[case] fields: Vec<(String, String)>,
) {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add_empty("src/models/studio.rs")
        .add_empty("src/models/user.rs")
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    generate(
        &rrgen,
        Component::Migration {
            name: name.to_string(),
            with_tz: true,
            fields,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let migration_src = tree_fs.root.join("src").join("migrations");
    let generated = fs::read_dir(&migration_src)
        .expect("src/migrations should be readable")
        .filter_map(|entry| {
            let path = entry.expect("a readable entry").path();
            (path.file_name()? != "mod.rs").then(|| fs::read_to_string(&path).unwrap_or_default())
        })
        .collect::<String>();

    assert!(
        !generated.is_empty(),
        "`{name}` should have generated a migration"
    );
    assert!(
        generated.contains("s.") && !generated.contains("todo!"),
        "`{name}` is an inferrable name but fell through to the empty template:\n{generated}"
    );
}

/// A join table is a pair of keys with a unique index over both (Rails'
/// `create_join_table`): no timestamps, even for an app that uses them.
#[test]
fn join_tables_are_unique_pairs_without_timestamps() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Migration {
            name: "CreateJoinTablePostsAndTags".to_string(),
            with_tz: true,
            fields: vec![],
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let file = guess_file_by_time(
        &tree_fs.root.join("src/migrations"),
        "m{TIME}_create_join_table_posts_and_tags.rs",
        3,
    )
    .expect("migration file");
    let src = fs::read_to_string(file).unwrap();
    assert!(
        src.contains(r#"t.index(["post_id", "tag_id"]).unique();"#),
        "{src}"
    );
    assert!(!src.contains("timestamps"), "{src}");
}

/// Migrations generated back to back (inside one second) must get distinct,
/// increasing versions: loco-orm refuses two migrations with the same one.
#[test]
fn migrations_generated_in_the_same_second_get_distinct_versions() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .create()
        .unwrap();
    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    for name in ["CreateMovies", "CreateActors", "CreateStudios"] {
        generate(
            &rrgen,
            Component::Migration {
                name: name.to_string(),
                with_tz: true,
                fields: vec![("title".to_string(), "string".to_string())],
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree_fs.root.clone(),
            },
        )
        .expect("Generation failed");
    }
    let mut versions: Vec<String> = fs::read_dir(tree_fs.root.join("src/migrations"))
        .unwrap()
        .filter_map(|e| {
            let n = e.unwrap().file_name().to_string_lossy().into_owned();
            (n.starts_with('m') && n != "mod.rs").then(|| n[1..16].to_string())
        })
        .collect();
    versions.sort();
    let mut dedup = versions.clone();
    dedup.dedup();
    assert_eq!(versions.len(), 3);
    assert_eq!(
        versions, dedup,
        "duplicate migration versions: {versions:?}"
    );
}

/// `rails generate migration` writes the file whether the table is there or not, and so does Loco.
/// It says so, because `db migrate` is where the mistake would show.
#[rstest]
#[case("AddUserRefToThings", &[("user", "references")], Some("things"))]
#[case("AddNameToThings", &[("name", "string")], Some("things"))]
#[case("RemoveNameFromThings", &[("name", "string")], Some("things"))]
#[case("RenameTitleToNameOnThings", &[], Some("things"))]
#[case("AddNameToDropped", &[("name", "string")], Some("droppeds"))]
// A model has the table.
#[case("AddNameToUsers", &[("name", "string")], None)]
// A model with a table of another name.
#[case("AddNameToLegacyPeople", &[("name", "string")], None)]
// A migration makes it, with or without a model.
#[case("AddNameToMovies", &[("name", "string")], None)]
#[case("AddNameToGroupsUsers", &[("name", "string")], None)]
#[case("AddNameToMemberships", &[("name", "string")], None)]
// Only `db/schema.rs` still has it.
#[case("AddNameToSquashed", &[("name", "string")], None)]
#[case("CreateThings", &[("name", "string")], None)]
fn a_change_to_a_table_the_app_does_not_have_is_a_warning(
    #[case] name: &str,
    #[case] fields: &[(&str, &str)],
    #[case] missing: Option<&str>,
) {
    let migration = |body: &str| format!("fn change(&self, s: &mut Schema) {{\n{body}\n}}\n");
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add(
            "src/migrations/mod.rs",
            "loco_rs::orm::migrations![\n    m20250101_000000_create_movies,\n    \
             m20250101_000001_drop_dropped,\n    m20250101_000002_join,\n];\n",
        )
        .add(
            "src/migrations/m20250101_000000_create_movies.rs",
            &migration(
                "s.create_table(\"movies\", |t| {});\ns.create_table(\"droppeds\", |t| {});",
            ),
        )
        .add(
            "src/migrations/m20250101_000001_drop_dropped.rs",
            &migration("s.drop_table(\"droppeds\");"),
        )
        .add(
            "src/migrations/m20250101_000002_join.rs",
            &migration(
                "s.create_join_table(\"users\", \"groups\", |_| {});\n\
                 s.join_table(\"users\", \"clubs\").table_name(\"memberships\").create(|_| {});",
            ),
        )
        .add(
            "db/schema.rs",
            "s.create_table_force_cascade(\"squasheds\", |t| {});\n",
        )
        .add_empty("src/models/user.rs")
        .add(
            "src/models/person.rs",
            "#[model(crate = loco_rs::orm, table_name = \"legacy_people\")]\npub struct Person {}\n",
        )
        .create()
        .unwrap();
    let result = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Migration {
            name: name.to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(name, kind)| ((*name).to_string(), (*kind).to_string()))
                .collect(),
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("it is not an error");
    let messages = collect_messages(&result);
    match missing {
        Some(table) => assert!(
            messages.contains(&format!(
                "Warning: no migration or model of the app has the table `{table}`"
            )),
            "{messages}"
        ),
        None => assert!(!messages.contains("Warning"), "{messages}"),
    }
}

/// A new column that every record must set breaks the code that creates one: it is said.
#[rstest]
#[case("AddAgeToUsers", &[("age", "int!"), ("name", "string")], Some("default: `age`."))]
#[case("AddTeamRefToUsers", &[("team", "references")], Some("default: `team_id`."))]
#[case("AddOwnerToUsers", &[("owner", "references{polymorphic}")], Some("default: `owner`."))]
#[case("AddAgeToUsers", &[("age", "int")], None)]
#[case("AddTeamRefToUsers", &[("team", "references?")], None)]
#[case("AddPostsCountToUsers", &[("posts_count", "int!")], None)]
#[case("RemoveAgeFromUsers", &[("age", "int!")], None)]
#[case("CreateMovies", &[("title", "string!")], None)]
fn a_required_column_on_a_table_that_exists_is_said(
    #[case] name: &str,
    #[case] fields: &[(&str, &str)],
    #[case] required: Option<&str>,
) {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", "loco_rs::orm::migrations![];\n")
        .add_empty("src/models/user.rs")
        .add_empty("src/models/team.rs")
        .create()
        .unwrap();
    let result = generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Migration {
            name: name.to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(name, kind)| ((*name).to_string(), (*kind).to_string()))
                .collect(),
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .unwrap();
    let messages = collect_messages(&result);
    match required {
        Some(names) => assert!(messages.contains(names), "{messages}"),
        None => assert!(!messages.contains("NOT NULL"), "{messages}"),
    }
}
