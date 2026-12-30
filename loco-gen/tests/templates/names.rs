//! A name that cannot work is refused before anything is written, and the
//! error says which name would.

use loco_gen::{generate, AppInfo, Component, RRgen};
use rstest::rstest;
use std::{collections::BTreeMap, fs, path::Path};

use super::utils::{APP_TASK, MIGRATION_SRC_LIB, ROUTES_RS};

const CREATE_USERS: &str = r#"use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
        });
    }
}
"#;

const DATABASE: &str = r#"server:
  middlewares:
    static:
      folder:
        uri: "/static"
database:
  # the address
  uri: <%= get_env(name="DATABASE_URL", default="DRIVER://app_development") %>
"#;

/// An app with the model `User` and the table `users`.
fn app(driver: &str) -> tree_fs::Tree {
    tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/migrations/m20220101_000001_users.rs", CREATE_USERS)
        .add("src/models/mod.rs", "pub mod user;\n")
        .add(
            "src/models/user.rs",
            "pub struct User {\n    pub id: i64,\n}\n",
        )
        .add("src/app.rs", APP_TASK)
        .add("src/routes.rs", ROUTES_RS)
        .add("src/lib.rs", "pub mod app;\n")
        .add_empty("src/controllers/mod.rs")
        .add_empty("src/tasks/mod.rs")
        .add_empty("src/views/mod.rs")
        .add_empty("tests/models/mod.rs")
        .add_empty("tests/tasks/mod.rs")
        .add_empty("tests/requests/mod.rs")
        .add(
            "config/development.yaml",
            &DATABASE.replace("DRIVER", driver),
        )
        .create()
        .unwrap()
}

fn files(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                found.insert(
                    path.strip_prefix(root).unwrap().display().to_string(),
                    fs::read_to_string(&path).unwrap(),
                );
            }
        }
    }
    found
}

/// `model post type:string`, as on the command line.
fn component(line: &str) -> Component {
    let mut words = line.split_whitespace().map(ToString::to_string);
    let kind = words.next().unwrap();
    let name = words.next().unwrap();
    let mut rest: Vec<String> = words.collect();
    let typed = rest.len();
    rest.retain(|word| word != "--without-tz");
    let with_tz = rest.len() == typed;
    let fields = || {
        rest.iter()
            .map(|field| {
                let (name, spec) = field.split_once(':').unwrap_or((field, ""));
                (name.to_string(), spec.to_string())
            })
            .collect()
    };
    match kind.as_str() {
        "model" => Component::Model {
            name,
            with_tz,
            fields: fields(),
        },
        "scaffold" => Component::Scaffold {
            name,
            with_tz,
            fields: fields(),
            frontend: false,
            auth: false,
        },
        "migration" => Component::Migration {
            name,
            with_tz,
            fields: fields(),
        },
        "controller" => Component::Controller {
            name,
            actions: rest,
            auth: false,
        },
        "task" => Component::Task { name },
        "job" => Component::Job { name },
        "mailer" => Component::Mailer {
            name,
            actions: rest,
        },
        "notifier" => Component::Notifier { name },
        "data" => Component::Data { name },
        "oauth" => Component::OAuth { provider: name },
        other => panic!("{other}"),
    }
}

