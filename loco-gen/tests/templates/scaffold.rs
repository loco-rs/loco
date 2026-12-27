use super::utils::{
    guess_file_by_time, CLIENT_TS_FIXTURE, HOME_TSX_FIXTURE, MIGRATION_SRC_LIB, PAGER_TS_FIXTURE,
    ROUTES_RS, ROUTES_TSX_FIXTURE,
};
use insta::{assert_snapshot, with_settings};
use loco_gen::RRgen;
use loco_gen::{collect_messages, generate, AppInfo, Component};
use std::fs;

/// The scaffold of a React-SPA app: view, controller and frontend, built straight from `column::Column`. The field set here is the
/// reference target from `examples/reference_spa`'s `post` resource
/// (`title:string! content:text! status:enum:draft,published,archived!
/// price:decimal! published_at:tstz`), so this snapshot doubles as the
/// golden-output check for the DTO + controller generator.
// A flat inventory of every artifact one scaffold emits. Splitting it into
// helpers would hide which artifact a failure came from, which is the only
// thing this test is here to tell you.
#[allow(clippy::too_many_lines)]
#[test]
fn can_generate() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("Api_scaffold");
    let _guard = settings.bind_to_scope();

    let component = Component::Scaffold {
        name: "post".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string!".to_string()),
            ("content".to_string(), "text!".to_string()),
            (
                "status".to_string(),
                "enum:draft,published,archived!".to_string(),
            ),
            ("price".to_string(), "decimal!".to_string()),
            ("published_at".to_string(), "tstz".to_string()),
            ("user".to_string(), "references".to_string()),
        ],
        frontend: true,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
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

    assert_snapshot!("generate_results", collect_messages(&gen_result));

    // MIGRATION
    let migration_path = tree_fs.root.join("src/migrations");
    let migration_file = guess_file_by_time(&migration_path, "m{TIME}_create_posts.rs", 3)
        .expect("Failed to find the generated migration file");

    assert_snapshot!(
        "generate[migration_file]",
        fs::read_to_string(&migration_file).expect("Failed to read the migration file")
    );

    with_settings!({
        filters => vec![(r"\d{8}_\d{6}", "[TIME]")]
    }, {
        assert_snapshot!(
            "inject[migration_lib]",
            fs::read_to_string(migration_path.join("mod.rs")).expect("Failed to read mod.rs")
        );
    });

    // MODEL TEST
    let tests_path = tree_fs.root.join("tests/models");
    assert_snapshot!(
        "generate[test_model]",
        fs::read_to_string(tests_path.join("post.rs")).expect("Failed to read post.rs")
    );
    assert_snapshot!(
        "inject[test_mod]",
        fs::read_to_string(tests_path.join("mod.rs")).expect("Failed to read mod.rs")
    );

    // VIEW
    let views_path = tree_fs.root.join("src").join("views");
    assert_snapshot!(
        "generate[view_file]",
        fs::read_to_string(views_path.join("posts.rs")).expect("view file missing")
    );
    assert_snapshot!(
        "inject[views_mod_rs]",
        fs::read_to_string(views_path.join("mod.rs")).expect("mod.rs injection failed")
    );

    // CONTROLLER
    let controllers_path = tree_fs.root.join("src").join("controllers");
    assert_snapshot!(
        "generate[controller_file]",
        fs::read_to_string(controllers_path.join("posts.rs")).expect("controller file missing")
    );
    assert_snapshot!(
        "inject[controller_mod_rs]",
        fs::read_to_string(controllers_path.join("mod.rs")).expect("mod.rs injection failed")
    );
    assert_snapshot!(
        "inject[routes_rs]",
        fs::read_to_string(tree_fs.root.join("src").join("routes.rs"))
            .expect("routes.rs injection failed")
    );

    // FRONTEND
    let frontend_path = tree_fs.root.join("frontend").join("src");
    assert_snapshot!(
        "generate[frontend_api]",
        fs::read_to_string(frontend_path.join("api").join("posts.ts"))
            .expect("frontend api file missing")
    );

    let pages_path = frontend_path.join("pages").join("posts");
    for page in ["List", "New", "Edit", "Form", "Show"] {
        assert_snapshot!(
            format!("generate[frontend_page_{page}]"),
            fs::read_to_string(pages_path.join(format!("{page}.tsx")))
                .unwrap_or_else(|_| panic!("frontend {page}.tsx file missing"))
        );
    }

    assert_snapshot!(
        "inject[routes_tsx]",
        fs::read_to_string(frontend_path.join("routes.tsx")).expect("routes.tsx injection failed")
    );

    // The API scaffold also writes a request test for the CRUD routes.
    assert!(tree_fs.root.join("tests/requests/posts.rs").exists());
}

