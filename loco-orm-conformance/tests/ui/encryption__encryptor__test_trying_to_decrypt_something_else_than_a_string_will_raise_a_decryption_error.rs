// encryptor_test.rb:15 `encryptor.decrypt(:it_can_only_decrypt_strings)` raises Decryption: only a string
// can be decrypted. `decrypt` takes `&str`.

use loco_orm::crypto::{ContentEncryptor, TextEncryptor, Zlib};

fn main() {
    let encryptor = ContentEncryptor::<Zlib>::new(true);
    let _ = encryptor.decrypt(5_u32, &[]);
}
