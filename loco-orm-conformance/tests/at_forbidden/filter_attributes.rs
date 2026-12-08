//! `filter_attributes_test.rb`: `filter_attributes` redacts attribute values as `[FILTERED]` in `inspect`
//! (`Debug`) and `pretty_print` (`{:#?}`). A record's text is Rust's, so each Rails substring is stated
//! as the pattern it means for that text: `name: nil` is `name: None`. `ActiveRecord::Base.filter_attributes
//! = [..]` is `filter::set_default` with a guard that restores it (`teardown`).
#![allow(non_snake_case)]
use loco_orm::filter;
use loco_orm::prelude::*;
use loco_orm_conformance::models::{AdminAccount, AdminUser};
use loco_orm_conformance::prelude::*;

use crate::models::{AuthUser, OpenAccount};

/// `fixtures :"admin/users", :"admin/accounts"` (`filter_attributes_test.rb:11`).
const FIXTURES: &[&str] = &["admin/users", "admin/accounts"];

/// `ActiveRecord::Base.filter_attributes = [:name]` (`setup`): `name` of every model of the test.
fn name_filters() -> Vec<AttrFilter> {
    vec![
        AttrFilter::column(AdminUser::name),
        AttrFilter::column(AdminAccount::name),
    ]
}

fn filtered(text: &str) -> usize {
    text.matches("[FILTERED]").count()
}

/// An unsaved `Admin::User.new`: every attribute NULL.
fn new_user() -> AdminUser {
    AdminUser {
        id: Id::new(0),
        name: None,
        settings: None,
        parent: None,
        spouse: None,
        configs: None,
        preferences: None,
        json_data: None,
        json_data_empty: None,
        params: None,
        account_id: None,
        json_options: None,
    }
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _filters = filter::set_default(name_filters());
    let users = AdminUser::query()
        .order_by(AdminUser::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for user in &users {
        let text = format!("{user:?}");
        check_match("L25", &text, r"name: \[FILTERED\]");
        check("L26", &filtered(&text));
    }
    let accounts = AdminAccount::query()
        .order_by(AdminAccount::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for account in &accounts {
        let text = format!("{account:?}");
        check_match("L30", &text, r"name: \[FILTERED\]");
        check("L31", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_affects_attribute_for_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _filters = filter::set_default(name_filters());
    let users = AdminUser::query()
        .order_by(AdminUser::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for user in &users {
        // Rails records an opaque `InspectionMask` object here: both checks are skips.
        check("L37", &user.attribute_for_inspect(AdminUser::name));
    }
}

#[tokio::test]
async fn filter_attributes__test_string_filter_attributes_perform_partial_match() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _filters = filter::set_default([AttrFilter::name_contains("n")]);
    let accounts = AdminAccount::query()
        .order_by(AdminAccount::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for account in &accounts {
        let text = format!("{account:?}");
        check_match("L44", &text, r"name: \[FILTERED\]");
        check("L45", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_regex_filter_attributes_are_accepted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let exact = regex::Regex::new(r"\An\z").unwrap();
    let default = filter::set_default([AttrFilter::name_where(move |name| exact.is_match(name))]);
    let account = AdminAccount::find_by(AdminAccount::name.eq("37signals"), &tx)
        .await
        .unwrap()
        .expect("37signals");
    let text = format!("{account:?}");
    check_match("L52", &text, r#"name: Some\("37signals"\)"#);
    check("L53", &filtered(&text));
    drop(default);

    let prefix = regex::Regex::new(r"\An").unwrap();
    let _default = filter::set_default([AttrFilter::name_where(move |name| prefix.is_match(name))]);
    let account = account.reload(&tx).await.unwrap();
    let text = format!("{account:?}");
    check_match("L57", &text, r"name: \[FILTERED\]");
    check("L58", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_proc_filter_attributes_are_accepted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `lambda { |key, value| value.reverse! if key == "name" }`
    let _filters = filter::set_default([AttrFilter::rewrite::<AdminAccount>(|column, text| {
        if column.is(AdminAccount::name) {
            text.chars().rev().collect()
        } else {
            text
        }
    })]);
    let account = AdminAccount::find_by(AdminAccount::name.eq("37signals"), &tx)
        .await
        .unwrap()
        .expect("37signals");
    check_match("L64", &format!("{account:?}"), r#"name: "slangis73""#);
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_could_be_overwritten_by_models() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _filters = filter::set_default(name_filters());
    let accounts = AdminAccount::query()
        .order_by(AdminAccount::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for account in &accounts {
        let text = format!("{account:?}");
        check_match("L76", &text, r"name: \[FILTERED\]");
        check("L77", &filtered(&text));
    }

    // `Admin::Account.filter_attributes = []`: the model's own (empty) list; another model is unaffected.
    let users = AdminUser::query()
        .order_by(AdminUser::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for user in &users {
        let text = format!("{user:?}");
        check_match("L85", &text, r"name: \[FILTERED\]");
        check("L86", &filtered(&text));
    }
    let open = OpenAccount::query()
        .order_by(OpenAccount::id.asc())
        .all(&tx)
        .await
        .unwrap();
    for account in &open {
        let text = format!("{account:?}");
        check_match("L90", &text, r"name: \[FILTERED\]");
        check("L91", &filtered(&text));
    }
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_not_filter_nil_value() {
    let _cx = Cx::new(FIXTURES).await;
    let _filters = filter::set_default(name_filters());
    // `Admin::Account.new`: an unsaved record, every attribute NULL.
    let account = AdminAccount {
        id: Id::new(0),
        name: None,
    };
    let text = format!("{account:?}");
    check_match("L101", &text, r"name: None");
    check_match("L102", &text, r"name: \[FILTERED\]");
    check("L103", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_handle_filtered_value_properly() {
    let _cx = Cx::new(FIXTURES).await;
    // `User.filter_attributes = ["auth"]` is the model's own setting.
    let user = AuthUser {
        id: Id::new(0),
        token: Some("[FILTERED]".into()),
        auth_token: Some("[FILTERED]".into()),
        password_digest: None,
        recovery_password_digest: None,
    };
    let text = format!("{user:?}");
    check_match("L110", &text, r"auth_token: \[FILTERED\]");
    check_match("L111", &text, r#"[^_]token: Some\("\[FILTERED\]"\)"#);
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _filters = filter::set_default(name_filters());
    let david = AdminUser::find(
        Id::new(loco_orm_conformance::fixtures::admin__users::DAVID),
        &tx,
    )
    .await
    .unwrap();
    // `PP.pp(user, StringIO.new(actual))` is `{:#?}`.
    let text = format!("{david:#?}");
    check_match("L121", &text, r"name: \[FILTERED\]");
    check("L122", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_not_filter_nil_value() {
    let _cx = Cx::new(FIXTURES).await;
    let _filters = filter::set_default(name_filters());
    let text = format!("{:#?}", new_user());
    check_match("L130", &text, r"name: None");
    check_match("L131", &text, r"name: \[FILTERED\]");
    check("L132", &filtered(&text));
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_handle_filtered_value_properly(
) {
    let _cx = Cx::new(FIXTURES).await;
    let user = AuthUser {
        id: Id::new(0),
        token: Some("[FILTERED]".into()),
        auth_token: Some("[FILTERED]".into()),
        password_digest: None,
        recovery_password_digest: None,
    };
    let text = format!("{user:#?}");
    check_match("L141", &text, r"auth_token: \[FILTERED\]");
    check_match("L142", &text, r"token: \[FILTERED\]");
}
