//! Blocks that choose what runs in each direction (§10.2): `reversible`, `up_only`
//! and `revert_migration`. Each block is recorded on inner `Schema`s and becomes one
//! `Op` whose steps are the up block's and whose inverse steps are the down block's,
//! so `revert` and a nested `revert` swap them like any other operation.

use super::recorded::RecordedOp;
use super::schema::{Op, Schema};
use super::Change;

/// The two blocks of `Schema::reversible`.
#[derive(Debug, Default)]
pub struct Reversible {
    up: Schema,
    down: Schema,
}

impl Reversible {
    /// What runs when the migration goes up (or when a reverted block goes down).
    pub fn up(&mut self, f: impl FnOnce(&mut Schema)) {
        f(&mut self.up);
    }

    /// What runs when the migration goes down (or when a reverted block goes up).
    pub fn down(&mut self, f: impl FnOnce(&mut Schema)) {
        f(&mut self.down);
    }
}

fn recorded(ops: &[Op]) -> Vec<RecordedOp> {
    ops.iter().map(|op| op.recorded.clone()).collect()
}

/// `(<up descriptions>)`: the target of a block's description.
fn target(ops: &[Op]) -> String {
    let parts: Vec<String> = ops.iter().map(Op::description).collect();
    format!("({})", parts.join("; "))
}

impl Schema {
    /// One `Op` that runs `up` going up and `down` going down. An operation with no inverse in `up`
    /// makes the block fail going up, one in `down` going down, as it would on its own. `None`
    /// (with an error) for a dialect-only operation inside: a block's steps run on every dialect.
    fn block(
        &mut self,
        (forward, backward): (RecordedOp, RecordedOp),
        up: &[Op],
        down: &[Op],
    ) -> Option<Op> {
        if up.iter().chain(down).any(|op| op.only.is_some()) {
            self.error(format!(
                "{}: `on(dialect, ..)` inside the block; put the block inside `on` instead",
                forward.verb()
            ));
            return None;
        }
        if let Some(bad) = up.iter().find(|op| op.irreversible) {
            return Some(Op {
                steps: Vec::new(),
                inverse: None,
                data: Vec::new(),
                ..bad.clone()
            });
        }
        let inverse = (!down.iter().any(|op| op.irreversible)).then(|| {
            (
                backward,
                down.iter().flat_map(|op| op.steps.clone()).collect(),
            )
        });
        Some(Op {
            recorded: forward,
            target: target(up),
            steps: up.iter().flat_map(|op| op.steps.clone()).collect(),
            inverse,
            irreversible: false,
            long_names: false,
            only: None,
            data: up
                .iter()
                .chain(down)
                .flat_map(|op| op.data.clone())
                .collect(),
        })
    }

    /// Rails' `reversible do |dir| dir.up { .. }; dir.down { .. } end`: operations
    /// that run in one direction only, recorded as one operation. Use it for a step
    /// with no automatic inverse, such as an `execute` of data SQL:
    ///
    /// ```
    /// # use loco_orm::migrate::prelude::*; fn run(s: &mut Schema) {
    /// s.reversible(|dir| {
    ///     dir.up(|s| s.execute("UPDATE posts SET state = 'draft'"));
    ///     dir.down(|s| s.execute("UPDATE posts SET state = NULL"));
    /// });
    /// # }
    /// ```
    pub fn reversible(&mut self, f: impl FnOnce(&mut Reversible)) {
        let mut dir = Reversible::default();
        f(&mut dir);
        let up = self.absorb(&dir.up);
        let down = self.absorb(&dir.down);
        let (up_rec, down_rec) = (recorded(&up), recorded(&down));
        let pair = (
            RecordedOp::Reversible {
                up: up_rec.clone(),
                down: down_rec.clone(),
            },
            RecordedOp::Reversible {
                up: down_rec,
                down: up_rec,
            },
        );
        if let Some(op) = self.block(pair, &up, &down) {
            self.push(op);
        }
    }

    /// Rails' `transaction { .. }` inside `change`: the operations are recorded in order, and
    /// reverted they are inverted in reverse order like any others. `Migration[6.1]` and older do
    /// not invert the block: going down it replays the same operations (`invert_transaction`
    /// returns the block as it is), so an `execute` inside it does not make the migration irreversible.
    pub fn transaction(&mut self, f: impl FnOnce(&mut Self)) {
        let mut inner = Self::with_probe(self.probe.clone());
        inner.compat = self.compat;
        f(&mut inner);
        for mut op in self.absorb(&inner) {
            if self.compat <= super::Compat::V6_1 {
                op.irreversible = false;
                op.inverse = Some((op.recorded.clone(), op.steps.clone()));
            }
            self.push(op);
        }
    }

    /// Rails' `up_only { .. }`: operations that run going up and are skipped going
    /// down (a backfill of a column the same migration adds).
    pub fn up_only(&mut self, f: impl FnOnce(&mut Self)) {
        let mut inner = Self::with_probe(self.probe.clone());
        inner.compat = self.compat;
        f(&mut inner);
        let up = self.absorb(&inner);
        let up_rec = recorded(&up);
        let pair = (
            RecordedOp::UpOnlyBlock(up_rec.clone()),
            RecordedOp::Reversible {
                up: Vec::new(),
                down: up_rec,
            },
        );
        if let Some(op) = self.block(pair, &up, &[]) {
            self.push(op);
        }
    }

    /// Rails' `revert SomeMigration`: record `migration`'s `down` here. Reverted, it
    /// runs `migration`'s `up`. A `change` migration's `down` is its operations
    /// inverted, and they are recorded one by one, as in `revert`; a migration whose
    /// `down` has an operation with no inverse (a hand-written `down` such as
    /// `drop_table(name)`) is recorded as one `Reversible` of its `down` and `up`.
    pub fn revert_migration<M: Change + ?Sized>(&mut self, migration: &M) {
        let mut inner = Self::with_probe(self.probe.clone());
        inner.compat = migration.compat();
        migration.down(&mut inner);
        let down = self.absorb(&inner);
        if down
            .iter()
            .all(|op| !op.irreversible && op.inverse.is_some())
        {
            for op in down {
                self.push(op);
            }
            return;
        }
        let mut inner = Self::with_probe(self.probe.clone());
        inner.compat = migration.compat();
        migration.up(&mut inner);
        let up = self.absorb(&inner);
        let (up_rec, down_rec) = (recorded(&up), recorded(&down));
        let pair = (
            RecordedOp::Reversible {
                up: down_rec.clone(),
                down: up_rec.clone(),
            },
            RecordedOp::Reversible {
                up: up_rec,
                down: down_rec,
            },
        );
        if let Some(op) = self.block(pair, &down, &up) {
            self.push(op);
        }
    }
}