fn run(root: &Path, line: &str) -> Result<(), String> {
    generate(
        &RRgen::with_working_dir(root),
        component(line),
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: root.to_path_buf(),
        },
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

/// The error of `line`, which leaves every file as it was.
fn refused(driver: &str, line: &str) -> String {
    let tree = app(driver);
    let before = files(&tree.root);
    let error = run(&tree.root, line).expect_err(line);
    assert_eq!(files(&tree.root), before, "{line} wrote something");
    error
}

#[rstest]
#[case("model self", "like `post`")]
#[case("model 2fast", "starts with a letter")]
#[case("model box", "a word of Rust")]
#[case("model option", "a type called `Option`")]
#[case("model record", "a type called `Record`")]
#[case("model queries", "a type called `Query`")]
#[case("scaffold status_code title:string", "a type called `StatusCode`")]
#[case("model match", "a word of Rust")]
#[case("model types", "a word of Rust")]
#[case("model ts", "a type called `T`")]
#[case("model post_", "single underscores")]
#[case("model blog.post", "use letters, digits")]
#[case("model naïve", "use letters, digits")]
#[case(
    "model a_name_that_goes_on_for_much_longer_than_any_database_would_keep_it_whole",
    "a database keeps 63"
)]
#[case("scaffold self title:string", "like `post`")]
#[case("controller type", "a word of Rust")]
#[case("controller 2fast", "starts with a letter")]
#[case("controller pages match", "Pick another")]
#[case("controller pages 2nd", "cannot be the name of an action")]
#[case("task fn", "a word of Rust")]
#[case("task 2fast", "starts with a letter")]
#[case("task task", "a type called `Task`")]
#[case("job 2fast", "starts with a letter")]
#[case("job json", "a type called `Json`")]
#[case("mailer mail welcome", "a type called `Mail`")]
#[case("notifier message", "a type called `Message`")]
#[case("data serialize", "a type called `Serialize`")]
#[case("mailer 2fast welcome", "starts with a letter")]
#[case("mailer user type", "pick another")]
#[case("notifier loop", "a word of Rust")]
#[case("data mod", "a word of Rust")]
#[case("data 2fast", "starts with a letter")]
#[case("oauth 2fast", "not a usable provider name")]
#[case("model with", "a type called `With`")]
#[case("model tera", "a type called `Tera`")]
#[case("model serde", "a type called `Serde`")]
#[case("model s", "too short")]
#[case("scaffold s title:string", "too short")]
#[case("controller controllers", "its folder is called that")]
#[case("controller requests", "its folder is called that")]
#[case("controller s", "too short")]
#[case("scaffold view title:string", "`views`, as the folder")]
#[case("mailer user new", "pick another")]
#[case("mailer user string", "pick another")]
#[case("migration CreatePosts id:int", "every table has it")]
#[case("migration AddIdToUsers id:string", "every table has it")]
#[case(
    "migration AddNameToUsers name:string created_at:string",
    "add_timestamps"
)]
#[case(
    "migration RemoveUpdatedAtFromUsers updated_at:string",
    "remove_timestamps"
)]
#[case("migration CreatePosts state:enum:a,a", "the value `a` twice")]
#[case("migration CreatePosts price:decimal_len:0:0", "no room for a digit")]
#[case("model post price:decimal_len:2:10", "no room for a digit")]
#[case("migration Add-Name!", "use letters, digits")]
fn a_name_that_cannot_work_is_refused(#[case] line: &str, #[case] fix: &str) {
    let error = refused("postgres", line);
    assert!(error.contains(fix), "{line}: {error}");
}

#[rstest]
#[case("id:int", "is there twice: from the primary key")]
#[case("type:string", "like `kind`")]
#[case("abstract:text", "#[column(name = \"abstract\")]")]
#[case("fn:string", "a word of Rust")]
#[case("match:string", "a word of Rust")]
#[case("self:string", "a word of Rust")]
#[case("r#type:string", "like `kind`")]
#[case("2nd:string", "start with a letter")]
#[case("firstName:string", "write `first_name`")]
#[case("first__name:string", "write `first_name`")]
#[case("name_:string", "write `name`")]
#[case("na-me:string", "single underscores")]
#[case("title:string title:text", "is there twice")]
#[case("user:references user_id:int", "is there twice")]
#[case("owner:morph{User} owner_type:string", "is there twice")]
#[case("count:int", "every model has a `count`")]
#[case("new:references{to_table=users}", "every model has a `new`")]
#[case("status:enum:new,done", "every model has a `new`")]
#[case("status:enum:2nd,done", "start with a letter")]
#[case("status:enum:done,Done", "the value `done` twice")]
#[case("logger:enum:a,b", "cannot be the name of an enum")]
#[case("state:enum:a,b states:enum:a,b", "already gives the type `State`")]
#[case("lock:references{to_table=users}", "a method `lock()`")]
#[case("owner:morph{User,User}", "names `User` twice")]
fn a_field_that_cannot_work_is_refused(#[case] fields: &str, #[case] fix: &str) {
    let mut lines = vec![format!("model post {fields}")];
    if !fields.contains("morph") {
        lines.push(format!("scaffold post {fields}"));
    }
    for line in lines {
        let error = refused("postgres", &line);
        assert!(error.contains(fix), "{line}: {error}");
    }
}

