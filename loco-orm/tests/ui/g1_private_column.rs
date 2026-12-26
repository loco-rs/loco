//! A column constant is as visible as its field: another module names neither.
mod blog {
    use loco_orm::prelude::*;

    #[model(alias_attribute(heading = "title"))]
    pub struct Post {
        pub id: Id<Post>,
        title: String,
        #[transient]
        draft: Option<String>,
    }

    pub mod admin {
        use loco_orm::prelude::*;

        #[model]
        pub struct Note {
            pub id: Id<Note>,
            pub(super) body: String,
        }
    }
}

fn main() {
    let _ = blog::Post::id;
    let _ = blog::Post::title;
    let _ = blog::Post::heading;
    let _ = blog::Post::draft;
    let _ = blog::admin::Note::body;
}
// probe-expects: E0624
