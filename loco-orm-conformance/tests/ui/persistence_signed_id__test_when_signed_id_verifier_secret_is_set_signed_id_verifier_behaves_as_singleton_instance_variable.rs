// signed_id_test.rb:231 sets the deprecated `signed_id_verifier_secret` on a model class and reads the
// verifier back from `ActiveRecord::Base` and a subclass. The verifier is a value of `MessageVerifiers`; a
// secret setter on a model class does not exist.
// probe-expects: E0599

use loco_orm::MessageVerifiers;

fn main() {
    let _ = MessageVerifiers::none().signed_id_verifier_secret("secret");
}
