include!("support/models.rs");

// Rails `Post.attribute :wibble, Type::Value.new`: a model's fields are its struct's.
#[allow(dead_code, unused_variables)]
fn case() {
    Post::attribute("wibble");
}

fn main() {}