/// A column may be a word of Rust: only the field of a model cannot.
#[test]
fn a_migration_may_add_a_column_called_by_a_keyword() {
    let tree = app("postgres");
    run(&tree.root, "migration AddTypeToUsers type:string count:int").unwrap();
    let error = refused("postgres", "migration AddTypeToUsers 2nd:string");
    assert!(error.contains("start with a letter"), "{error}");
    let error = refused("postgres", "migration AddNameToUsers name:string name:text");
    assert!(error.contains("is there twice"), "{error}");
}

/// The second `create_users` migration made every later `db migrate` fail.
#[rstest]
#[case("model user name:string")]
#[case("model Users name:string")]
#[case("scaffold user name:string")]
fn a_model_the_app_has_is_not_generated_again(#[case] line: &str) {
    let error = refused("postgres", line);
    assert!(error.contains("already has the model `User`"), "{error}");
    assert!(
        error.contains("generate migration Add<Column>ToUsers"),
        "{error}"
    );
}

#[test]
fn a_table_the_app_has_is_not_created_again() {
    let error = refused("postgres", "migration CreateUsers name:string");
    assert!(
        error.contains("already created by `src/migrations/m20220101_000001_users.rs`"),
        "{error}"
    );

    let tree = app("postgres");
    fs::remove_file(tree.root.join("src/models/user.rs")).unwrap();
    let error = run(&tree.root, "model user name:string").unwrap_err();
    assert!(error.contains("there is no model"), "{error}");
}

/// The migration this generator writes is kept, and the model that is missing
/// is written.
#[test]
fn a_model_is_written_over_its_own_migration() {
    let tree = app("postgres");
    run(&tree.root, "migration CreateMovies title:string").unwrap();
    let before = files(&tree.root);
    run(&tree.root, "model movie title:string").unwrap();
    let after = files(&tree.root);
    assert!(after.contains_key("src/models/movie.rs"));
    let migrations = |files: &BTreeMap<String, String>| {
        files.keys().filter(|f| f.contains("create_movies")).count()
    };
    assert_eq!((migrations(&before), migrations(&after)), (1, 1));
}

#[rstest]
#[case("model post tags:array:string")]
#[case("scaffold post tags:array:string!")]
#[case("migration AddTagsToUsers tags:array:string")]
fn an_array_column_needs_postgresql(#[case] line: &str) {
    let error = refused("sqlite", line);
    assert!(error.contains("needs PostgreSQL"), "{error}");
    assert!(error.contains("Use `tags:json`"), "{error}");
    run(&app("postgres").root, line).unwrap();
}

#[rstest]
#[case("migration AddAuthorRefToUsers author:references")]
#[case("migration AddAuthorToUsers author:references")]
#[case("migration CreatePosts author:references")]
#[case("migration CreateJoinTableUsersAndGroups author:references")]
fn a_migration_references_a_table_the_app_has(#[case] line: &str) {
    let error = refused("postgres", line);
    assert!(error.contains("the table `authors`"), "{error}");
    assert!(error.contains("`generate model author ...`"), "{error}");

    let line = line.replace(":references", ":references{to_table=users}");
    run(&app("postgres").root, &line).unwrap();
}

/// A table made by SQL or by a rename counts, one that was dropped does not.
#[test]
fn a_table_is_found_however_a_migration_made_it() {
    let tree = app("postgres");
    let write = |name: &str, body: &str| {
        fs::write(
            tree.root.join(format!("src/migrations/{name}.rs")),
            format!("fn change(s: &mut Schema) {{ {body} }}\n"),
        )
        .unwrap();
        let list = tree.root.join("src/migrations/mod.rs");
        let text = fs::read_to_string(&list).unwrap();
        let text = text.replacen(
            "m20220101_000001_users,",
            &format!("m20220101_000001_users, {name},"),
            1,
        );
        assert!(text.contains(name));
        fs::write(&list, text).unwrap();
    };
    write(
        "m20220102_000001_sql",
        r#"s.execute("CREATE TABLE IF NOT EXISTS books (id bigint)", "DROP TABLE books");"#,
    );
    write(
        "m20220103_000001_rename",
        r#"s.rename_table("people", "writers");"#,
    );
    write(
        "m20220104_000001_drop",
        r#"s.drop_table("users", |t| { t.id(); });"#,
    );
    run(&tree.root, "migration CreateLoans book:references").unwrap();
    run(&tree.root, "migration CreateNotes writer:references").unwrap();
    fs::remove_file(tree.root.join("src/models/user.rs")).unwrap();
    let error = run(&tree.root, "migration CreateCars user:references").unwrap_err();
    assert!(error.contains("the table `users`"), "{error}");
}

