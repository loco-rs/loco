// inheritance_test.rb:310 `AbstractCompany.new` raises `NotImplementedError` ("AbstractCompany is an abstract
// class and cannot be instantiated."). An abstract parent maps no table and has no create shape: it is an
// `AbstractModel`, not `Instantiable`, so asking for a new one does not compile.

use loco_orm::model::{instantiate, AbstractModel};

pub struct AbstractCompany;

impl AbstractModel for AbstractCompany {
    const NAME: &'static str = "AbstractCompany";
}

fn main() {
    let _company = instantiate::<AbstractCompany>();
}
