//! Rails: encrypting a custom class raises ForbiddenClass. Here `encrypt` takes `&[u8]`.
use loco_orm::crypto::{ContentEncryptor, Key, TextEncryptor};

struct Custom;

fn main() {
    let enc = ContentEncryptor::<loco_orm::crypto::Zlib>::new(false);
    let key = Key::new(vec![0; 32]);
    let _ = enc.encrypt(&Custom, &key, false);
}