#[test]
fn fields_a_migration_name_says_nothing_about_are_refused() {
    let error = refused("postgres", "migration FixUsersTable count:int");
    assert!(error.contains("`count`"), "{error}");
    assert!(error.contains("AddNameToUsers"), "{error}");
}

/// Names that work keep working.
#[rstest]
#[case("model Page title:string")]
#[case("model BlogPost title:string")]
#[case("model admin/post title:string")]
#[case("model line_item2 street2:string address_2:string")]
#[case("scaffold post title:string status:enum:draft,in_review")]
#[case("controller admin/posts about_us")]
#[case("controller pages aboutUs GET")]
#[case("task CleanUploads")]
#[case("task clean-uploads")]
#[case("oauth okta2")]
fn a_name_that_works_is_accepted(#[case] line: &str) {
    run(&app("postgres").root, line).unwrap();
}

/// An app without `ts-rs` has no TypeScript to export: its JSON answer is a
/// plain struct, and pages written against those types are refused.
#[test]
fn an_app_without_ts_rs_gets_a_plain_view() {
    let app = app("sqlite");
    fs::write(
        app.root.join("Cargo.toml"),
        "[dependencies]\nserde = \"1\"\n",
    )
    .unwrap();

    run(
        &app.root,
        "scaffold post title:string status:enum:draft,done",
    )
    .unwrap();
    let view = fs::read_to_string(app.root.join("src/views/posts.rs")).unwrap();
    assert!(!view.contains("ts_rs") && !view.contains("TS"), "{view}");
    assert!(!view.contains("#[ts"), "{view}");

    fs::create_dir_all(app.root.join("frontend")).unwrap();
    fs::write(
        app.root.join("frontend/package.json"),
        r#"{"dependencies":{"@inertiajs/react":"2"}}"#,
    )
    .unwrap();
    let before = files(&app.root);
    let error = run(&app.root, "scaffold comment title:string").unwrap_err();
    assert!(error.contains("ts-rs"), "{error}");
    assert_eq!(files(&app.root), before);
}

/// The migration, the reference and the model take a name with digits the way
/// `#[model]` does, so they mean the same table.
#[rstest]
#[case("item00", "item01")]
#[case("Item00", "item_01")]
#[case("item00s", "Item01s")]
fn digits_stay_with_their_word(#[case] parent: &str, #[case] child: &str) {
    let app = app("postgres");
    run(&app.root, &format!("model {parent} title:string")).unwrap();
    run(&app.root, &format!("scaffold {child} item00:references")).unwrap();
    run(&app.root, "migration AddLine2ToItem01s line2:string").unwrap();

    let files = files(&app.root);
    let migrations: String = files
        .iter()
        .filter(|(path, _)| path.starts_with("src/migrations/m2") && !path.contains("000001"))
        .map(|(_, source)| source.as_str())
        .collect();
    for call in [
        r#"create_table("item00s""#,
        r#"create_table("item01s""#,
        r#"references("item00_id", "item00s")"#,
        r#"add_column("item01s", "line2""#,
    ] {
        assert!(migrations.contains(call), "{call}\n{migrations}");
    }
    assert!(files["src/models/item00.rs"].contains("pub struct Item00 "));
    assert!(files["src/models/item01.rs"].contains("item00: Item00"));
    assert!(files["src/routes.rs"].contains("controllers::item01s"));
}

/// The routes a controller or scaffold draws, or its file, may be there already.
#[rstest]
#[case("controller post index", "scaffold post title:string", "`/api/posts`")]
#[case("controller posts", "scaffold post title:string", "already exists")]
#[case("scaffold post title:string", "controller post", "`/api/posts`")]
#[case("controller posts index", "controller post index", "`/api/posts`")]
fn routes_are_not_drawn_twice(#[case] first: &str, #[case] second: &str, #[case] why: &str) {
    let tree = app("postgres");
    run(&tree.root, first).unwrap();
    let before = files(&tree.root);
    let error = run(&tree.root, second).unwrap_err();
    assert!(error.contains(why), "{error}");
    assert_eq!(files(&tree.root), before);
}

