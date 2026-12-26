// serialization_test.rb:60 `ActiveRecord::Base.include_root_in_json = true; klazz = Class.new(Base); klazz.include_root_in_json = false`: a class-level setting that subclasses inherit and override at runtime.
// There is no class-level mutable setting and no subclassing: the root is chosen per call (`Serializable::include_root`), so a class-wide setter does not exist.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::set_include_root_in_json(true);
}

fn main() {}
// probe-expects: E0599
