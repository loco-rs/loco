//! What a handler reads from the path, known from the names of its argument
//! types: enough to refuse at boot a route its handler can never serve.
//!
//! Rust says nothing about a type name's format, so whatever is not
//! recognized is not checked: a struct (`Path<Params>`), a map, an optional
//! path, an app's own type.

use std::any::type_name;

use axum::extract::Path;

/// What one argument needs of the path.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Needs {
    /// `Path<i64>`, `Path<(i64, String)>`: exactly this many parameters.
    Params(usize),
    #[cfg(loco_db)]
    /// `Record<Post>`: the parameter that holds the key.
    Key,
}

/// The needs of a handler whose argument tuple is named `args`.
pub(super) fn needs(args: &str) -> Vec<Needs> {
    let Some(args) = tuple(args) else {
        return Vec::new();
    };
    args.into_iter()
        .filter_map(|arg| {
            if let Some(inner) = generic(arg, type_name::<Path<()>>(), "()") {
                return arity(inner).map(Needs::Params);
            }
            #[cfg(loco_db)]
            if generic(
                arg,
                type_name::<crate::controller::extractor::record::Record<()>>(),
                "()",
            )
            .is_some()
            {
                return Some(Needs::Key);
            }
            None
        })
        .collect()
}

/// Whether a handler whose argument tuple is named `args` surely does not read the path: each
/// argument is an extractor of axum or Loco that takes something else.
pub(super) fn ignores_the_path(args: &str) -> bool {
    // The first is axum's own mark of how the arguments are read.
    tuple(args).is_some_and(|args| args.iter().skip(1).all(|arg| takes_no_path(arg)))
}

fn takes_no_path(ty: &str) -> bool {
    const FRAMEWORK: [&str; 7] = [
        "axum::",
        "axum_core::",
        "axum_extra::",
        "loco_rs::",
        "http::",
        "alloc::string::String",
        "bytes::bytes::Bytes",
    ];
    // With the whole request, or its address, a handler can find the parameters.
    const READERS: [&str; 12] = [
        "Path",
        "RawPathParams",
        "Record",
        "Request",
        "Parts",
        "Uri",
        "OriginalUri",
        "MatchedPath",
        "NestedPath",
        "RouteInfo",
        "Extension",
        "Extensions",
    ];
    let outer = ty.split('<').next().unwrap_or(ty);
    let name = outer.rsplit("::").next().unwrap_or(outer);
    if ["Option", "Result"].contains(&name) {
        return ty
            .strip_prefix(outer)
            .and_then(|rest| split(rest.strip_prefix('<')?.strip_suffix('>')?))
            .is_some_and(|inner| inner.first().is_some_and(|inner| takes_no_path(inner)));
    }
    FRAMEWORK.iter().any(|known| ty.starts_with(known)) && !READERS.contains(&name)
}

/// How many path parameters a value of the type is read from, when sure.
fn arity(ty: &str) -> Option<usize> {
    if let Some(fields) = tuple(ty) {
        return (!fields.is_empty()).then_some(fields.len());
    }
    #[cfg(loco_db)]
    if let Some(inner) = generic(ty, type_name::<loco_orm::Id<(), ()>>(), "(), ()") {
        // The name leaves out the key type when it is the default, `i64`.
        return split(inner)?.get(1).map_or(Some(1), |key| arity(key));
    }
    let scalars = [
        type_name::<String>(),
        type_name::<uuid::Uuid>(),
        type_name::<bool>(),
        type_name::<char>(),
        type_name::<f32>(),
        type_name::<f64>(),
        type_name::<i8>(),
        type_name::<i16>(),
        type_name::<i32>(),
        type_name::<i64>(),
        type_name::<i128>(),
        type_name::<isize>(),
        type_name::<u8>(),
        type_name::<u16>(),
        type_name::<u32>(),
        type_name::<u64>(),
        type_name::<u128>(),
        type_name::<usize>(),
    ];
    scalars.contains(&ty).then_some(1)
}

/// The arguments of `ty` when it is the generic type `sample` names, which
/// was made with the arguments `with`.
fn generic<'a>(ty: &'a str, sample: &str, with: &str) -> Option<&'a str> {
    let open = sample.strip_suffix('>')?.strip_suffix(with)?;
    ty.strip_prefix(open)?.strip_suffix('>')
}

/// The fields of a tuple type.
fn tuple(ty: &str) -> Option<Vec<&str>> {
    split(ty.strip_prefix('(')?.strip_suffix(')')?)
}

/// `list` cut at its outer commas; `None` when its brackets do not match.
fn split(list: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    let mut before = ' ';
    for (at, c) in list.char_indices() {
        match c {
            '(' | '[' | '<' => depth += 1,
            // The arrow of `fn() -> T` closes nothing.
            '>' if before == '-' => {}
            ')' | ']' | '>' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                parts.push(list[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
        before = c;
    }
    if depth != 0 {
        return None;
    }
    let rest = list[start..].trim();
    if !rest.is_empty() {
        parts.push(rest);
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn of<T>() -> Vec<Needs> {
        needs(type_name::<T>())
    }

    #[test]
    fn a_handler_ignores_the_path_only_when_that_is_sure() {
        use axum::{
            extract::{Query, Request, State},
            http::{HeaderMap, Uri},
            Json,
        };

        use crate::app::AppContext;

        fn ignores<T>() -> bool {
            ignores_the_path(type_name::<T>())
        }
        struct Mine;

        assert!(ignores::<((),)>());
        assert!(ignores::<(u8, State<AppContext>, Query<Mine>, Json<Mine>)>());
        assert!(ignores::<(u8, HeaderMap, Option<Json<Mine>>, String)>());
        assert!(!ignores::<(u8, State<AppContext>, Path<Mine>)>());
        assert!(!ignores::<(u8, Option<Path<Mine>>)>());
        assert!(!ignores::<(u8, Result<Path<Mine>, String>)>());
        assert!(
            !ignores_the_path("(u8, my_app::Mine)"),
            "an extractor of the app"
        );
        assert!(!ignores::<(u8, Request)>());
        assert!(!ignores::<(u8, Uri)>());
        assert!(!ignores_the_path("not a tuple"));
    }

    #[test]
    fn only_types_that_are_certain_are_counted() {
        type Callback = fn(i64, u8) -> Vec<(i64, i64)>;

        assert_eq!(of::<((),)>(), []);
        assert_eq!(of::<(u8, Path<i64>)>(), [Needs::Params(1)]);
        assert_eq!(of::<(u8, Path<(i64,)>)>(), [Needs::Params(1)]);
        assert_eq!(
            of::<(u8, Callback, Path<(String, Vec<(u8, u8)>)>, Callback)>(),
            [Needs::Params(2)]
        );
        assert_eq!(of::<(u8, Path<()>)>(), []);
        assert_eq!(of::<(u8, Path<HashMap<String, i64>>)>(), []);
        assert_eq!(of::<(u8, Path<Vec<String>>)>(), []);
        assert_eq!(of::<(u8, Option<Path<i64>>)>(), []);
        assert_eq!(of::<(u8, Path<Needs>)>(), []);
        assert_eq!(needs("not a tuple"), []);
        #[cfg(loco_db)]
        {
            use loco_orm::Id;
            assert_eq!(
                of::<(u8, Path<Id<Needs>>)>(),
                [Needs::Params(1)],
                "{}",
                type_name::<Path<Id<Needs>>>()
            );
            assert_eq!(of::<(u8, Path<Id<Needs, Needs>>)>(), []);
        }
        assert_eq!(needs("(a>, b)"), []);
    }
}
