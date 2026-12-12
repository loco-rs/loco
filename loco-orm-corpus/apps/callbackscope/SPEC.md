# Callbackscope corpus app (D1925, unit XI)
Widgets with callbacks at every point (`before_validation` plain, `on: :create`, `on: :update`, `on: [:create, :update]`; `before_save`
with `if:` / `unless:` / an array of conditions / a proc / both; `after_save`; `before_destroy` with a halt and a guarded second hook;
`after_commit` with `on:`), and parts with `after_initialize` / `after_find`. Every step prints `{"v", "log"}`: the callbacks that
ran, in order. Steps C01..C17: `find`, `where`, `pluck`/`ids`/`count`/`exists`/`sum` (no callbacks), `first`/`last`/`take`/`find_by`/`second`,
`includes` (the preloaded rows run their own find callbacks), `find_each` / `in_batches` with includes, `new` and `build`, create with and
without the filters, update with no change / a qty change / a name change, `valid?` in each context, destroy with a halt and with a
`dependent: :destroy` child (the child goes first), `save(validate: false)`, `update_columns` and `update_all`, `first_or_create` /
`first_or_initialize`, `reload`, a partial `select`, counter updates. Conditions are plain Rust inside the closures (Loco has no
`if:` option). `Gadget < Widget` inherits the parent's callbacks and skips one by name; C18 reads saved changes in after callbacks.
Run: `python3 loco-orm-corpus/scripts/corpus_diff.py callbackscope [--pg ADMIN_URL]`.
