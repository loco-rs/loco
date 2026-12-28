//! A model's name in the forms Rails derives from it (`ActiveModel::Naming`, `ActiveModel::Name`):
//! for routes, parameters, translations and view paths.
//!
//! ```
//! use loco_orm::naming::ModelName;
//!
//! let name = ModelName::new("Blog::Post");
//! assert_eq!(name.singular, "blog_post");
//! assert_eq!(name.route_key, "blog_posts");
//! assert_eq!(name.collection, "blog/posts");
//! assert_eq!(name.human, "Post");
//! assert_eq!(name, "Blog::Post");
//! ```

use std::fmt;

use loco_inflector::{pluralize, singularize};

use crate::error::humanize;
use crate::model::Model;

/// Rails `ActiveModel::Name`: every field is derived from the name and can be replaced.
///
/// `#[model(model_name = "Blog::Post")]` gives a model another name than its struct's; with a
/// function in place of the text (`#[model(model_name = apache_name)]`) it gives the whole value:
///
/// ```
/// use loco_orm::naming::ModelName;
///
/// fn apache_name() -> ModelName {
///     ModelName {
///         collection: "attack_helicopters".into(),
///         element: "ah-64".into(),
///         ..ModelName::new("Helicopter::Apache")
///     }
/// }
/// assert_eq!(apache_name().param_key, "helicopter_apache");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelName {
    /// The name itself, `Blog::Post`.
    pub name: String,
    /// `blog_post`.
    pub singular: String,
    /// `blog_posts`.
    pub plural: String,
    /// The last part of the name: `post`.
    pub element: String,
    /// The name as a person reads it, `Post`; a catalog's name for the model is
    /// [`Messages::human_model_name`](crate::messages::Messages::human_model_name).
    pub human: String,
    /// `blog/posts`, the directory of its views.
    pub collection: String,
    /// The route of one record: `blog_post`.
    pub singular_route_key: String,
    /// The route of the list: `blog_posts` (`sheep_index` when the plural is the singular).
    pub route_key: String,
    /// The key of its parameters: `blog_post`.
    pub param_key: String,
    /// Its key in a translation file: `blog/post`.
    pub i18n_key: String,
    /// The plural is the singular (`sheep`).
    pub uncountable: bool,
}

/// The name itself, as Rails' `model_name.to_json` gives it: `"Blog::Post"`.
impl serde::Serialize for ModelName {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.name)
    }
}

/// `"Post::TrackBack".underscore` is `post/track_back`, `"HTTPRequest".underscore` is `http_request`.
pub(crate) fn underscore(name: &str) -> String {
    let path = name.replace("::", "/");
    let chars: Vec<char> = path.chars().collect();
    let mut out = String::with_capacity(path.len() + 4);
    for (at, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && at > 0 {
            let before = chars[at - 1];
            let next_is_lower = chars.get(at + 1).is_some_and(char::is_ascii_lowercase);
            if before.is_ascii_lowercase()
                || before.is_ascii_digit()
                || (before.is_ascii_uppercase() && next_is_lower)
            {
                out.push('_');
            }
        }
        out.push(if c == '-' {
            '_'
        } else {
            c.to_ascii_lowercase()
        });
    }
    out
}

impl ModelName {
    /// The forms of `name`; `::` separates a namespace, as in Ruby.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self::with_inflections(name, None, pluralize, singularize)
    }

    /// The forms of a name in an isolated namespace: routes and parameters leave the namespace out
    /// (Rails `isolate_namespace`, `Name.new(klass, namespace)`).
    ///
    /// ```
    /// # use loco_orm::naming::ModelName;
    /// let name = ModelName::in_namespace("Blog::Post", "Blog");
    /// assert_eq!((&*name.route_key, &*name.param_key), ("posts", "post"));
    /// assert_eq!(name.singular, "blog_post");
    /// ```
    #[must_use]
    pub fn in_namespace(name: &str, namespace: &str) -> Self {
        Self::with_inflections(name, Some(namespace), pluralize, singularize)
    }

    /// The forms with another language's plural and singular rules (Rails' `locale` argument).
    ///
    /// ```
    /// # use loco_orm::naming::ModelName;
    /// let name = ModelName::with_inflections(
    ///     "Uzivatel",
    ///     None,
    ///     |word| format!("{word}é"),
    ///     |word| word.trim_end_matches('é').to_owned(),
    /// );
    /// assert_eq!(name.plural, "uzivatelé");
    /// ```
    #[must_use]
    pub fn with_inflections(
        name: &str,
        namespace: Option<&str>,
        plural_of: impl Fn(&str) -> String,
        singular_of: impl Fn(&str) -> String,
    ) -> Self {
        let i18n_key = underscore(name);
        let singular = i18n_key.replace('/', "_");
        let plural = plural_of(&singular);
        let uncountable = plural == singular;
        let element = underscore(name.rsplit("::").next().unwrap_or(name));
        let (param_key, mut route_key) = match namespace {
            Some(namespace) => {
                let inside = name
                    .strip_prefix(namespace)
                    .and_then(|rest| rest.strip_prefix("::"))
                    .unwrap_or(name);
                let param_key = underscore(inside).replace('/', "_");
                let route_key = plural_of(&param_key);
                (param_key, route_key)
            }
            None => (singular.clone(), plural.clone()),
        };
        let singular_route_key = singular_of(&route_key);
        if uncountable {
            route_key.push_str("_index");
        }
        Self {
            name: name.to_owned(),
            human: humanize(&element),
            // `tableize` always reads the English rules.
            collection: pluralize(&i18n_key),
            singular,
            plural,
            element,
            singular_route_key,
            route_key,
            param_key,
            i18n_key,
            uncountable,
        }
    }
}

impl fmt::Display for ModelName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl AsRef<str> for ModelName {
    fn as_ref(&self) -> &str {
        &self.name
    }
}

impl PartialEq<str> for ModelName {
    fn eq(&self, other: &str) -> bool {
        self.name == other
    }
}

impl PartialEq<&str> for ModelName {
    fn eq(&self, other: &&str) -> bool {
        self.name == *other
    }
}

/// Rails `ActiveModel::Naming` and `ActiveModel::Conversion` for every model.
pub trait Conversion: Model {
    /// The record itself (Rails `to_model`). A type that stands in for another model has a method of
    /// this name of its own.
    #[must_use]
    fn to_model(&self) -> &Self {
        self
    }

    /// The model's name in every form (Rails `Post.model_name`).
    #[must_use]
    fn model_name() -> ModelName {
        Self::__model_name()
    }

    /// The path of the partial that renders one record: `posts/post`.
    fn to_partial_path(&self) -> String {
        let name = Self::__model_name();
        format!("{}/{}", name.collection, name.element)
    }
}

impl<M: Model> Conversion for M {}
