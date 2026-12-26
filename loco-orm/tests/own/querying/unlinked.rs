//! `collection.delete(record)` runs the remove callbacks for the record it is given, a member or not, as Rails'
//! `remove_records` does; only what links it to the owner is written.
use std::cell::RefCell;

use loco_orm::{Member, Owner};

use super::*;

thread_local! {
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn note(when: &str, tag: &Member<'_, Tag>) -> Result<()> {
    let Member::Stored(tag) = tag else {
        panic!("a new record")
    };
    SEEN.with_borrow_mut(|seen| seen.push(format!("{when} {}", tag.name)));
    Ok(())
}

fn before(_owner: Owner<'_, Page>, tag: Member<'_, Tag>) -> Result<()> {
    note("before", &tag)
}

fn after(_owner: Owner<'_, Page>, tag: Member<'_, Tag>) -> Result<()> {
    note("after", &tag)
}

#[model(table_name = "own_ul_pages")]
#[has_many(links: Link, foreign_key = page_id)]
#[has_many(tags: Tag, through = links, source = tag, before_remove = before, after_remove = after)]
#[has_many(plain_tags: Tag, through = links, source = tag, scope = |q: Query<Tag>| q.filter(Tag::name.ne("kept")))]
#[has_many(own_tags: Tag, foreign_key = page_id, before_remove = before, after_remove = after)]
#[has_many(cut_tags: Tag, foreign_key = page_id, dependent = delete_all, before_remove = before, after_remove = after)]
pub struct Page {
    pub id: Id<Page>,
}

#[model(table_name = "own_ul_links")]
#[belongs_to(page: Page)]
#[belongs_to(tag: Tag)]
pub struct Link {
    pub id: Id<Link>,
    pub page_id: Id<Page>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "own_ul_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub page_id: Option<Id<Page>>,
    pub name: String,
}

#[tokio::test]
async fn delete_runs_the_remove_callbacks_of_a_record_that_is_no_member() {
    for options in targets("own_qb_unlinked").await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE own_ul_pages (id bigint PRIMARY KEY)",
            "CREATE TABLE own_ul_links (id bigint PRIMARY KEY, page_id bigint NOT NULL, tag_id bigint NOT NULL)",
            "CREATE TABLE own_ul_tags (id bigint PRIMARY KEY, page_id bigint, name text NOT NULL)",
            "INSERT INTO own_ul_pages VALUES (1)",
            "INSERT INTO own_ul_tags VALUES (1, 1, 'in'), (2, NULL, 'out'), (3, 1, 'too')",
            "INSERT INTO own_ul_links VALUES (1, 1, 1)",
        ] {
            run(&db, sql).await;
        }
        let page = Page::find(1).on(&db).await.unwrap();
        let tags = Tag::query()
            .order(Tag::id.asc())
            .all()
            .on(&db)
            .await
            .unwrap();
        let (inside, outside) = (&tags[0], &tags[1]);
        let seen = || SEEN.with_borrow_mut(std::mem::take);

        assert_eq!(
            page.assoc(Page::tags)
                .delete(outside)
                .on(&db)
                .await
                .unwrap(),
            0
        );
        assert_eq!(seen(), ["before out", "after out"]);
        assert_eq!(
            page.assoc(Page::tags).delete(inside).on(&db).await.unwrap(),
            1
        );
        assert_eq!(seen(), ["before in", "after in"]);

        assert_eq!(
            page.assoc(Page::own_tags)
                .delete(outside)
                .on(&db)
                .await
                .unwrap(),
            0
        );
        assert_eq!(seen(), ["before out", "after out"]);
        assert_eq!(
            page.assoc(Page::own_tags)
                .delete(inside)
                .on(&db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(seen(), ["before in", "after in"]);
        assert_eq!(Tag::find(1).on(&db).await.unwrap().page_id, None);

        let cut = page.assoc(Page::cut_tags);
        assert_eq!(cut.delete_many(&tags[1..]).on(&db).await.unwrap(), 1);
        assert_eq!(
            seen(),
            ["before out", "before too", "after out", "after too"]
        );
        assert_eq!(Tag::query().count().on(&db).await.unwrap(), 2);
        db.close().await;
    }
}

/// Rails' `destroy_all` of a `has_many through`: `destroy(load_target)`.
#[tokio::test]
async fn destroy_all_of_a_through_destroys_the_join_rows() {
    for options in targets("own_qb_unlinked_all").await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE own_ul_pages (id bigint PRIMARY KEY)",
            "CREATE TABLE own_ul_links (id bigint PRIMARY KEY, page_id bigint NOT NULL, tag_id bigint NOT NULL)",
            "CREATE TABLE own_ul_tags (id bigint PRIMARY KEY, page_id bigint, name text NOT NULL)",
            "INSERT INTO own_ul_pages VALUES (1), (2)",
            "INSERT INTO own_ul_tags VALUES (1, NULL, 'a'), (2, NULL, 'b'), (3, NULL, 'kept')",
            "INSERT INTO own_ul_links VALUES (1, 1, 1), (2, 1, 2), (3, 2, 1), (4, 2, 3)",
        ] {
            run(&db, sql).await;
        }
        let seen = || SEEN.with_borrow_mut(std::mem::take);
        let links = async || Link::query().count().on(&db).await.unwrap();

        let page = Page::find(1).on(&db).await.unwrap();
        let tags = page.assoc(Page::tags);
        assert_eq!(tags.destroy_all().on(&db).await.unwrap(), 2);
        let mut calls = seen();
        assert!(calls[..2].iter().all(|call| call.starts_with("before")));
        calls.sort();
        assert_eq!(calls, ["after a", "after b", "before a", "before b"]);
        assert_eq!(links().await, 2);
        assert_eq!(tags.destroy_all().on(&db).await.unwrap(), 0);

        // The join row of a tag outside the scope stays.
        let other = Page::find(2).on(&db).await.unwrap();
        let plain = other.assoc(Page::plain_tags);
        assert_eq!(plain.destroy_all().on(&db).await.unwrap(), 1);
        assert_eq!(links().await, 1);
        assert_eq!(Tag::query().count().on(&db).await.unwrap(), 3);
        db.close().await;
    }
}
