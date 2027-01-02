//! Operations with `if_exists` or `if_not_exists`, and what rolls them back.
//!
//! Going up, the runner asks the database whether such an operation has something to do
//! ([`Catalog::told`]) and records the answer with the migration ([`lines`]). Every later replay
//! of the migration reads the record, so the way back undoes what was done and nothing else.
//! Without a record the replay decides, where it can describe the table.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;

use super::Catalog;
use crate::ast::ddl::{DdlOp, TableDef};
use crate::error::Dialect;
use crate::migrate::live::Live;
use crate::migrate::schema::Op;
use crate::migrate::RecordedOp;

/// What a conditional operation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Ran,
    Skipped,
    /// Nothing was recorded, and the replay cannot tell.
    Unknown,
}

/// What a migration recorded, by object, in order: whether the operation ran.
pub(in crate::migrate) type Recorded = BTreeMap<String, VecDeque<bool>>;

/// The object a conditional operation is about.
pub(super) struct Conditional {
    pub object: String,
    /// The inverse of a conditional operation, which has to know what that one did.
    pub undo: bool,
}

/// `None` for an operation that is neither conditional nor the inverse of one.
pub(super) fn conditional(op: &DdlOp) -> Option<Conditional> {
    let (object, skip, undo) = match op {
        DdlOp::AddIndex(i) | DdlOp::RemoveIndex(i) => {
            (format!("index {}.{}", i.table, i.name), i.if_exists, i.undo)
        }
        DdlOp::AddForeignKey(f) | DdlOp::RemoveForeignKey(f) => (
            format!("foreign key {}.{}", f.table, f.name),
            f.if_exists,
            f.undo,
        ),
        DdlOp::AddCheck { table, check } | DdlOp::RemoveCheck { table, check } => (
            format!("check {table}.{}", check.name),
            check.if_exists,
            check.undo,
        ),
        DdlOp::CreateTable { def, cond, .. } => {
            (format!("table {}", def.name), cond.skip, cond.undo)
        }
        DdlOp::DropTable { name, cond } => (format!("table {name}"), cond.skip, cond.undo),
        DdlOp::AddColumn {
            table,
            column,
            cond,
        } => (
            format!("column {table}.{}", column.name),
            cond.skip,
            cond.undo,
        ),
        DdlOp::RemoveColumn { table, name, cond } => {
            (format!("column {table}.{name}"), cond.skip, cond.undo)
        }
        DdlOp::CreateSchema {
            name,
            if_not_exists: skip,
            undo,
            ..
        }
        | DdlOp::DropSchema {
            name,
            if_exists: skip,
            undo,
        } => (format!("schema {name}"), *skip, *undo),
        // These two are made only when they are not there, as in Rails.
        DdlOp::CreateEnum { name, undo, .. } => (format!("enum {name}"), true, *undo),
        DdlOp::EnableExtension { name, undo } | DdlOp::DisableExtension { name, undo, .. } => {
            (format!("extension {name}"), true, *undo)
        }
        DdlOp::DropEnum {
            name,
            if_exists,
            undo,
        } => (format!("enum {name}"), *if_exists, *undo),
        _ => return None,
    };
    (skip || undo).then_some(Conditional { object, undo })
}

/// Whether `step` undoes a conditional operation.
pub(in crate::migrate) fn undoes(step: &DdlOp) -> bool {
    conditional(step).is_some_and(|c| c.undo)
}

/// The steps of `op` that the database is asked about. The drop `create_table` with `force`
/// begins with is part of the create.
pub(in crate::migrate) fn asked(op: &Op) -> impl Iterator<Item = &DdlOp> {
    op.steps.iter().filter(|step| is_asked(op, step))
}

pub(in crate::migrate) fn is_asked(op: &Op, step: &DdlOp) -> bool {
    conditional(step).is_some_and(|c| !c.undo)
        && !(matches!(step, DdlOp::DropTable { .. })
            && matches!(op.recorded, RecordedOp::CreateTable(_)))
}

/// What a question of the migration's body (`column_exists`) begins with, where an object would be.
pub(in crate::migrate) const QUESTION: &str = "whether ";

/// What the ledger keeps of `outcomes`: a line for each, `ran` or `skipped` and the object, or
/// `yes` or `no` and the question.
pub(in crate::migrate) fn lines(outcomes: &[(String, bool)]) -> String {
    let mut out = String::new();
    for (object, ran) in outcomes {
        let object = object.replace('\\', "\\\\").replace('\n', "\\n");
        let word = match (object.starts_with(QUESTION), *ran) {
            (false, true) => "ran",
            (false, false) => "skipped",
            (true, true) => "yes",
            (true, false) => "no",
        };
        let _ = writeln!(out, "{word} {object}");
    }
    out
}

/// The questions in [`lines`], with their answers.
pub(in crate::migrate) fn told(lines: &str) -> Recorded {
    let mut all = parsed(lines);
    all.retain(|question, _| question.starts_with(QUESTION));
    all
}