/// Adaptive scaffold, headless path: with `frontend: false` (a non-clientside
/// app, no `frontend/`), only the typed backend (DTO + controller) is emitted
/// and NO frontend files/dir are created.
#[test]
fn can_generate_backend_only_without_frontend() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let component = Component::Scaffold {
        name: "post".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string!".to_string()),
            ("content".to_string(), "text!".to_string()),
            (
                "status".to_string(),
                "enum:draft,published,archived!".to_string(),
            ),
            ("price".to_string(), "decimal!".to_string()),
            ("published_at".to_string(), "tstz".to_string()),
        ],
        frontend: false,
        auth: true,
    };

    // note: NO `frontend/src/routes.tsx` fixture -- this is a headless app.
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    // backend emitted
    assert!(tree_fs.root.join("src/views/posts.rs").exists());
    assert!(tree_fs.root.join("src/controllers/posts.rs").exists());
    // frontend NOT emitted -- no orphan files or `frontend/` dir
    assert!(!tree_fs.root.join("frontend").exists());
}

/// Every resource's pages are named `List`/`New`/`Show`/`Edit`. Scaffolding a
/// *second* resource therefore injects a second set of those four names into
/// the same `routes.tsx` -- so the imports have to be aliased per resource or
/// the module has four duplicate bindings and the SPA stops building.
///
/// One scaffold could never catch this. Two can.
#[test]
fn scaffolding_a_second_resource_does_not_collide_on_import_names() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let appinfo = AppInfo {
        app_name: "tester".to_string(),
        working_dir: tree_fs.root.clone(),
    };

    for name in ["post", "movie"] {
        generate(
            &rrgen,
            Component::Scaffold {
                name: name.to_string(),
                with_tz: true,
                fields: vec![("title".to_string(), "string!".to_string())],
                frontend: true,
                auth: true,
            },
            &appinfo,
        )
        .unwrap_or_else(|e| panic!("generating the `{name}` scaffold failed: {e}"));
    }

    let routes = fs::read_to_string(tree_fs.root.join("frontend/src/routes.tsx"))
        .expect("routes.tsx should exist");

    // Both resources are wired, each under its own binding.
    for expected in [
        "import { List as PostsList } from './pages/posts/List'",
        "import { List as MoviesList } from './pages/movies/List'",
        "{ path: 'posts', element: <PostsList /> },",
        "{ path: 'movies', element: <MoviesList /> },",
    ] {
        assert!(
            routes.contains(expected),
            "routes.tsx is missing `{expected}`:\n{routes}"
        );
    }

    // And no bare binding survives -- a single `import { List }` from either
    // resource would be the collision this test exists to prevent.
    for bare in ["{ List }", "{ New }", "{ Show }", "{ Edit }"] {
        assert!(
            !routes.contains(bare),
            "routes.tsx still imports `{bare}` unaliased, which collides with the other \
             resource:\n{routes}"
        );
    }
}

