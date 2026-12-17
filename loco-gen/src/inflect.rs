//! `to_plural` / `to_singular` through the inflector `#[model]` uses, so a generated migration and
//! the model's derived table name always agree. The plural is of the singular, as the macro takes it
//! (`betas` and `beta` both name the table `beta`), so any spelling of a name gives the same table.

pub trait Inflect {
    fn to_plural(&self) -> String;
    fn to_singular(&self) -> String;
}

impl<T: AsRef<str> + ?Sized> Inflect for T {
    fn to_plural(&self) -> String {
        loco_inflector::pluralize(&loco_inflector::singularize(self.as_ref()))
    }
    fn to_singular(&self) -> String {
        loco_inflector::singularize(self.as_ref())
    }
}