/// [`lines`], read back. A line of another form is left out.
pub(in crate::migrate) fn parsed(lines: &str) -> Recorded {
    let mut out = Recorded::new();
    for line in lines.lines() {
        let (ran, object) = match line.split_once(' ') {
            Some(("ran" | "yes", object)) => (true, object),
            Some(("skipped" | "no", object)) => (false, object),
            _ => continue,
        };
        let mut name = String::with_capacity(object.len());
        let mut chars = object.chars();
        while let Some(c) = chars.next() {
            name.push(match c {
                '\\' => match chars.next() {
                    Some('n') => '\n',
                    Some(c) => c,
                    None => break,
                },
                c => c,
            });
        }
        out.entry(name).or_default().push_back(ran);
    }
    out
}

/// Whether `op`, on a table the database has as `live` (`None`: it has no such table), has
/// something to do.
pub(in crate::migrate) fn acts_on(op: &DdlOp, live: Option<Live>, dialect: Dialect) -> bool {
    let same =
        |a: &str, b: &str| a == b || (dialect == Dialect::Sqlite && a.eq_ignore_ascii_case(b));
    let Some(live) = live else {
        // Nothing to remove. An addition, or a column, is the database's error to give.
        return !matches!(
            op,
            DdlOp::RemoveIndex(_) | DdlOp::RemoveForeignKey(_) | DdlOp::RemoveCheck { .. }
        );
    };
    let has = |def: &TableDef, name: &str| def.columns.iter().any(|c| same(&c.name, name));
    match op {
        DdlOp::AddColumn { column, .. } => !has(&live.def, &column.name),
        DdlOp::RemoveColumn { name, .. } => has(&live.def, name),
        _ => {
            let mut catalog = Catalog::default();
            catalog.adopt(live);
            catalog.acts(op).unwrap_or(true)
        }
    }
}

impl Catalog {
    /// Whether the conditional `op` has something to do, as far as the migrations say; `None`
    /// when they cannot.
    fn acts(&self, op: &DdlOp) -> Option<bool> {
        let table = match op {
            DdlOp::CreateTable { def, .. } => {
                return self
                    .tables
                    .get(&def.name)
                    .filter(|t| !t.tainted)
                    .map(|_| false);
            }
            DdlOp::DropTable { name, .. } => {
                return self.tables.get(name).filter(|t| !t.tainted).map(|_| true);
            }
            DdlOp::CreateEnum { name, .. } => return Some(!self.enums.contains_key(name)),
            DdlOp::DropEnum { name, .. } => return self.enums.get(name).map(|_| true),
            DdlOp::AddIndex(i) | DdlOp::RemoveIndex(i) => &i.table,
            DdlOp::AddForeignKey(f) | DdlOp::RemoveForeignKey(f) => &f.table,
            DdlOp::AddCheck { table, .. }
            | DdlOp::RemoveCheck { table, .. }
            | DdlOp::AddColumn { table, .. }
            | DdlOp::RemoveColumn { table, .. } => table,
            _ => return None,
        };
        self.replayed(table)?;
        Some(!matches!(self.checked(op), Ok(None)))
    }

    /// The database, or the record, says whether `op` has something to do. Where the migrations
    /// say otherwise, something else changed the object: the table is then read from the database.
    fn believe(&mut self, op: &DdlOp, acts: bool) {
        if self.acts(op) == Some(acts) {
            return;
        }
        match op {
            DdlOp::CreateTable {
                def: TableDef { name, .. },
                ..
            }
            | DdlOp::DropTable { name, .. } => {
                self.tables.remove(name);
            }
            DdlOp::CreateEnum { name, .. } | DdlOp::DropEnum { name, .. } => {
                self.enums.remove(name);
            }
            DdlOp::AddIndex(i) | DdlOp::RemoveIndex(i) => self.taint(&i.table),
            DdlOp::AddForeignKey(f) | DdlOp::RemoveForeignKey(f) => self.taint(&f.table),
            DdlOp::AddCheck { table, .. }
            | DdlOp::RemoveCheck { table, .. }
            | DdlOp::AddColumn { table, .. }
            | DdlOp::RemoveColumn { table, .. } => self.taint(table),
            _ => {}
        }
    }

    fn taint(&mut self, table: &str) {
        if let Some(table) = self.tables.get_mut(table) {
            table.tainted = true;
        }
    }

    /// What the database answered for `op`, which is planned next.
    pub(in crate::migrate) fn told(&mut self, op: &DdlOp, acts: bool) {
        self.believe(op, acts);
        if let Some(c) = conditional(op) {
            self.facts.insert(c.object, acts);
        }
    }

    /// What the next migration to replay recorded when it ran; `None` when it recorded nothing.
    pub(in crate::migrate) fn read_record(&mut self, lines: Option<&str>) {
        self.recorded = lines.map(parsed).unwrap_or_default();
    }

    /// The outcomes `other` replayed: what an operation of it is rolled back by.
    pub(in crate::migrate) fn outcomes_of(&mut self, other: Self) {
        self.outcomes = other.outcomes;
    }

    /// No database is there to ask: what cannot be known is planned as if it was done, and noted.
    pub(in crate::migrate) const fn offline(&mut self) {
        self.offline = true;
    }

