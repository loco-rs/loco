// attribute_methods_test.rb:1043 `privatize("title=(value)")`: a private writer raises `NoMethodError` outside the class.
// A column is a field; assigning a private field is rejected by the compiler outside its module (E0616).

use loco_orm::prelude::*;

mod models {
    use loco_orm::prelude::*;

    #[model(table_name = "topics")]
    pub struct Topic {
        pub id: Id<Topic>,
        title: Option<String>,
    }
}

fn probe(mut topic: models::Topic) {
    topic.title = None;
}

fn main() {}
// probe-expects: E0616
