// scheme_test.rb:10 `assert_invalid_declaration compressor: Zlib, encryptor: Encryptor.new`: a custom encryptor
// (`codec()`) replaces the key-based cipher and its compressor with it; a scheme has no compressor to declare
// next to it.

use loco_orm::{Encryptor, Scheme, TextCodec};

struct Both;
impl Scheme for Both {
    fn codec() -> Option<&'static dyn TextCodec> {
        None
    }
    fn compressor() -> bool {
        true
    }
    fn encryptor() -> &'static Encryptor {
        unimplemented!()
    }
}

fn main() {}
