include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = User::insert_many([User::new().email("a@x.test")]);
}

fn main() {}
