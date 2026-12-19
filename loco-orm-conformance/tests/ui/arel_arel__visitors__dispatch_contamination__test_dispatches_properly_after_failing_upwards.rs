// dispatch_contamination_test.rb:47 a visitor still dispatches properly after a node failed to dispatch upwards.
// Arel's Ruby visitor dispatch (a per-class method cache filled while a visitor walks a node) has no counterpart: SQL is rendered by one match over the typed AST.

fn probe() {
    let _ = loco_orm::arel::Visitor::dispatch_cache();
}

fn main() {}
// probe-expects: E0433
