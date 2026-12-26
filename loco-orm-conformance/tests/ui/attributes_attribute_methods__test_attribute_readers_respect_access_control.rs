// attribute_methods_test.rb:1033 `privatize("title")`: a private attribute reader raises `NoMethodError` outside the class.
// A column is a field; a private field is rejected by the compiler outside its module (E0616).

use loco_orm::prelude::*;

mod models {
    use loco_orm::prelude::*;

    #[model(table_name = "topics")]
    pub struct Topic {
        pub id: Id<Topic>,
        title: Option<String>,
    }
}

fn probe(topic: models::Topic) {
    let _ = topic.title;
}

fn main() {}
// probe-expects: E0616
