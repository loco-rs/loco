//! A value whose type the types that hold it do not show.

use std::any::Any;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

/// A `T` behind a box that hides its type from the compiler's `Send` and `Sync` proofs.
///
/// A sqlx connection is made of types nested some forty deep. Every future that holds a
/// [`Db`](crate::Db) is proven `Send` through its pool and so through a connection, again for each
/// `impl Future + Send` of an app; with the futures around it that passes the default
/// `recursion_limit` of 128, which newer compilers report. Here the proof is done once, in
/// [`Hidden::new`].
pub struct Hidden<T>(Box<dyn Any + Send + Sync>, PhantomData<fn() -> T>);

impl<T: Send + Sync + 'static> Hidden<T> {
    pub fn new(value: T) -> Self {
        Self(Box::new(value), PhantomData)
    }

    pub fn into_inner(self) -> T {
        match self.0.downcast() {
            Ok(value) => *value,
            Err(_) => unreachable!("`new` boxed a `T`"),
        }
    }
}

impl<T: Default + Send + Sync + 'static> Default for Hidden<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: 'static> Deref for Hidden<T> {
    type Target = T;
    fn deref(&self) -> &T {
        match self.0.downcast_ref() {
            Some(value) => value,
            None => unreachable!("`new` boxed a `T`"),
        }
    }
}

impl<T: 'static> DerefMut for Hidden<T> {
    fn deref_mut(&mut self) -> &mut T {
        match self.0.downcast_mut() {
            Some(value) => value,
            None => unreachable!("`new` boxed a `T`"),
        }
    }
}
