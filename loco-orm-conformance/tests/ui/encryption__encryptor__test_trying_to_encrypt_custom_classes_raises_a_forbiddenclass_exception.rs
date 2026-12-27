// encryptor_test.rb:60 `encryptor.encrypt(Struct.new(:name).new("Jorge"))` raises ForbiddenClass:
// the encryptor encrypts text. `encrypt` takes the bytes of one.

use loco_orm::crypto::{ContentEncryptor, Key, TextEncryptor, Zlib};

struct Jorge {
    name: String,
}

fn main() {
    let encryptor = ContentEncryptor::<Zlib>::new(true);
    let _ = encryptor.encrypt(Jorge { name: "Jorge".into() }, &Key::new(vec![0; 32]), false);
}
