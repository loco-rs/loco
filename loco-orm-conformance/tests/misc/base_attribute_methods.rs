//! `base_test.rb` ignored and permitted columns (`na(R11)` re-triaged to `port`).
//!
//! Rails asks `respond_to?(:name)`, `:name=` and `:name?`; Rust has one answer per attribute,
//! `Model::has_attribute(name)`: a column the struct declares, a `#[transient]` attribute or an
//! alias. A column named by `ignored_columns` is not declared, so it has none of the three. A
//! model that declares only some columns of its table is `only_columns`.
use loco_orm::model::Model;
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `Developer` (`ignored_columns = %w(first_name last_name)`), and `SubDeveloper < Developer`.
#[model(table_name = "developers", ignored_columns = ["first_name", "last_name"])]
pub struct IgnoringDeveloper {
    pub id: Id<IgnoringDeveloper>,
    pub name: Option<String>,
    #[transient]
    pub last_name: Option<String>,
}

/// `OnlyColumnsDeveloper`: `only_columns = %w[name salary firm_id mentor_id]`.
#[model(table_name = "developers", ignored_columns)]
pub struct OnlyColumnsDeveloper {
    pub id: Id<OnlyColumnsDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}

fn has<M: Model>(name: &str) -> bool {
    M::has_attribute(name)
}

#[tokio::test]
async fn base__test_ignored_columns_have_no_attribute_methods() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&["developers"]).await;
    // `first_name`, `first_name=`, `first_name?` on Developer, SubDeveloper and
    // SymbolIgnoredDeveloper: the same model for each.
    for line in 1813..=1821 {
        check(
            &format!("L{line}"),
            &!has::<IgnoringDeveloper>("first_name"),
        );
    }
}

#[tokio::test]
async fn base__test_ignored_columns_don_t_prevent_explicit_declaration_of_attribute_methods() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&["developers"]).await;
    for line in 1825..=1833 {
        check(&format!("L{line}"), &has::<IgnoringDeveloper>("last_name"));
    }
}

#[tokio::test]
async fn base__test_permitted_columns_have_attribute_methods() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&["developers"]).await;
    check("L1837", &has::<OnlyColumnsDeveloper>("id"));
    let mut line = 1838;
    for name in ["name", "salary", "firm_id", "mentor_id"] {
        for _ in 0..3 {
            check(&format!("L{line}"), &has::<OnlyColumnsDeveloper>(name));
            line += 1;
        }
    }
}

#[tokio::test]
async fn base__test_not_permitted_columns_have_not_attribute_methods() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&["developers"]).await;
    for line in 1853..=1855 {
        check(
            &format!("L{line}"),
            &!has::<OnlyColumnsDeveloper>("first_name"),
        );
    }
    for line in 1856..=1858 {
        check(
            &format!("L{line}"),
            &!has::<OnlyColumnsDeveloper>("legacy_created_at"),
        );
    }
}

/// `primary_keys_test.rb:48` (`na(R11)` re-triaged to `port`): a model whose key is not called
/// `id` has no `id` attribute to read, so `read_attribute(:id)` is nil.
#[tokio::test]
async fn primary_keys__test_read_attribute_with_custom_primary_key_does_not_return_it_when_reading_the_id_attribute(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L52",
        &has::<loco_orm_conformance::models::Keyboard>("id").then_some(1_i64),
    );
}
