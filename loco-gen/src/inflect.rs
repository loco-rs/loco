//! `to_plural` / `to_singular` through the inflector `#[model]` uses, so a generated migration and
//! the model's derived table name always agree.

pub trait Inflect {
    fn to_plural(&self) -> String;
    fn to_singular(&self) -> String;
}

impl<T: AsRef<str> + ?Sized> Inflect for T {
    fn to_plural(&self) -> String {
        loco_inflector::pluralize(self.as_ref())
    }
    fn to_singular(&self) -> String {
        loco_inflector::singularize(self.as_ref())
    }
}
