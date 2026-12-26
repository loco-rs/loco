//! `privatize("title=(value)")`: `new(title: ..)` and `attributes = { title: .. }` from outside.
use loco_orm::prelude::*;

mod privatized {
    use loco_orm::prelude::*;

    #[model(table_name = "topics")]
    pub struct PrivateTopic {
        pub id: Id<PrivateTopic>,
        title: Option<String>,
    }
}

fn case(topic: privatized::PrivateTopic) {
    use privatized::PrivateTopic;
    let _ = PrivateTopic::new().set(PrivateTopic::title, "Rants about pants");
    let _ = topic.change().set(PrivateTopic::title, "Ants in pants");
}

fn main() {}
