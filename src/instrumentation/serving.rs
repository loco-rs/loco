//! The requests and jobs now running that were sent a secret, for the text of
//! a thread that does not know for which of them it works: a closure given to
//! `spawn_blocking`, or a task of its own. Such a text loses the secrets of
//! all of them.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError, Weak},
};

use super::{State, CURRENT};

type List = HashMap<usize, Known>;

/// By the address of what they hold.
static RUNNING: LazyLock<Mutex<List>> = LazyLock::new(Mutex::default);

#[derive(Clone)]
enum Known {
    Request(Weak<State>),
    Job(Arc<[String]>),
}

fn running<R>(f: impl FnOnce(&mut List) -> R) -> R {
    f(&mut RUNNING.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Lists the request if it was sent anything that can hold a secret.
pub(super) fn list(state: &Arc<State>) {
    if state.secrets.any() && state.secrets.list() {
        let known = Known::Request(Arc::downgrade(state));
        running(|list| list.insert(Arc::as_ptr(state).addr(), known));
    }
}

/// Lists the request being served, which was sent a secret.
pub(super) fn list_current() {
    let _ = CURRENT.try_with(list);
}

impl Drop for State {
    fn drop(&mut self) {
        if self.secrets.is_listed() {
            let at = std::ptr::from_ref(self).addr();
            running(|list| list.remove(&at));
        }
    }
}

/// A job's secrets, listed until it is dropped.
pub(super) struct Listed(Arc<[String]>);

impl Listed {
    pub(super) fn new(secrets: Arc<[String]>) -> Self {
        let known = Known::Job(secrets.clone());
        running(|list| list.insert(secrets.as_ptr().addr(), known));
        Self(secrets)
    }

    pub(super) fn secrets(&self) -> &[String] {
        &self.0
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        running(|list| list.remove(&self.0.as_ptr().addr()));
    }
}

/// `f` on the secrets of each.
pub(super) fn each(mut f: impl FnMut(&[String])) {
    // Used when the list is free again, because dropping the last hold on a
    // request takes it off.
    let known: Vec<Known> = running(|list| list.values().cloned().collect());
    for known in known {
        match known {
            Known::Request(state) => {
                if let Some(state) = state.upgrade() {
                    state.secrets.with(&mut f);
                }
            }
            Known::Job(secrets) => f(&secrets),
        }
    }
}
