// base_test.rb:699 `[1, topic].sort` raises ArgumentError (an Integer and a Topic do not compare). A
// list holds one type: an integer and a topic do not make a `Vec`, so the sort is never attempted.

use loco_orm_conformance::models::Topic;

fn sorted(topic: Topic) -> Vec<Topic> {
    let mut list = vec![1, topic];
    list.sort();
    list
}

fn main() {}
