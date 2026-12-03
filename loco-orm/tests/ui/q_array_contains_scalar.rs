include!("support/models.rs");

#[model]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub scores: Vec<i32>,
}

#[allow(dead_code)]
fn case() {
    let _ = Tagged::scores.contains(1);
}

fn main() {}
