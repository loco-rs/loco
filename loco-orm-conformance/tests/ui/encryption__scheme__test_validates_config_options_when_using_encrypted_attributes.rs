// scheme_test.rb:7 `assert_invalid_declaration deterministic: false, ignore_case: true`: an `ignore_case`
// attribute is the deterministic, downcased column and its original. A folded scheme that is not
// deterministic does not compile (the other three declarations are the probes
// `..__key_and_key_provider` and `..__compressor_and_encryptor`; `compress: false` with a compressor is
// `Encryptor::try_with_compressor`, tested in loco-orm/tests/xb_compress_config.rs).

use loco_orm::{Encryptor, IgnoreCase, Scheme};

struct Random;
impl Scheme for Random {
    fn encryptor() -> &'static Encryptor {
        unimplemented!()
    }
}

const _: () = IgnoreCase::<Random, Random>::FOLDED_DOWNCASES;

fn main() {}
