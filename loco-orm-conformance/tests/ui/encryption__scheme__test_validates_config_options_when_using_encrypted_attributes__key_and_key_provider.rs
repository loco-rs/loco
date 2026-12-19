// scheme_test.rb:8 `assert_invalid_declaration key: "1234", key_provider: ..`: a scheme has one source of keys,
// `key_provider()`. There is no `key` option to combine with it.

use loco_orm::key_provider::KeyProvider;
use loco_orm::{Encryptor, Scheme};

struct Both;
impl Scheme for Both {
    fn key() -> &'static str {
        "1234"
    }
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        None
    }
    fn encryptor() -> &'static Encryptor {
        unimplemented!()
    }
}

fn main() {}
