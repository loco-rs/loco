// encryptable_record_message_pack_serialized_test.rb:26 `encrypts :name, message_serializer: MessagePackMessageSerializer.new`
// on a text column raises `Errors::Encoding` when a record is created. MessagePack output is binary, and only a binary
// column holds it: a text attribute is `Encrypted<S>` (a JSON message), the binary one `EncryptedBinary<S>`, and the
// two are different types, so a MessagePack value cannot be given to a text column.

use loco_orm::msgpack::{BinaryScheme, EncryptedBinary};
use loco_orm::prelude::*;
use loco_orm::{Encrypted, Encryptor, Scheme};

pub struct Text;
impl Scheme for Text {
    fn encryptor() -> &'static Encryptor {
        unimplemented!()
    }
}

pub struct Binary;
impl BinaryScheme for Binary {
    fn encryptor() -> &'static Encryptor {
        unimplemented!()
    }
}

#[model(table_name = "encrypted_books")]
pub struct EncryptedBook {
    pub id: Id<EncryptedBook>,
    pub name: Encrypted<Text>,
}

fn main() {
    let _ = EncryptedBook::new().set(EncryptedBook::name, EncryptedBinary::<Binary>::new(b"Dune".to_vec()));
}