/// As in Rails, a controller the app has is an error, whichever actions are named.
#[rstest]
#[case("controller page index", "controller page show")]
#[case("controller page index", "controller page index")]
#[case("controller page", "controller page show")]
#[case("controller admin/page index", "controller Admin::Page show")]
fn a_controller_that_exists_is_refused(#[case] first: &str, #[case] second: &str) {
    let tree = app("postgres");
    run(&tree.root, first).unwrap();
    let before = files(&tree.root);
    let error = run(&tree.root, second).unwrap_err();
    assert!(error.contains("page.rs` already exists"), "{error}");
    assert!(error.contains("`src/routes.rs`"), "{error}");
    assert_eq!(files(&tree.root), before);
}

/// A controller whose file was deleted, with its routes left, is not wired a second time.
#[test]
fn the_routes_of_a_deleted_controller_are_not_drawn_twice() {
    let tree = app("postgres");
    run(&tree.root, "controller posts index").unwrap();
    fs::remove_file(tree.root.join("src/controllers/posts.rs")).unwrap();
    let error = run(&tree.root, "controller posts index").unwrap_err();
    assert!(error.contains("already draws `/api/posts`"), "{error}");
}

/// A route in a block answers under the path of that block, and nowhere else.
#[test]
fn a_path_is_drawn_where_its_block_puts_it() {
    let tree = app("postgres");
    run(&tree.root, "controller admin/posts index").unwrap();
    run(&tree.root, "controller posts index").unwrap();

    for block in [
        "routes.scope(\"/api\", |api| {\n        api.get(\"/films\", films);\n    });",
        "routes.namespace(\n        \"api\", |api| {\n        api.get(\"/films\", films);\n    });",
        "routes.scope(\"/x\", |x| { x.get(\"/{id}\", x); });\n    routes.get(\"/api/films\", films);",
    ] {
        let tree = app("postgres");
        let file = tree.root.join("src/routes.rs");
        let routes = fs::read_to_string(&file).unwrap();
        let at = routes.rfind('}').unwrap();
        fs::write(&file, format!("{}    {block}\n}}\n", &routes[..at])).unwrap();
        let error = run(&tree.root, "controller films index").unwrap_err();
        assert!(error.contains("already draws `/api/films`"), "{error}");
        run(&tree.root, "controller admin/films index").unwrap();
    }
}

/// The timestamps a new table gets by itself are not written a second time, and nothing that was
/// asked for is left out.
#[rstest]
#[case("model thing", "src/models/thing.rs")]
#[case("scaffold thing", "src/models/thing.rs")]
#[case("migration CreateThings", "")]
fn timestamps_are_named_only_without_the_generated_ones(#[case] what: &str, #[case] model: &str) {
    let tree = app("postgres");
    let before = files(&tree.root);
    let error = run(
        &tree.root,
        &format!("{what} name:string created_at:string!"),
    )
    .unwrap_err();
    assert!(error.contains("`created_at` is there twice"), "{error}");
    assert!(error.contains("--without-tz"), "{error}");
    assert_eq!(files(&tree.root), before);

    let fields = "name:string created_at:tstz! updated_at:string! create_at:string!";
    run(&tree.root, &format!("{what} {fields} --without-tz")).unwrap();
    let written: String = files(&tree.root)
        .into_iter()
        .filter(|(path, _)| path.contains("create_things") || path == model)
        .map(|(_, source)| source)
        .collect();
    assert!(written.contains("\"created_at\""), "{written}");
    assert!(written.contains("\"create_at\""), "{written}");
    assert!(!written.contains("t.timestamps"), "{written}");
    // A join table has none of its own.
    run(
        &tree.root,
        "migration CreateJoinTableUsersAndGroups created_at:tstz!",
    )
    .unwrap();
    let mut join = files(&tree.root).into_iter();
    let (_, join) = join
        .find(|(path, _)| path.contains("users_and_groups"))
        .unwrap();
    assert!(join.contains("\"created_at\""), "{join}");
    if !model.is_empty() {
        assert!(
            written.contains("\n    pub created_at: Timestamp"),
            "{written}"
        );
        assert!(!written.contains("none)]\n    pub created_at"), "{written}");
        assert!(
            written.contains("#[timestamp(none)]\n    pub updated_at: String"),
            "{written}"
        );
        assert!(written.contains("pub create_at: String"), "{written}");
    }
}

