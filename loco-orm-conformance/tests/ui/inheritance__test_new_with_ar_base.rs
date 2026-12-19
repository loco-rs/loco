// inheritance_test.rb:317 `ActiveRecord::Base.new` raises `NotImplementedError` ("ActiveRecord::Base is an
// abstract class and cannot be instantiated."). `loco_orm::model::Base` is the root every model descends
// from; it is not `Instantiable`, so asking for a new one does not compile.

use loco_orm::model::{instantiate, Base};

fn main() {
    let _record = instantiate::<Base>();
}
