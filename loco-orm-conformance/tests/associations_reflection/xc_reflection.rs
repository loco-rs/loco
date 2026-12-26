//! `reflection_test.rb` module-nested class-name rows (unit XC, D2227): the klass of a relation is the module path of its
//! target type, read as the Ruby constant it spells (`my_application::business::Company` is `MyApplication::Business::Company`).

use loco_orm::RelationInfo;
use loco_orm_conformance::ar::assoc::xc_reflection::{
    admin, my_application, nested, Customer, User as TopUser,
};
use loco_orm_conformance::oracle::{check_held, check_holds, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

/// A Ruby class by name, as the trace records it (`{"__class": ..}`).
struct Class(String);

impl Ser for Class {
    fn ser(&self) -> Value {
        json!({ "__class": self.0 })
    }
}

/// The constant a target path spells, relative to the fixture module: `a_b::c::D` -> `AB::C::D`; a name at the
/// top of the fixture module is a top-level constant.
fn ruby_class(path: &str) -> Class {
    let inside = path.rsplit("xc_reflection::").next().unwrap_or(path);
    let camel = |segment: &str| {
        segment
            .split('_')
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
            })
            .collect::<String>()
    };
    Class(inside.split("::").map(camel).collect::<Vec<_>>().join("::"))
}

/// `Reflection.create(:has_many, nil, nil, { class_name: "MyApplication::Business::Company" }, Customer).klass`.
#[tokio::test]
async fn reflection__test_reflection_klass_for_nested_class_name() {
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(Customer::companies);
    check_holds(
        "L140",
        ruby_class(info.target_path).0 == "MyApplication::Business::Company",
    );
}

#[tokio::test]
async fn reflection__test_reflection_klass_with_same_demodularized_name() {
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(admin::User::user);
    check("L202", &ruby_class(info.target_path));
    let _ = TopUser::query();
}

#[tokio::test]
async fn reflection__test_reflection_klass_with_same_demodularized_different_modularized_name() {
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(admin::User::nested_user);
    check("L214", &ruby_class(info.target_path));
}

#[tokio::test]
async fn reflection__test_reflection_klass_with_same_modularized_name() {
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(nested::NestedUser::nested_users);
    check("L226", &ruby_class(info.target_path));
}

#[tokio::test]
async fn reflection__test_reflection_klass_for_nested_association_with_top_level_module() {
    let _cx = Cx::new(&[]).await;
    let info = RelationInfo::describe(nested::Child::children);
    check("L238", &ruby_class(info.target_path));
}

/// `assert_reflection klass, association, klass: .., class_name: .., table_name: ..`: the reflection found by its
/// name, the class it reaches and that class's table.
#[tokio::test]
async fn reflection__test_association_reflection_in_modules() {
    use my_application::{billing::Account, business::Firm};
    let _cx = Cx::new(&[]).await;
    let of = |all: Vec<RelationInfo>, name: &str| all.into_iter().find(|r| r.name == name);
    let reflections = [
        of(Firm::relation_infos(), "clients_of_firm"),
        of(Account::relation_infos(), "firm"),
        of(Account::relation_infos(), "qualified_billing_firm"),
        of(Account::relation_infos(), "unqualified_billing_firm"),
        of(Account::relation_infos(), "nested_qualified_billing_firm"),
        of(Account::relation_infos(), "nested_unqualified_billing_firm"),
    ];
    for reflection in reflections {
        check_held("L751", &["assert"], reflection.is_some());
        let reflection = reflection.unwrap();
        check("L753", &ruby_class(reflection.target_path));
        unchecked(
            "L753",
            &["assert_equal"],
            "`class_name` is the text the model wrote; the relation names a type",
        );
        check("L753", &reflection.target_table);
    }
}
