include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = User::insert_all([User::new().email("a@x.test")]);
}

fn main() {}
