include!("support/models.rs");

fn rekey_a_whole_query() {
    // `rekey` assigns one record's key; a changeset over many rows has none.
    let _ = Post::query().all_rows().change().rekey(Id::<Post>::new(1));
}

fn main() {}
// probe-expects: E0599
