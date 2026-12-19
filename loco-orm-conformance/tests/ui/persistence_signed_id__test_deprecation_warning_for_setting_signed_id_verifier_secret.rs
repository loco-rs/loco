// signed_id_test.rb:178 `ActiveRecord::Base.signed_id_verifier_secret = "new secret"` is a deprecated setter
// that warns. The secret is the root of `MessageVerifiers::new(root)`; there is no deprecated secret setter.
// probe-expects: E0599

use loco_orm::MessageVerifiers;

fn main() {
    let _ = MessageVerifiers::none().signed_id_verifier_secret("new secret");
}
