//! Rows of `relations_test.rb` and `relation_scoping_test.rb` about a record or a scope that is not there (D5102).
use loco_orm::OrNew;
use loco_orm_conformance::ar::assoc::ah::AhSpecialComment;
use loco_orm_conformance::ar::assoc::t3::Comment;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// `BrokenCar`, with the `wheels` of `Car`.
#[model(table_name = "cars", callbacks)]
#[has_many(wheels: Wheel, foreign_key = wheelable_id)]
pub struct BrokenCar {
    pub id: Id<BrokenCar>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

impl Callbacks for BrokenCar {
    /// `after_save { raise ActiveRecord::Rollback }`.
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        Err(Error::RolledBack)
    }
}

#[model(table_name = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    pub size: Option<i32>,
    pub wheelable_id: Option<Id<BrokenCar>>,
}

#[tokio::test]
async fn relations__test_create_or_find_by_on_a_collections_rollbacks_a_transaction_when_owner_is_not_persisted(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `car = BrokenCar.create(name: "Civic")` answers the car, which was not stored.
    let car = BrokenCar::new().set(BrokenCar::name, "Civic");
    let created = car.clone().create().on(&tx).await;
    let stored = BrokenCar::query().exists().on(&tx).await.unwrap();
    check("L1635", &(created.is_err() && !stored));
    let wheel = car
        .related(BrokenCar::wheels)
        .create_or_find_by(Wheel::size.eq(1500), Wheel::new().set(Wheel::size, 1500))
        .on(&tx)
        .await;
    check_err("L1637", &wheel);
}

/// The statement `query` sends.
fn sql<M: Model>(query: &Query<M>, cx: &Cx) -> String {
    query.to_sql(cx.db().dialect()).unwrap()
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_is_correctly_restored() {
    let cx = Cx::new(&["comments"]).await;
    let before = (
        sql(&Comment::query(), &cx),
        sql(&AhSpecialComment::query(), &cx),
    );
    {
        // `Comment.unscoped { SpecialComment.unscoped.created }`
        let outer = Comment::query().scoping();
        let _ = outer.unscoped();
        let inner = AhSpecialComment::query().limit(1).scoping();
        let _ = inner.unscoped();
    }
    // `assert_nil Comment.current_scope`: a query of the model carries nothing of a block that ended.
    check_held(
        "L320",
        &["assert_nil"],
        sql(&Comment::query(), &cx) == before.0,
    );
    check_held(
        "L321",
        &["assert_nil"],
        sql(&AhSpecialComment::query(), &cx) == before.1,
    );
}
