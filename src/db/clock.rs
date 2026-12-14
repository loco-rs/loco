//! `ctx.clock` as the ORM's clock.

/// `ctx.clock` as the ORM's clock, so `created_at`/`updated_at` and `db.now()` follow
/// `ctx.clock.travel(..)` in tests.
#[derive(Clone, Debug)]
pub struct OrmClock(pub crate::clock::Clock);

impl loco_orm::Clock for OrmClock {
    fn now(&self) -> loco_orm::Timestamp {
        self.0.now()
    }
}
