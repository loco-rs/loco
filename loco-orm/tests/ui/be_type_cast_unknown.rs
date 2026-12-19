use loco_orm::error::Dialect;
use loco_orm::raw::quoting::type_cast;

// Rails `type_cast(Object.new)` raises TypeError; the argument is a `Bind`, so an arbitrary
// value does not compile.
struct Unknown;

fn main() {
    let _ = type_cast(Unknown, Dialect::Sqlite);
}
