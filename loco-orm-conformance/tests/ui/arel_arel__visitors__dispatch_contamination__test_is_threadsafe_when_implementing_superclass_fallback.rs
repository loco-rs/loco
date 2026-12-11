// dispatch_contamination_test.rb:62 the superclass fallback of the dispatch cache is thread safe.
// Arel's Ruby visitor dispatch (a per-class method cache filled while a visitor walks a node) has no counterpart: SQL is rendered by one match over the typed AST.

fn probe() {
    let _ = loco_orm::arel::Visitor::dispatch_cache();
}

fn main() {}
// probe-expects: E0433
