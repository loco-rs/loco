include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = User::insert_all([NewUser { email: "a@x.test".into() }]);
}

fn main() {}