/// `user:references:admin_id` names the foreign-key column explicitly. The
/// migration honours that name, so the entity has `admin_id` -- and the DTO,
/// `From<Model>`, and `Set(..)` expressions have to use it too. Deriving
/// `{target}_id` regardless produced a scaffold that referenced a column the
/// entity does not have.
#[test]
fn a_custom_foreign_key_column_name_reaches_the_dto() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/models/categories.rs", "pub struct Category {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    generate(
        &rrgen,
        Component::Scaffold {
            name: "movie".to_string(),
            with_tz: true,
            fields: vec![
                ("title".to_string(), "string!".to_string()),
                ("user".to_string(), "references:admin_id".to_string()),
            ],
            frontend: false,
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let dto =
        fs::read_to_string(tree_fs.root.join("src/views/movies.rs")).expect("view file missing");
    assert!(
        dto.contains("pub admin_id:"),
        "the DTO should carry the FK column the migration actually created:\n{dto}"
    );
    assert!(
        !dto.contains("user_id"),
        "`user_id` is the derived name the custom spec overrode; the entity has no such \
         column:\n{dto}"
    );

    let controller = fs::read_to_string(tree_fs.root.join("src/controllers/movies.rs"))
        .expect("controller file missing");
    assert!(
        !controller.contains("user_id"),
        "the controller reads/writes the entity, which has `admin_id`:\n{controller}"
    );
}

/// A scaffold's routes need a signed-in user, because every route of the app
/// does. `--no-auth` (`auth: false`) draws them in `allow_unauthenticated`,
/// and changes nothing else.
#[test]
fn no_auth_opens_the_routes() {
    let fields = &[("title", "string!")];
    let (closed, _, tree) = scaffold_with(fields, true);
    let routes = fs::read_to_string(tree.root.join("src/routes.rs")).unwrap();
    assert!(!routes.contains("allow_unauthenticated"), "{routes}");

    let (public, _, tree) = scaffold_with(fields, false);
    let routes = fs::read_to_string(tree.root.join("src/routes.rs")).unwrap();
    assert!(routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(closed, public);
    assert_eq!(public.matches("async fn ").count(), 5, "{public}");
}

/// The golden test above snapshots one field set, and a snapshot can only fail
/// when output *changes* -- it cannot fail for a defect that was there the day
/// it was written. This is the Rails `assert_field_type` shape instead: a
/// property that must hold for any field set, asserted directly.
///
/// The defect it pins: `List`/`Show` interpolated every column as `{item.col}`,
/// and React renders `true`, `false` and `null` as **nothing**. A boolean column
/// was an empty cell, in an app that compiled, linted and passed its tests. No
/// snapshot contained a boolean, so nothing failed.
#[test]
fn boolean_columns_render_as_text_rather_than_as_an_empty_cell() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let component = Component::Scaffold {
        name: "flag".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string!".to_string()),
            ("published".to_string(), "bool!".to_string()),
            ("archived".to_string(), "bool".to_string()),
        ],
        frontend: true,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let pages = tree_fs.root.join("frontend/src/pages/flags");
    for page in ["List", "Show"] {
        let content = fs::read_to_string(pages.join(format!("{page}.tsx")))
            .unwrap_or_else(|_| panic!("frontend {page}.tsx file missing"));

        for column in ["published", "archived"] {
            assert!(
                content.contains(&format!("{column} ? \"Yes\" : \"No\"")),
                "{page}.tsx renders `{column}` without a boolean branch, so the cell is \
                 blank for both true and false:\n{content}"
            );
        }
        // The nullable one has a third state, and `?? \"—\"` does not reach it:
        // `false ?? x` is `false`, which renders as nothing.
        assert!(
            content.contains("archived == null ?"),
            "{page}.tsx does not distinguish a null `archived` from `false`:\n{content}"
        );
    }
}

/// Every resource the scaffold generates has to be reachable from somewhere
/// other than the address bar.
#[test]
fn a_scaffolded_resource_is_linked_from_the_home_page() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let component = Component::Scaffold {
        name: "movie".to_string(),
        with_tz: true,
        fields: vec![("title".to_string(), "string!".to_string())],
        frontend: true,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let home = fs::read_to_string(tree_fs.root.join("frontend/src/pages/Home.tsx"))
        .expect("Home.tsx missing");
    assert!(
        home.contains("<Link to=\"/movies\">Movies</Link>"),
        "the scaffold did not link its own resource from the home page:\n{home}"
    );
}

/// `Show.tsx` heads the page with `title_field_name` -- the first bare `string`
/// column. `List.tsx` used to make its *first* column the clickable one, which
/// is a different rule, and the two disagree whenever the string column is not
/// first: `loco g scaffold task done:bool! title:string!` produced
/// `<Link>{task.done}</Link>` -- a link whose text renders as nothing, with the
/// real title sitting in a plain cell beside it.
#[test]
fn the_list_links_on_the_same_column_the_show_page_titles_with() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let component = Component::Scaffold {
        name: "task".to_string(),
        with_tz: true,
        // deliberately NOT title-first
        fields: vec![
            ("done".to_string(), "bool!".to_string()),
            ("title".to_string(), "string!".to_string()),
        ],
        frontend: true,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let list = fs::read_to_string(tree_fs.root.join("frontend/src/pages/tasks/List.tsx"))
        .expect("List.tsx missing");

    assert!(
        list.contains(">{item.title}</Link>"),
        "the row links on something other than the title column:\n{list}"
    );
    assert!(
        !list.contains("item.done)}</Link>"),
        "a boolean is the link text, so the link renders with no text at all:\n{list}"
    );
}

/// A scaffold in an app with no frontend must not emit `#[ts(export)]`.
///
/// The attribute makes `cargo test` write TypeScript into
/// `../frontend/src/bindings/`. In an API-only app that directory does not
/// exist, so running the suite grew a stray `frontend/` tree in a project that
/// had deliberately opted out of one.
#[test]
fn a_scaffold_without_a_frontend_writes_no_typescript_bindings() {
    let component = Component::Scaffold {
        name: "movie".to_string(),
        with_tz: true,
        fields: vec![
            ("title".to_string(), "string!".to_string()),
            ("rating".to_string(), "enum:good,bad!".to_string()),
        ],
        frontend: false,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/models/categories.rs", "pub struct Category {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let dto = fs::read_to_string(tree_fs.root.join("src/views/movies.rs"))
        .expect("view file missing — the backend view ships regardless of frontend");

    assert!(
        !dto.contains("ts(export"),
        "an app with no frontend would write ts-rs bindings on `cargo test`:\n{dto}"
    );
    // The view itself must still be there: the API controller imports it.
    assert!(
        dto.contains("pub struct MovieView"),
        "the backend view should still be generated:\n{dto}"
    );
}

fn scaffold_backend(fields: &[(&str, &str)]) -> (String, String) {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let component = Component::Scaffold {
        name: "post".to_string(),
        with_tz: true,
        fields: fields
            .iter()
            .map(|(name, spec)| ((*name).to_string(), (*spec).to_string()))
            .collect(),
        frontend: false,
        auth: true,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/models/categories.rs", "pub struct Category {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let src = tree_fs.root.join("src");
    (
        fs::read_to_string(src.join("views").join("posts.rs")).expect("view file missing"),
        fs::read_to_string(src.join("controllers").join("posts.rs"))
            .expect("controller file missing"),
    )
}

/// `scaffold posts title:string! slug:string^ category:references`: the
/// column DSL's validation lives on the model (`#[validate(..)]`), not in
/// the DTO. The scaffold only moves values across and lets the model refuse.
#[test]
fn scaffold_leaves_validation_to_the_model() {
    let (dto, controller) = scaffold_backend(&[
        ("title", "string!"),
        ("slug", "string^"),
        ("category", "references"),
    ]);

    for legacy in [
        "validator::",
        "ValidateWith",
        "Rules",
        "sea_orm",
        "_entities",
    ] {
        assert!(!dto.contains(legacy), "`{legacy}` in the DTO:\n{dto}");
        assert!(
            !controller.contains(legacy),
            "`{legacy}` in the controller:\n{controller}"
        );
    }
    assert!(dto.contains("pub struct PostView"), "{dto}");
    assert!(dto.contains("pub category_id: i64"), "{dto}");
    assert!(controller.contains("pub struct PostParams"), "{controller}");
    assert!(
        controller.contains("Id::new(params.category_id)"),
        "{controller}"
    );
    assert!(
        controller.contains("Json(params): Json<PostParams>"),
        "{controller}"
    );
}

/// A nullable reference maps through `Option` on both sides.
#[test]
fn scaffold_nullable_reference_maps_through_option() {
    let (dto, controller) = scaffold_backend(&[("title", "string"), ("category", "references?")]);

    assert!(dto.contains("pub category_id: Option<i64>"), "{dto}");
    assert!(controller.contains(".map(Id::new)"), "{controller}");
}

/// No `Validate`/`Valid` machinery for plain columns either.
#[test]
fn scaffold_plain_columns_use_the_model_directly() {
    let (dto, controller) = scaffold_backend(&[("views", "int")]);

    assert!(dto.contains("pub views: Option<i64>"), "{dto}");
    assert!(controller.contains("Post::new()"), "{controller}");
    assert!(
        controller.contains(".set(Post::views, params.views)"),
        "{controller}"
    );
    assert!(!controller.contains("Valid"), "{controller}");
}

/// The scaffold wires the DTO module itself: `src/views/mod.rs` is created when
/// the app has none, `pub mod views;` is added to `lib.rs`, and the new DTO is
/// registered -- no hand-written `mod` line.
#[test]
fn scaffold_wires_the_views_module_when_the_app_has_none() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/lib.rs", "pub mod app;\npub mod models;\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Scaffold {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string!".to_string())],
            frontend: false,
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let dtos = fs::read_to_string(tree_fs.root.join("src/views/mod.rs")).unwrap();
    assert!(dtos.contains("pub mod posts;"), "{dtos}");
    let lib = fs::read_to_string(tree_fs.root.join("src/lib.rs")).unwrap();
    assert_eq!(lib.matches("pub mod views;").count(), 1, "{lib}");
}

/// The controller, the request test and the app of a `post` scaffold.
fn scaffold_with(fields: &[(&str, &str)], auth: bool) -> (String, String, tree_fs::Tree) {
    let tree_fs = scaffold_tree(fields, auth, false);
    (
        fs::read_to_string(tree_fs.root.join("src/controllers/posts.rs")).unwrap(),
        fs::read_to_string(tree_fs.root.join("tests/requests/posts.rs"))
            .expect("request test missing"),
        tree_fs,
    )
}

fn scaffold_tree(fields: &[(&str, &str)], auth: bool, frontend: bool) -> tree_fs::Tree {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add("tests/requests/mod.rs", "mod auth;\n")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
        .add("frontend/src/api/client.ts", CLIENT_TS_FIXTURE)
        .add("frontend/src/pager.ts", PAGER_TS_FIXTURE)
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
        .create()
        .unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Scaffold {
            name: "post".to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
                .collect(),
            frontend,
            auth,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    tree_fs
}

/// With a `user:references` field the rows are their owner's: the list holds
/// only the caller's, and someone else's row answers 404 through
/// `Post::owned_by`.
#[test]
fn scaffold_with_an_owner_checks_ownership() {
    let (controller, _, tree) = scaffold_with(&[("title", "string"), ("user", "references")], true);
    assert_eq!(
        controller.matches("CurrentUser<User>").count(),
        5,
        "{controller}"
    );
    assert_eq!(
        controller.matches(".owned_by(&user)?").count(),
        3,
        "{controller}"
    );
    assert!(
        controller.contains("Post::filter(Post::user_id.eq(user.id))"),
        "{controller}"
    );
    assert!(!controller.contains("params.user_id"), "{controller}");
    let model = fs::read_to_string(tree.root.join("src/models/post.rs")).unwrap();
    assert!(model.contains("if self.user_id == user.id {"), "{model}");
    assert!(model.contains("Err(Error::NotFound)"), "{model}");
}

/// Without an owner column there is nothing to compare.
#[test]
fn scaffold_without_an_owner_has_no_ownership_check() {
    let (controller, _, tree) = scaffold_with(&[("title", "string")], true);
    assert!(!controller.contains("owned_by"), "{controller}");
    let model = fs::read_to_string(tree.root.join("src/models/post.rs")).unwrap();
    assert!(!model.contains("owned_by"), "{model}");
}

/// One way to write each part: the row comes from `Record`, the body from
/// `PostView::new`, the list from `Pager`, and a status or a header from
/// `format::render()`.
#[test]
fn scaffold_handlers_are_written_the_documented_way() {
    let (controller, _, tree) = scaffold_with(&[("title", "string!")], true);
    assert_eq!(
        controller.matches("Record(post): Record<Post>").count(),
        3,
        "{controller}"
    );
    for part in [
        "format::json(Pager::from(page.map(|post| PostView::new(&post))))",
        ".status(StatusCode::CREATED)",
        ".header(header::LOCATION, location)",
        "format::render().status(StatusCode::NO_CONTENT).empty()",
        "Json(params): Json<PostParams>",
    ] {
        assert!(controller.contains(part), "{part}: {controller}");
    }
    for old in [
        "Post::find(",
        "into_response",
        "auth::JWT",
        "PostView::from",
    ] {
        assert!(!controller.contains(old), "{old}: {controller}");
    }
    let view = fs::read_to_string(tree.root.join("src/views/posts.rs")).unwrap();
    assert!(view.contains("pub fn new(post: &Post) -> Self"), "{view}");
    assert!(!view.contains("impl From<Post>"), "{view}");
}

/// `generate scaffold` writes a request test for the CRUD routes and registers it.
#[test]
fn scaffold_writes_a_request_test() {
    let (_, test, tree) = scaffold_with(&[("title", "string")], true);
    let tests_mod = fs::read_to_string(tree.root.join("tests/requests/mod.rs")).unwrap();
    assert!(tests_mod.contains("mod posts;"), "{tests_mod}");
    assert!(test.contains("create_show_update_and_remove"), "{test}");
    assert!(test.contains("requires_a_sign_in"), "{test}");

    // A key renamed in the view or the params fails the test of the scaffold.
    for body in ["created", "shown", "updated"] {
        let check = format!("assert_is_payload(&{body}.json());");
        assert!(test.contains(&check), "{check}: {test}");
    }

    let (_, public, _) = scaffold_with(&[("title", "string")], false);
    assert!(public.contains("create_show_update_and_remove"), "{public}");
    assert!(!public.contains("requires_a_sign_in"), "{public}");
}

/// Scaffold `name` (singular) into a tree whose `tests/mod.rs` is `tests_mod`
/// (when given) and which has the given model files.
fn scaffold_named(
    name: &str,
    fields: &[(&str, &str)],
    tests_mod: Option<&str>,
) -> (String, std::path::PathBuf, tree_fs::Tree) {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let mut builder = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("src/models/mod.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS);
    if let Some(content) = tests_mod {
        builder = builder.add("tests/mod.rs", content);
    }
    let tree_fs = builder.create().unwrap();
    generate(
        &RRgen::with_working_dir(&tree_fs.root),
        Component::Scaffold {
            name: name.to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
                .collect(),
            frontend: false,
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");
    let root = tree_fs.root.clone();
    let controller = fs::read_to_string(root.join(format!("src/controllers/{name}s.rs"))).unwrap();
    (controller, root, tree_fs)
}

/// `cargo fmt` sorts a `use` tree, so the generated imports must already be in
/// that order: `post` sorts before `user`, `widget` after it.
#[test]
fn scaffold_imports_are_in_rustfmt_order() {
    let (controller, _, _tree) = scaffold_named("widget", &[("user", "references")], None);
    assert!(
        controller.contains("models::{user::User, widget::Widget},"),
        "{controller}"
    );

    let (controller, _, _tree) = scaffold_named("post", &[("user", "references")], None);
    assert!(
        controller.contains("models::{post::Post, user::User},"),
        "{controller}"
    );
}

/// An app written before request tests existed has `tests/mod.rs` without
/// `mod requests;`; the scaffold adds it, once.
#[test]
fn scaffold_declares_the_requests_module_in_an_older_app() {
    let (_, root, _tree) = scaffold_named("post", &[("title", "string")], Some("mod models;\n"));
    let tests_mod = fs::read_to_string(root.join("tests/mod.rs")).unwrap();
    assert_eq!(tests_mod, "mod models;\nmod requests;\n");

    let (_, root, _tree) = scaffold_named(
        "post",
        &[("title", "string")],
        Some("mod models;\nmod requests;\n"),
    );
    let tests_mod = fs::read_to_string(root.join("tests/mod.rs")).unwrap();
    assert_eq!(tests_mod.matches("mod requests;").count(), 1, "{tests_mod}");
}

/// Scaffold `posts` into an app whose frontend is Inertia.
fn scaffold_inertia(signed_in: bool, auth: bool) -> (tree_fs::Tree, loco_gen::Result<()>) {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let mut tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add("tests/requests/mod.rs", "mod greetings;\n")
        .add_empty("src/models/mod.rs")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .add(
            "frontend/package.json",
            r#"{ "dependencies": { "@inertiajs/react": "^3" } }"#,
        )
        .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE);
    if signed_in {
        tree = tree
            .add("src/models/user.rs", "pub struct User {\n}\n")
            .add("src/models/session.rs", "pub struct Session {\n}\n");
    }
    let tree = tree.create().unwrap();
    let mut fields = vec![
        ("title", "string!"),
        ("status", "enum:draft,published!"),
        ("views", "int"),
        ("live", "bool!"),
        ("published_at", "tstz"),
        ("meta", "json!"),
    ];
    if signed_in {
        fields.push(("user", "references"));
    }
    let result = generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Scaffold {
            name: "post".to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
                .collect(),
            frontend: false,
            auth,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    );
    (tree, result.map(|_| ()))
}

#[test]
fn an_inertia_app_gets_pages() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("scaffold_inertia");
    let _guard = settings.bind_to_scope();

    let (tree, result) = scaffold_inertia(true, true);
    result.unwrap();
    let read = |path: &str| {
        fs::read_to_string(tree.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    for file in [
        "src/controllers/posts.rs",
        "tests/requests/posts.rs",
        "frontend/src/pages/posts/Index.tsx",
        "frontend/src/pages/posts/Show.tsx",
        "frontend/src/pages/posts/New.tsx",
        "frontend/src/pages/posts/Edit.tsx",
        "frontend/src/pages/posts/Form.tsx",
    ] {
        assert_snapshot!(
            format!("generate[{}]", file.replace(['/', '.'], "_")),
            read(file)
        );
    }
    assert!(read("src/views/posts.rs").contains("#[ts(export"));
    assert!(read("src/routes.rs").contains("routes.resources(resources!(controllers::posts));"));
    assert!(read("tests/requests/mod.rs").contains("mod posts;"));
    // A body that does not parse goes back to the form, as an invalid one does.
    let controller = read("src/controllers/posts.rs");
    let form = "form: Result<Valid<Json<PostParams>>, Invalid>,";
    assert_eq!(controller.matches(form).count(), 2, "{controller}");
    let home = read("frontend/src/pages/Home.tsx");
    assert!(
        home.contains(r#"<Link href="/posts">Posts</Link>"#),
        "{home}"
    );
    assert!(!tree.root.join("frontend/src/api").exists());
}

#[test]
fn an_inertia_app_without_a_sign_in_is_told_and_left_alone() {
    let (tree, result) = scaffold_inertia(false, true);
    let err = result.unwrap_err().to_string();
    assert!(err.contains("generate authentication"), "{err}");
    assert!(err.contains("--no-auth"), "{err}");
    assert!(!tree.root.join("src/models/post.rs").exists());

    let (tree, result) = scaffold_inertia(false, false);
    result.unwrap();
    let routes = fs::read_to_string(tree.root.join("src/routes.rs")).unwrap();
    assert!(
        routes.contains("resources!(controllers::posts)"),
        "{routes}"
    );
}

/// An app that renders Tera views gets HTML pages for all seven actions.
#[test]
fn an_html_app_gets_pages() {
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("scaffold_html");
    let _guard = settings.bind_to_scope();

    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add("tests/requests/mod.rs", "mod greetings;\n")
        .add_empty("src/models/mod.rs")
        .add_empty("src/initializers/view_engine.rs")
        .add("src/models/user.rs", "pub struct User {\n}\n")
        .add("src/models/session.rs", "pub struct Session {\n}\n")
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();
    let fields = [
        ("title", "string!"),
        ("status", "enum:draft,published!"),
        ("views", "int"),
        ("live", "bool!"),
        ("published_at", "tstz"),
        ("meta", "json!"),
        ("user", "references"),
    ];
    generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Scaffold {
            name: "post".to_string(),
            with_tz: true,
            fields: fields
                .iter()
                .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
                .collect(),
            frontend: false,
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    )
    .unwrap();
    let read = |path: &str| {
        fs::read_to_string(tree.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    for file in [
        "src/controllers/posts.rs",
        "tests/requests/posts.rs",
        "assets/views/posts/index.html",
        "assets/views/posts/show.html",
        "assets/views/posts/new.html",
        "assets/views/posts/edit.html",
        "assets/views/posts/_form.html",
        "assets/views/posts/_post.html",
    ] {
        assert_snapshot!(
            format!("generate[{}]", file.replace(['/', '.'], "_")),
            read(file)
        );
    }
    let controller = read("src/controllers/posts.rs");
    for action in [
        "index", "show", "new", "create", "edit", "update", "destroy",
    ] {
        assert!(controller.contains(&format!("pub async fn {action}(")));
    }
    assert!(read("src/routes.rs").contains("routes.resources(resources!(controllers::posts));"));
    assert!(!tree.root.join("frontend").exists());
}

/// The view of a nullable reference uses only names it imports.
#[test]
fn a_nullable_reference_is_written_to_the_view() {
    let (_, _, tree) = scaffold_with(
        &[
            ("title", "string"),
            ("editor", "references?{to_table=users}"),
        ],
        false,
    );
    let view = fs::read_to_string(tree.root.join("src/views/posts.rs")).unwrap();
    assert!(view.contains(".map(|id| id.into_inner())"), "{view}");
}

/// PostgreSQL reads `1.5` in a column of scale 3 as `1.500`, `SQLite` as `1.5`.
#[test]
fn a_decimal_in_the_request_test_reads_back_as_written() {
    let fields = [
        ("a", "money!"),
        ("b", "decimal{8,3}!"),
        ("c", "decimal_len:4:0!"),
    ];
    let (_, test, _) = scaffold_with(&fields, false);
    for line in [
        r#"("a", json!("1.0001")),"#,
        r#"("b", json!("0.001")),"#,
        r#"("c", json!("1")),"#,
    ] {
        assert!(test.contains(line), "{line}: {test}");
    }
}

/// `string | null` is no `value` of an input, and a blank input is no value of the column.
#[test]
fn a_nullable_column_has_a_react_field_that_takes_null() {
    let fields = [
        ("a", "string"),
        ("b", "text"),
        ("c", "int"),
        ("d", "decimal"),
        ("e", "bool"),
        ("f", "date"),
        ("g", "tstz"),
        ("h", "json"),
        ("i", "enum:x,y"),
    ];
    let tree = scaffold_tree(&fields, false, true);
    let form = fs::read_to_string(tree.root.join("frontend/src/pages/posts/Form.tsx")).unwrap();
    for part in [
        r#"value={form.a ?? ""}"#,
        r#"set("a", event.target.value || null)"#,
        r#"value={form.b ?? ""}"#,
        r#"value={form.c ?? ""}"#,
        r#"set("c", event.target.value === "" ? null : Number(event.target.value))"#,
        r#"value={form.d ?? ""}"#,
        "checked={form.e ?? false}",
        r#"value={form.f ?? ""}"#,
        r#"value={form.g?.slice(0, 16) ?? ""}"#,
        r#"target.value === "" ? null : JSON.parse(target.value)"#,
        r#"value={form.i ?? ""}"#,
        "(event.target.value || null) as PostI | null",
    ] {
        assert!(form.contains(part), "{part}: {form}");
    }
    assert!(!form.contains("required"), "{form}");
}

/// The ORM makes `real[]` for an array of `e.float()`, which `Vec<f32>` reads.
#[test]
fn an_array_column_has_the_element_type_of_the_model() {
    let (_, _, tree) = scaffold_with(&[("a", "array:float!"), ("b", "array:double!")], false);
    let model = fs::read_to_string(tree.root.join("src/models/post.rs")).unwrap();
    assert!(
        model.contains("a: Vec<f32>") && model.contains("b: Vec<f64>"),
        "{model}"
    );
    let migration = fs::read_dir(tree.root.join("src/migrations"))
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .find(|text| text.contains("t.array("))
        .unwrap();
    assert!(
        migration.contains(r#"t.array("a", |e| { e.float(); })"#),
        "{migration}"
    );
    assert!(
        migration.contains(r#"t.array("b", |e| { e.double(); })"#),
        "{migration}"
    );
}

/// `serde_json::json!` takes one key after another and reaches the compiler's recursion limit
/// after 41, so the test of a wide table must not hand it the whole body.
#[test]
fn the_request_test_of_a_wide_table_gives_no_macro_the_whole_body() {
    let names: Vec<String> = (1..=60).map(|n| format!("column_{n}")).collect();
    let columns: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "string!")).collect();
    let (_, _, tree) = scaffold_with(&columns, false);
    let test = fs::read_to_string(tree.root.join("tests/requests/posts.rs")).unwrap();
    for name in &names {
        assert!(test.contains(&format!("(\"{name}\", json!(")), "{test}");
    }
}

/// `generate authentication` refuses an app that has a `User` model, so it is not the advice there.
#[test]
fn an_app_with_its_own_users_is_not_sent_to_generate_authentication() {
    let (tree, _) = scaffold_inertia(false, true);
    fs::write(tree.root.join("src/models/user.rs"), "pub struct User {}\n").unwrap();
    let err = generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Scaffold {
            name: "post".to_string(),
            with_tz: true,
            fields: vec![("title".to_string(), "string!".to_string())],
            frontend: false,
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("--no-auth"), "{err}");
    assert!(!err.contains("generate authentication"), "{err}");
}

/// The pages import `../pager` and read `ApiClientError.errors`, which an app of Loco 1.x lacks.
#[test]
fn an_app_of_1x_gets_what_the_pages_use() {
    const CLIENT_1X: &str = include_str!("../fixtures/client_1x.ts");
    let scaffold = |client: &str| {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add_empty("src/controllers/mod.rs")
            .add_empty("src/views/mod.rs")
            .add_empty("tests/models/mod.rs")
            .add_empty("src/models/mod.rs")
            .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
            .add("src/routes.rs", ROUTES_RS)
            .add("frontend/src/routes.tsx", ROUTES_TSX_FIXTURE)
            .add("frontend/src/pages/Home.tsx", HOME_TSX_FIXTURE)
            .add("frontend/src/api/client.ts", client)
            .create()
            .unwrap();
        let result = generate(
            &RRgen::with_working_dir(&tree.root),
            Component::Scaffold {
                name: "post".to_string(),
                with_tz: true,
                fields: vec![("title".to_string(), "string!".to_string())],
                frontend: true,
                auth: false,
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree.root.clone(),
            },
        );
        (tree, result)
    };
    // SAFETY: test-local env setup; no other thread reads the environment during this test.
    unsafe { std::env::set_var("SKIP_MIGRATION", "") };

    let (tree, result) = scaffold(CLIENT_1X);
    let said = collect_messages(&result.unwrap());
    let read = |path: &str| fs::read_to_string(tree.root.join(path)).unwrap();
    assert_eq!(read("frontend/src/pager.ts"), PAGER_TS_FIXTURE);
    assert!(read("frontend/src/api/client.ts").contains("readonly errors: FieldErrors"));
    for file in ["frontend/src/pager.ts", "frontend/src/api/client.ts"] {
        assert!(said.contains(file), "{said}");
    }

    // A client of the app's own is not touched, and nothing else is written.
    let own = CLIENT_1X.replace("in data &&", "in data ||");
    let (tree, result) = scaffold(&own);
    let error = result.unwrap_err().to_string();
    assert!(error.contains("nothing was generated"), "{error}");
    assert!(!tree.root.join("frontend/src/pager.ts").exists());
    assert!(!tree.root.join("src/models/post.rs").exists());
}
