include!("support/models.rs");

#[model]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub ratios: Vec<f32>,
}

fn main() {}
