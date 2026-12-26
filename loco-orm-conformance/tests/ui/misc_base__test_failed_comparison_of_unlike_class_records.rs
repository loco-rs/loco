// base_test.rb:670 `[ topics(:first), posts(:welcome) ].sort` raises ArgumentError ("comparison of
// Topic with Post failed"). A list holds one type: a topic and a post do not make a `Vec`, so the
// comparison is never attempted.

use loco_orm_conformance::models::{Post, Topic};

fn mixed(topic: Topic, post: Post) -> Vec<Topic> {
    vec![topic, post]
}

fn main() {}
