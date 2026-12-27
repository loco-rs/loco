// `deferrable()` takes no value: Rails' `deferrable: true` ("deferrable must be `:immediate`
// or `:deferred`") cannot be written.
use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_unique_constraint("sections", ["position"])
        .deferrable(true);
}
