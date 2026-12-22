//! D1971: declarations imply columns (Rails style). `belongs_to` adds its key, `timestamps`
//! adds the managed pair, a `has_many` `counter_cache` adds its count column.
use loco_orm::prelude::*;

#[model(timestamps)]
#[has_many(chapters: Chapter, counter_cache)]
pub struct Novel {
    pub id: Id<Self>,
    pub title: String,
}

#[model]
#[belongs_to(novel: Novel)]
#[belongs_to(editor: Editor, optional)]
pub struct Chapter {
    pub id: Id<Self>,
    pub name: String,
}

/// `foreign_key = ..` names the implied field; a field written by hand is kept as written.
#[model]
#[belongs_to(story: Novel, foreign_key = novel_ref)]
#[belongs_to(reviewer: Editor, foreign_key = reviewer_ref, optional)]
#[belongs_to(owner: Editor)]
pub struct Draft {
    pub id: Id<Self>,
    pub owner_id: Id<Editor>,
}

#[model]
pub struct Editor {
    pub id: Id<Self>,
    pub name: String,
}

#[test]
fn implied_fields_exist() {
    fn takes_id(_: Id<Novel>) {}
    fn takes_opt(_: Option<Id<Editor>>) {}
    fn takes_count(_: i64) {}
    fn takes_ts(_: Timestamp) {}
    let c = |c: &Chapter, n: &Novel| {
        takes_id(c.novel_id);
        takes_opt(c.editor_id);
        takes_count(n.chapters_count);
        takes_ts(n.created_at);
        takes_ts(n.updated_at);
    };
    let _ = c;
    let d = |d: &Draft| {
        takes_id(d.novel_ref);
        takes_opt(d.reviewer_ref);
        let _: Id<Editor> = d.owner_id;
    };
    let _ = d;
}
