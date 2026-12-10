//! Rails: decrypting a non-String raises Decryption. Here `decrypt` takes `&str`.
use loco_orm::crypto::{ContentEncryptor, TextEncryptor};

fn main() {
    let enc = ContentEncryptor::<loco_orm::crypto::Zlib>::new(false);
    let _ = enc.decrypt(5_i32, &[]);
}
