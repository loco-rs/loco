// connection_pool_test.rb:1108 `Class.new(ActiveRecord::Base).establish_connection` raises `RuntimeError`.
// A base is a named value (`Base("name")`); there are no anonymous classes to refuse.

fn probe() {
    let _ = loco_orm::Base::anonymous();
}

fn main() {}
// probe-expects: E0599
