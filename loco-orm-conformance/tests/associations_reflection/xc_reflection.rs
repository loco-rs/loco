//! `reflection_test.rb` module-nested class-name rows (unit XC, D2227): the klass of a relation is the module path of its
//! target type, read as the Ruby constant it spells (`my_application::business::Company` is `MyApplication::Business::Company`).

use loco_orm::RelationInfo;
use loco_orm_conformance::ar::assoc::xc_reflection::{admin, nested, Customer, User as TopUser};
use loco_orm_conformance::oracle::check_holds;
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