    fn next_recorded(&mut self, object: &str) -> Option<bool> {
        self.recorded.get_mut(object).and_then(VecDeque::pop_front)
    }

    fn push(&mut self, object: String, outcome: Outcome) {
        self.outcomes.entry(object).or_default().push(outcome);
    }

    /// The outcome of the operation that `object`'s undo step reverses. One that is not known to
    /// the migrations is undone as asked.
    fn pop(&mut self, object: &str) -> Outcome {
        self.outcomes
            .get_mut(object)
            .and_then(Vec::pop)
            .unwrap_or(Outcome::Ran)
    }

    /// The outcome the undo step `op` goes by. As in Rails, undoing a `drop_enum` makes the type,
    /// also when there was none to drop.
    fn undone(&mut self, object: &str, op: &DdlOp) -> Outcome {
        let outcome = self.pop(object);
        if matches!(op, DdlOp::CreateEnum { .. }) {
            Outcome::Ran
        } else {
            outcome
        }
    }

    /// Replay one step of `op`, of a migration that ran.
    pub(in crate::migrate) fn replay(&mut self, op: &Op, step: &DdlOp, dialect: Dialect) {
        let undo = conditional(step).is_some_and(|c| c.undo);
        if !(undo || is_asked(op, step)) || self.had_effect(step) {
            self.apply_for(step, dialect);
        }
    }

    /// The effect of a step that an operation of a `down` reverses: a step of the migration's
    /// `up`, or, in a `down` written by hand, one that puts back what the `down` is to remove.
    pub(in crate::migrate) fn replay_inverse(&mut self, step: &DdlOp, dialect: Dialect) {
        if conditional(step).is_some_and(|c| c.undo) || self.had_effect(step) {
            self.apply_for(step, dialect);
        }
    }

    /// `step` of `op` is left out on this connection: the object, when that is to be recorded.
    pub(in crate::migrate) fn not_run(&mut self, op: &Op, step: &DdlOp) -> Option<String> {
        let c = conditional(step)?;
        if c.undo {
            self.pop(&c.object);
            return None;
        }
        is_asked(op, step).then(|| {
            self.push(c.object.clone(), Outcome::Skipped);
            c.object
        })
    }

    fn had_effect(&mut self, op: &DdlOp) -> bool {
        let Some(c) = conditional(op) else {
            return true;
        };
        if c.undo {
            return self.undone(&c.object, op) == Outcome::Ran;
        }
        let outcome = match self.next_recorded(&c.object) {
            Some(acted) => {
                self.believe(op, acted);
                if acted {
                    Outcome::Ran
                } else {
                    Outcome::Skipped
                }
            }
            None => match self.acts(op) {
                Some(true) => Outcome::Ran,
                Some(false) => Outcome::Skipped,
                // Rails has no condition on an extension.
                None if matches!(
                    op,
                    DdlOp::EnableExtension { .. } | DdlOp::DisableExtension { .. }
                ) =>
                {
                    Outcome::Ran
                }
                None => Outcome::Unknown,
            },
        };
        self.push(c.object, outcome);
        outcome != Outcome::Skipped
    }

    /// Decide `op`, which runs now. `asked` is whether it is a step of its own ([`is_asked`]).
    pub(in crate::migrate) fn decide(&mut self, op: &DdlOp, asked: bool) -> Decided {
        let Some(c) = conditional(op) else {
            return Decided::Run;
        };
        if c.undo {
            return match self.undone(&c.object, op) {
                Outcome::Ran => Decided::Run,
                Outcome::Skipped => Decided::Skip,
                Outcome::Unknown if self.offline => Decided::Unsure(c.object),
                Outcome::Unknown => Decided::Leave(c.object),
            };
        }
        if !asked {
            return Decided::Run;
        }
        let known = match self.facts.remove(&c.object) {
            Some(acts) => Some(acts),
            None => match self.next_recorded(&c.object) {
                Some(acted) => {
                    self.believe(op, acted);
                    Some(acted)
                }
                None => self.acts(op),
            },
        };
        let acts = known.unwrap_or(true);
        self.push(
            c.object.clone(),
            if acts { Outcome::Ran } else { Outcome::Skipped },
        );
        match known {
            None if self.offline => Decided::Unsure(c.object),
            _ => Decided::Recorded(c.object, acts),
        }
    }

    /// Whether `op` is known to do nothing, so that its table does not have to be read.
    pub(super) fn idle(&self, op: &DdlOp) -> bool {
        conditional(op).is_some_and(|c| {
            if c.undo {
                // One migration can undo the same object more than once.
                let all = self.outcomes.get(&c.object);
                all.is_some_and(|all| !all.contains(&Outcome::Ran))
            } else {
                self.facts.get(&c.object) == Some(&false)
            }
        })
    }
}

/// [`Catalog::decide`].
pub(in crate::migrate) enum Decided {
    Run,
    Skip,
    /// A conditional operation: its object, and whether it has something to do.
    Recorded(String, bool),
    /// Undoing it could drop what the migration did not make.
    Leave(String),
    /// Planned without a database: run when there is something to do, or to undo.
    Unsure(String),
}
