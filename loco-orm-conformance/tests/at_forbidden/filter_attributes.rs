//! `filter_attributes_test.rb` (D254): `ActiveRecord::Base.filter_attributes = [..]` is
//! `loco_orm::filter::set_default([AttrFilter..])` (a process-wide default, so these tests take a lock and
//! hold the guard that restores it), a model's own list is `#[model(filter_attributes = [..])]`.
//! `inspect` is `{:?}` and `pretty_print` is `{:#?}`. Rails' text is in Rails' dialect (`name: nil`, a bare
//! string), loco-orm's is Rust's (`name: None`, a `Some(..)` wrapper), so the ports state what the Rails
//! regexp means for the Rust text as the pattern; the oracle supplies the polarity and the counts.
//! The marshal row is `na(R09)`.
use crate::models::{
    FilteredAccount as AdminAccount, FilteredAuthUser as User, FilteredUser as AdminUser,
    UnfilteredAccount,
};
use loco_orm::filter::set_default;
use loco_orm::{AttrFilter, Model, NewRow};
use loco_orm_conformance::fixtures::admin__users;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :"admin/users", :"admin/accounts"`.
const FIXTURES: &[&str] = &["admin/users", "admin/accounts"];

/// The default filters are process-wide: one test at a time.
static DEFAULTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn filtered(text: &str) -> usize {
    text.matches("[FILTERED]").count()
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    for user in AdminUser::all().on(&tx).await.unwrap() {
        let text = format!("{user:?}");
        check_match("L25", &text, r"name: \[FILTERED\]");
        check("L26", &filtered(&text));
    }
    for account in AdminAccount::all().on(&tx).await.unwrap() {
        let text = format!("{account:?}");
        check_match("L30", &text, r"name: \[FILTERED\]");
        check("L31", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_affects_attribute_for_inspect() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    for user in AdminUser::all().on(&tx).await.unwrap() {
        let shown = user.attribute_for_inspect(AdminUser::name);
        // Rails records an opaque `InspectionMask` for the value, whose `==` is the text it stands
        // for; the recorded `expected` is "[FILTERED]" and the shown text must be exactly that.
        loco_orm_conformance::oracle::check_equals_recorded_expected("L37", &shown);
    }
}

#[tokio::test]
async fn filter_attributes__test_string_filter_attributes_perform_partial_match() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `["n"]` is a partial match on the column name.
    let _default = set_default([AttrFilter::name_contains("n")]);
    for account in AdminAccount::all().on(&tx).await.unwrap() {
        let text = format!("{account:?}");
        check_match("L44", &text, r"name: \[FILTERED\]");
        check("L45", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_regex_filter_attributes_are_accepted() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `[/\An\z/]`: the whole column name.
    let first = set_default([AttrFilter::name_where(|name| name == "n")]);
    let account = AdminAccount::find_by(AdminAccount::name.eq("37signals"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let text = format!("{account:?}");
    check_match("L52", &text, r#"name: Some\("37signals"\)"#);
    check("L53", &filtered(&text));
    drop(first);

    // `[/\An/]`: a name that starts with `n`.
    let _second = set_default([AttrFilter::name_where(|name| name.starts_with('n'))]);
    let account = account.reload().on(&tx).await.unwrap();
    let text = format!("{account:?}");
    check_match("L57", &text, r"name: \[FILTERED\]");
    check("L58", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_proc_filter_attributes_are_accepted() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `lambda { |key, value| value.reverse! if key == "name" }`: a typed rewrite of the shown text.
    let _default = set_default([AttrFilter::rewrite::<AdminAccount>(|column, text| {
        if column.name() == "name" {
            format!(
                "{:?}",
                text.trim_matches('"').chars().rev().collect::<String>()
            )
        } else {
            text
        }
    })]);
    let account = AdminAccount::find_by(AdminAccount::name.eq("37signals"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_match("L64", &format!("{account:?}"), r#"name: "slangis73""#);
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_could_be_overwritten_by_models() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    for account in AdminAccount::all().on(&tx).await.unwrap() {
        let text = format!("{account:?}");
        check_match("L76", &text, r"name: \[FILTERED\]");
        check("L77", &filtered(&text));
    }
    // `Admin::Account.filter_attributes = []` does not impact other models.
    for user in AdminUser::all().on(&tx).await.unwrap() {
        let text = format!("{user:?}");
        check_match("L85", &text, r"name: \[FILTERED\]");
        check("L86", &filtered(&text));
    }
    for account in UnfilteredAccount::all().on(&tx).await.unwrap() {
        let text = format!("{account:?}");
        check_match("L90", &text, r"name: \[FILTERED\]");
        check("L91", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_not_filter_nil_value() {
    if known_gap(Dialect::Sqlite, "unsaved-debug") || known_gap(Dialect::Postgres, "unsaved-debug")
    {
        return;
    }
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    // `Admin::Account.new`
    let account = AdminAccount::new().unsaved(&tx).await.unwrap();
    let text = format!("{account:?}");
    check_match("L101", &text, r"name: None");
    check_match("L102", &text, r"name: \[FILTERED\]");
    check("L103", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_handle_filtered_value_properly() {
    if known_gap(Dialect::Sqlite, "unsaved-debug") || known_gap(Dialect::Postgres, "unsaved-debug")
    {
        return;
    }
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("auth")]);
    let user = User::new()
        .set(User::token, "[FILTERED]")
        .set(User::auth_token, "[FILTERED]")
        .unsaved(&tx)
        .await
        .unwrap();
    let text = format!("{user:?}");
    check_match("L110", &text, r"auth_token: \[FILTERED\]");
    check_match("L111", &text, r#"token: Some\("\[FILTERED\]"\)"#);
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print() {
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    let user = AdminUser::find(admin__users::DAVID).on(&tx).await.unwrap();
    let text = format!("{user:#?}");
    check_match("L121", &text, r"name: \[FILTERED\]");
    check("L122", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_not_filter_nil_value() {
    if known_gap(Dialect::Sqlite, "unsaved-debug") || known_gap(Dialect::Postgres, "unsaved-debug")
    {
        return;
    }
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("name")]);
    let user = AdminUser::new().unsaved(&tx).await.unwrap();
    let text = format!("{user:#?}");
    check_match("L130", &text, r"name: None");
    check_match("L131", &text, r"name: \[FILTERED\]");
    check("L132", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_handle_filtered_value_properly(
) {
    if known_gap(Dialect::Sqlite, "unsaved-debug") || known_gap(Dialect::Postgres, "unsaved-debug")
    {
        return;
    }
    let _one = DEFAULTS.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _default = set_default([AttrFilter::name_contains("auth")]);
    let user = User::new()
        .set(User::token, "[FILTERED]")
        .set(User::auth_token, "[FILTERED]")
        .unsaved(&tx)
        .await
        .unwrap();
    let text = format!("{user:#?}");
    check_match("L141", &text, r"auth_token: \[FILTERED\]");
    check_match("L142", &text, r"token: \[FILTERED\]");
}
