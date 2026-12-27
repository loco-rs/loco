include!("support/models.rs");

#[model]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub ratios: Vec<u16>,
}

fn main() {}
