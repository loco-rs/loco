// connection_management_test.rb:127 the middleware does not mutate the response array it was given.
// A `ConnectionManagement` is a Rack middleware wrapping an app's response body; loco-orm is not an HTTP stack and has no Rack body protocol (`each`, `close`, a proxy that responds like its body).

fn probe() {
    let _ = loco_orm::rack::ConnectionManagement::new();
}

fn main() {}
// probe-expects: E0433