/// Its pages would be where the app serves its files from.
#[test]
fn a_scaffold_does_not_take_the_path_of_the_static_files() {
    let tree = app("postgres");
    fs::create_dir_all(tree.root.join("src/initializers")).unwrap();
    fs::write(tree.root.join("src/initializers/view_engine.rs"), "").unwrap();
    let yaml = DATABASE
        .replace("DRIVER", "postgres")
        .replace("/static", "/assets");
    fs::write(tree.root.join("config/development.yaml"), yaml).unwrap();
    let error = run(&tree.root, "scaffold asset title:string").unwrap_err();
    assert!(error.contains("static files at `/assets`"), "{error}");
    run(&tree.root, "model asset title:string").unwrap();
}

/// `PageView` is the view of the page.
#[test]
fn a_scaffold_has_no_enum_called_as_its_view() {
    let error = refused("postgres", "scaffold page view:enum:list,grid");
    assert!(error.contains("`PageView`"), "{error}");
    run(&app("postgres").root, "model page view:enum:list,grid").unwrap();
}

/// The model reads columns the migration never made.
#[test]
fn a_model_over_its_migration_has_no_other_columns() {
    let tree = app("postgres");
    run(&tree.root, "migration CreateMovies title:string").unwrap();
    let before = files(&tree.root);
    let line = "model movie title:string body:text user:references";
    let error = run(&tree.root, line).unwrap_err();
    assert!(error.contains("without `body`, `user_id`"), "{error}");
    assert!(error.contains("Add<Column>ToMovies"), "{error}");
    assert_eq!(files(&tree.root), before);

    run(
        &tree.root,
        "migration AddBodyToMovies body:text user:references",
    )
    .unwrap();
    run(&tree.root, line).unwrap();
}

/// A table that was dropped is made again, by a migration with a name of its own.
#[test]
fn a_model_of_a_dropped_table_has_a_migration_of_its_own() {
    let tree = app("postgres");
    run(&tree.root, "migration CreateMovies title:string").unwrap();
    fs::write(
        tree.root.join("src/migrations/m20990101_000001_drop.rs"),
        r#"fn change(s: &mut Schema) { s.drop_table("movies"); }"#,
    )
    .unwrap();
    let list = tree.root.join("src/migrations/mod.rs");
    let text = fs::read_to_string(&list).unwrap();
    let marker = "    // inject-above";
    let text = text.replace(marker, &format!("    m20990101_000001_drop,\n{marker}"));
    fs::write(&list, text).unwrap();

    for line in [
        "model movie title:string body:text",
        "migration CreateMovies body:text",
    ] {
        let before = files(&tree.root);
        let error = run(&tree.root, line).unwrap_err();
        assert!(error.contains("Rename that file"), "{error}");
        assert_eq!(files(&tree.root), before);
    }
    let old = files(&tree.root)
        .into_keys()
        .find(|file| file.ends_with("_create_movies.rs"))
        .unwrap();
    let new = old.replace("create_movies", "create_first_movies");
    fs::rename(tree.root.join(old), tree.root.join(new)).unwrap();
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replace("create_movies", "create_first_movies")).unwrap();
    run(&tree.root, "model movie title:string body:text").unwrap();
    let files = files(&tree.root);
    let made = files.keys().filter(|file| file.ends_with("_movies.rs"));
    assert_eq!(made.count(), 2);
}

/// Without a field there is nothing to send: no parameter and no `json!` is left unused.
#[test]
fn a_scaffold_without_fields_has_nothing_unused() {
    let tree = app("postgres");
    run(&tree.root, "scaffold like").unwrap();
    let files = files(&tree.root);
    assert!(files["src/controllers/likes.rs"].contains("Json(_params)"));
    assert!(!files["tests/requests/likes.rs"].contains("serde_json::json;"));
}

