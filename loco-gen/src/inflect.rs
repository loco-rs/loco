//! `to_plural` / `to_singular` through the inflector `#[model]` uses, so a generated migration and
//! the model's derived table name always agree. The plural is of the singular, as the macro takes it
//! (`betas` and `beta` both name the table `beta`), so any spelling of a name gives the same table.

use heck::ToUpperCamelCase;

/// `name` in snake case, as `#[model]` spells it: `item01` for `Item01` and
/// `item_01`.
///
/// The macro has only the struct's name to go by, so its table and its module
/// are spelled from there, not from what was typed.
pub fn spelled(name: &str) -> String {
    let mut snake = String::new();
    for ch in name.to_upper_camel_case().chars() {
        if ch.is_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.extend(ch.to_lowercase());
    }
    snake
}

/// The name of the model `name` means: `post` for `Post` and `posts`.
pub fn model_name(name: &str) -> String {
    spelled(&name.to_singular())
}

/// The table of the model `name` means: `posts` for `Post` and `post`.
pub fn table_name(name: &str) -> String {
    loco_inflector::pluralize(&model_name(name))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[rstest::rstest]
    #[case("item01", "item01", "item01s")]
    #[case("Item01", "item01", "item01s")]
    #[case("item_01", "item01", "item01s")]
    #[case("item01s", "item01", "item01s")]
    #[case("plan2go", "plan2go", "plan2gos")]
    #[case("PlanAB", "plan_ab", "plan_abs")]
    #[case("plan_a_b", "plan_a_b", "plan_a_bs")]
    #[case("HTTPServer", "http_server", "http_servers")]
    #[case("Html5Page", "html5_page", "html5_pages")]
    fn a_model_has_one_name(#[case] typed: &str, #[case] model: &str, #[case] table: &str) {
        assert_eq!(model_name(typed), model);
        assert_eq!(table_name(typed), table);
    }
}
