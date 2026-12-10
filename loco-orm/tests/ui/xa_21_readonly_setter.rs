// Rails `attr_readonly :code` + `product.update!(code: ..)`: a readonly column has no setter on a
// changeset, so the assignment Rails refuses at run time does not compile.
use loco_orm::prelude::*;

#[model]
pub struct Product {
    pub id: Id<Product>,
    pub name: String,
    #[column(readonly)]
    pub code: String,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let product = Product::find(1, db).await.unwrap();
    let _ = product.change().code("NEW");
}

fn main() {}
// probe-expects: E0599