#[rstest]
#[case("migration CreateJoinTableUsersAndGroups")]
#[case("migration CreateJoinTableGroupsAndUsers")]
fn a_join_table_the_app_has_is_not_created_again(#[case] line: &str) {
    let tree = app("postgres");
    run(&tree.root, "migration CreateJoinTableUsersAndGroups").unwrap();
    let before = files(&tree.root);
    let result = run(&tree.root, line);
    // The same command is a second run, which keeps what is there.
    if line.ends_with("AndUsers") {
        let error = result.unwrap_err();
        assert!(error.contains("already created by"), "{error}");
    }
    assert_eq!(files(&tree.root), before);
}

/// `DoThing` is not `UndoThing`.
#[test]
fn a_migration_is_not_taken_for_one_whose_name_ends_the_same() {
    let tree = app("postgres");
    run(&tree.root, "migration UndoThing").unwrap();
    run(&tree.root, "migration Thing").unwrap();
    let files = files(&tree.root);
    let made = files.keys().filter(|file| file.ends_with("_thing.rs"));
    assert_eq!(made.count(), 2);
}

#[test]
fn a_mailer_the_app_has_is_not_generated_again() {
    let tree = app("postgres");
    run(&tree.root, "mailer user welcome").unwrap();
    let before = files(&tree.root);
    let error = run(&tree.root, "mailer user reset").unwrap_err();
    assert!(error.contains("already has `UserMailer`"), "{error}");
    assert_eq!(files(&tree.root), before);
}

/// The key goes with its index and its column.
#[test]
fn a_migration_removes_a_reference() {
    let tree = app("postgres");
    run(
        &tree.root,
        "migration RemoveGuestFromUsers guest:references?{to_table=users}",
    )
    .unwrap();
    let files = files(&tree.root);
    let (_, source) = files
        .iter()
        .find(|(file, _)| file.ends_with("_remove_guest_from_users.rs"))
        .unwrap();
    assert!(
        source.contains(r#"s.remove_reference("users", "guest_id", "users")"#),
        "{source}"
    );
}

/// A migration with nothing to change is a stub without a warning.
#[rstest]
#[case("migration AddNothingToUsers")]
#[case("migration RemoveNothingFromUsers")]
#[case("migration FixUsers")]
fn a_migration_with_nothing_to_change_does_not_use_the_schema(#[case] line: &str) {
    let tree = app("postgres");
    run(&tree.root, line).unwrap();
    let files = files(&tree.root);
    let made = files
        .iter()
        .find(|(file, _)| file.starts_with("src/migrations/m2") && !file.contains("20220101"));
    let (_, source) = made.unwrap();
    assert!(source.contains("_s: &mut Schema"), "{source}");
}

/// The database, the JSON, the fixtures and the test spell a value the same way.
#[test]
fn the_values_of_an_enum_are_spelled_one_way() {
    let tree = app("postgres");
    run(
        &tree.root,
        "scaffold page state:enum:in-review,Done! null:string",
    )
    .unwrap();
    let files = files(&tree.root);
    for file in ["tests/fixtures/pages.yml", "tests/requests/pages.rs"] {
        assert!(files[file].contains("in_review"), "{}", files[file]);
        assert!(!files[file].contains("in-review"), "{}", files[file]);
    }
    let fixtures = &files["tests/fixtures/pages.yml"];
    assert!(fixtures.contains("\"null\":"), "{fixtures}");
}

/// The routes are as `cargo fmt` leaves them, so `destroy` finds them again.
#[test]
fn public_routes_are_written_as_rustfmt_does() {
    let tree = app("postgres");
    fs::write(tree.root.join("src/models/session.rs"), "").unwrap();
    run(&tree.root, "controller pages show").unwrap();
    let routes = &files(&tree.root)["src/routes.rs"];
    assert!(
        routes.contains("routes.allow_unauthenticated(|routes| {\n"),
        "{routes}"
    );
}

/// The test asks for the path the routes draw.
#[test]
fn the_test_of_a_controller_has_the_path_of_its_routes() {
    let tree = app("postgres");
    run(&tree.root, "controller API status").unwrap();
    let files = files(&tree.root);
    let path = files["src/routes.rs"]
        .split('"')
        .find(|word| word.starts_with("/api/"))
        .unwrap()
        .to_string();
    let test = &files["tests/requests/api.rs"];
    assert!(test.contains(&path), "{path}\n{test}");
}
