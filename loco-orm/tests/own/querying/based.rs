//! A subtype below an abstract class is its own base class (Rails `SubAbstractStiPost < AbstractStiPost < Post`).
use loco_orm::{MessageVerifier, MessageVerifiers};

use super::*;

#[db_enum(text)]
pub enum BasedKind {
    Plain,
    Apart,
}

#[model(table_name = "own_based", sti(column = kind))]
#[has_many(tags: BasedTag, as = subject)]
pub struct Based {
    pub id: Id<Based>,
    pub kind: Option<BasedKind>,
}

#[model(table_name = "own_based", sti(column = kind, kinds = [BasedKind::Plain], within = [Based]))]
#[has_many(tags: BasedTag, as = subject)]
pub struct Plain {
    pub id: Id<Plain>,
    pub kind: BasedKind,
}

#[model(table_name = "own_based", sti(column = kind, kinds = [BasedKind::Apart], within = [Based], base = Self))]
#[has_many(tags: BasedTag, as = subject)]
pub struct Apart {
    pub id: Id<Apart>,
    pub kind: BasedKind,
}

#[model(table_name = "own_based_tags")]
pub struct BasedTag {
    pub id: Id<BasedTag>,
    #[polymorphic(Based, Apart)]
    pub subject: BasedSubject,
}

#[tokio::test]
async fn a_subtype_may_be_its_own_base_class() {
    assert_eq!(
        (Plain::base_class_name(), Plain::base_class()),
        ("Based", false)
    );
    assert_eq!(
        (Apart::base_class_name(), Apart::base_class()),
        ("Apart", true)
    );
    assert!(!Apart::descends_from_base());

    for options in targets("own_qb_based").await {
        let own = MessageVerifier::new("of the family").unwrap();
        let verifiers = MessageVerifiers::new("secret").unwrap();
        let options = options.message_verifiers(verifiers.for_model::<Based>(own));
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE own_based (id bigint PRIMARY KEY, kind text)",
            "CREATE TABLE own_based_tags (id bigint PRIMARY KEY, subject_type text NOT NULL, subject_id bigint NOT NULL)",
            "INSERT INTO own_based VALUES (1, 'plain'), (2, 'apart')",
            "INSERT INTO own_based_tags VALUES (1, 'Based', 1), (2, 'Based', 2), (3, 'Apart', 2)",
        ] {
            run(&db, sql).await;
        }
        let plain = Plain::find(1).on(&db).await.unwrap();
        let apart = Apart::find(2).on(&db).await.unwrap();
        // A polymorphic reference stores the name of the base class.
        let tags = plain.related(Plain::tags).ids().on(&db).await.unwrap();
        assert_eq!(tags, [Id::new(1)]);
        let tags = apart.related(Apart::tags).ids().on(&db).await.unwrap();
        assert_eq!(tags, [Id::new(3)]);

        // A signed id is for the base class: the family and its subtypes read each other's.
        let (of_plain, of_first) = db
            .scope(async {
                let first = Based::find(1).on(&db).await.unwrap();
                (plain.signed_id().unwrap(), first.signed_id().unwrap())
            })
            .await;
        let found = Based::find_signed(&of_plain).on(&db).await.unwrap();
        assert_eq!(found.map(|row| row.id), Some(Id::new(1)));
        let found = Plain::find_signed(&of_first).on(&db).await.unwrap();
        assert_eq!(found, Some(plain));
        // A model that is its own base class takes only its own.
        let based = Based::find(2).on(&db).await.unwrap();
        let read = async |token: &str| Apart::find_signed(token).on(&db).await.unwrap();
        let (of_apart, of_based) = db
            .scope(async { (apart.signed_id().unwrap(), based.signed_id().unwrap()) })
            .await;
        assert_eq!(read(&of_apart).await, Some(apart));
        assert_eq!(read(&of_based).await, None);
        // Other verifiers read none of the old ids, on every handle.
        let handle = db.clone();
        db.set_message_verifiers(MessageVerifiers::new("another").unwrap());
        assert_eq!(
            Apart::find_signed(&of_apart).on(&handle).await.unwrap(),
            None
        );
        db.close().await;
    }
}
