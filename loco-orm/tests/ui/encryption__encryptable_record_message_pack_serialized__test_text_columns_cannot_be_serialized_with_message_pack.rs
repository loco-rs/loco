//! Rails: a text column with a MessagePack serializer raises Encoding. Here a `BinaryScheme`
//! is not a `Scheme`, so `Encrypted<_>` (text) cannot carry it.
use loco_orm::encryption::Encrypted;
use loco_orm::msgpack::BinaryScheme;

fn takes<S: BinaryScheme>() -> Encrypted<S> {
    Encrypted::new("x")
}

fn main() {}
