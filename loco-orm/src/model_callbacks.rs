//! Callbacks around a step of your own type (Rails `ActiveModel::Callbacks`).
//!
//! A model saved by loco-orm has its callbacks in [`Chain`](crate::write::callbacks::Chain). This module is
//! for a type of any other kind: [`ModelCallbacks::define`] names a step (Rails
//! `define_model_callbacks :create`), callbacks are registered around it, and
//! [`ModelCallbacks::run`] runs the step between them (Rails `run_callbacks`).

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::error::{Error, Result};

/// When a callback runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Before the step; it may stop it.
    Before,
    /// Around the step: it calls the step itself.
    Around,
    /// After the step, unless a callback stopped it or it answered `false`.
    After,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Before, Self::Around, Self::After];

    const fn prefix(self) -> &'static str {
        match self {
            Self::Before => "before_",
            Self::Around => "around_",
            Self::After => "after_",
        }
    }
}

/// Why a `before` callback ends the run.
#[derive(Debug)]
pub enum Stop {
    /// Rails `throw :abort`: the step and the `after` callbacks do not run, and
    /// [`ModelCallbacks::run`] answers `false`.
    Abort,
    /// An error, which [`ModelCallbacks::run`] returns.
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

/// The rest of the run, which an `around` callback calls (Ruby's `yield`).
pub type Rest<'a, T> = dyn FnMut(&mut T) -> Result<()> + 'a;

type Before<T> = Arc<dyn Fn(&mut T) -> std::result::Result<(), Stop> + Send + Sync>;
type Around<T> = Arc<dyn Fn(&mut T, &mut Rest<'_, T>) -> Result<()> + Send + Sync>;
type After<T> = Arc<dyn Fn(&mut T) -> Result<()> + Send + Sync>;

enum Wrap<T> {
    Before(Before<T>),
    Around(Around<T>),
}

struct Step<T> {
    kinds: Vec<Kind>,
    /// The `before` and `around` callbacks, in the order they were registered.
    wraps: Vec<Wrap<T>>,
    after: Vec<After<T>>,
}

/// How far a run came.
#[derive(Default)]
struct Progress {
    halted: bool,
    answer: Option<bool>,
}

/// The steps of `T` and the callbacks around them.
pub struct ModelCallbacks<T> {
    steps: BTreeMap<String, Step<T>>,
}

impl<T> Default for ModelCallbacks<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ModelCallbacks<T> {
    /// No steps.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            steps: BTreeMap::new(),
        }
    }

    /// Rails `define_model_callbacks :create`: a step that takes callbacks of every kind.
    pub fn define(&mut self, step: &str) -> &mut Self {
        self.define_only(step, &Kind::ALL)
    }

    /// Rails `define_model_callbacks :initialize, only: :after`: a step that takes callbacks of these
    /// kinds alone.
    pub fn define_only(&mut self, step: &str, kinds: &[Kind]) -> &mut Self {
        self.steps
            .entry(step.to_owned())
            .or_insert_with(|| Step {
                kinds: Vec::new(),
                wraps: Vec::new(),
                after: Vec::new(),
            })
            .kinds
            .extend(kinds);
        self
    }

    /// Whether a callback can be registered under `name`, such as `before_create`.
    #[must_use]
    pub fn responds_to(&self, name: &str) -> bool {
        Kind::ALL.iter().any(|kind| {
            name.strip_prefix(kind.prefix())
                .and_then(|step| self.steps.get(step))
                .is_some_and(|step| step.kinds.contains(kind))
        })
    }

    /// Registers a callback that runs before the step.
    ///
    /// # Errors
    /// [`Error::NoMethod`] when `step` does not take `before` callbacks.
    pub fn before(
        &mut self,
        step: &str,
        callback: impl Fn(&mut T) -> std::result::Result<(), Stop> + Send + Sync + 'static,
    ) -> Result<&mut Self> {
        self.step(step, Kind::Before)?
            .wraps
            .push(Wrap::Before(Arc::new(callback)));
        Ok(self)
    }

    /// Registers a callback that runs around the step: it is given the rest of the run and calls it.
    /// When it does not, the step does not run.
    ///
    /// # Errors
    /// [`Error::NoMethod`] when `step` does not take `around` callbacks.
    pub fn around(
        &mut self,
        step: &str,
        callback: impl Fn(&mut T, &mut Rest<'_, T>) -> Result<()> + Send + Sync + 'static,
    ) -> Result<&mut Self> {
        self.step(step, Kind::Around)?
            .wraps
            .push(Wrap::Around(Arc::new(callback)));
        Ok(self)
    }

    /// Registers a callback that runs after the step. They run in the order they were registered.
    ///
    /// # Errors
    /// [`Error::NoMethod`] when `step` does not take `after` callbacks.
    pub fn after(
        &mut self,
        step: &str,
        callback: impl Fn(&mut T) -> Result<()> + Send + Sync + 'static,
    ) -> Result<&mut Self> {
        self.step(step, Kind::After)?.after.push(Arc::new(callback));
        Ok(self)
    }

    /// Rails `run_callbacks :create do .. end`: runs `block` between the callbacks of `step`, and
    /// answers what it answered, or `false` when a callback kept it from running. The `after`
    /// callbacks are left out when a `before` callback aborted or `block` answered `false`.
    ///
    /// # Errors
    /// [`Error::NoMethod`] when the step is not defined, or the error of a callback or of `block`.
    pub fn run(
        &self,
        step: &str,
        model: &mut T,
        mut block: impl FnMut(&mut T) -> Result<bool>,
    ) -> Result<bool> {
        let callbacks = self
            .steps
            .get(step)
            .ok_or_else(|| undefined::<T>(format!("_run_{step}_callbacks")))?;
        let mut progress = Progress::default();
        wrapped(&callbacks.wraps, model, &mut progress, &mut block)?;
        if !progress.halted && progress.answer != Some(false) {
            for callback in &callbacks.after {
                callback(model)?;
            }
        }
        Ok(progress.answer.unwrap_or(false))
    }

    fn step(&mut self, step: &str, kind: Kind) -> Result<&mut Step<T>> {
        self.steps
            .get_mut(step)
            .filter(|found| found.kinds.contains(&kind))
            .ok_or_else(|| undefined::<T>(format!("{}{step}", kind.prefix())))
    }
}

fn undefined<T>(name: String) -> Error {
    Error::NoMethod {
        model: std::any::type_name::<T>(),
        name,
    }
}

/// Runs the callbacks of `wraps` in order, and `block` inside the last of them.
fn wrapped<T>(
    wraps: &[Wrap<T>],
    model: &mut T,
    progress: &mut Progress,
    block: &mut dyn FnMut(&mut T) -> Result<bool>,
) -> Result<()> {
    let Some((first, rest)) = wraps.split_first() else {
        progress.answer = Some(block(model)?);
        return Ok(());
    };
    match first {
        Wrap::Before(callback) => match callback(model) {
            Ok(()) => wrapped(rest, model, progress, block),
            Err(Stop::Abort) => {
                progress.halted = true;
                Ok(())
            }
            Err(Stop::Failed(error)) => Err(error),
        },
        Wrap::Around(callback) => {
            callback(model, &mut |model| wrapped(rest, model, progress, block))
        }
    }
}
