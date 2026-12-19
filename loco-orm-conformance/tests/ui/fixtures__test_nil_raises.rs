// fixtures_test.rb:402 `topics(nil)` and `topics([nil])` raise. A fixture accessor takes the label of
// a fixture row (`&str`): `None` is not one.

fn topics(_label: &str) {}

fn main() {
    topics(None::<&str>);
}
// probe-expects: E0308
