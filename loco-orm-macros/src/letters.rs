//! Type parameters of the generated code that share a name with a type of the application.
//!
//! The generated items call their parameters `E`, `L`, `T`, `V` .. as hand-written ones would. A
//! model called `V`, or related to one, needs the name for itself: there the generated ones are
//! renamed.

use std::collections::HashSet;

use proc_macro2::{Group, Ident, Span, TokenStream, TokenTree};

/// Runs a macro, and keeps the letters of its input apart from those it writes.
pub fn kept(
    args: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
    expand: impl FnOnce(TokenStream, TokenStream) -> syn::Result<TokenStream>,
) -> proc_macro::TokenStream {
    let (args, input) = (args.into(), input.into());
    let mut taken = HashSet::new();
    in_use(&args, &mut taken);
    in_use(&input, &mut taken);
    match expand(args, input) {
        Ok(tokens) => apart(tokens, &taken).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Whether `name` could be one of ours: a capital letter, and maybe a digit.
fn is_letter(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.next().is_none_or(|c| c.is_ascii_digit())
        && chars.next().is_none()
}

/// Adds the letters the application writes in `tokens` to `taken`.
fn in_use(tokens: &TokenStream, taken: &mut HashSet<String>) {
    for token in tokens.clone() {
        match token {
            TokenTree::Group(group) => in_use(&group.stream(), taken),
            TokenTree::Ident(ident) => {
                let name = ident.to_string();
                if is_letter(&name) {
                    taken.insert(name);
                }
            }
            _ => {}
        }
    }
}

/// `tokens` with each letter in `taken` that the macro wrote, not the application, as `__V`.
fn apart(tokens: TokenStream, taken: &HashSet<String>) -> TokenStream {
    if taken.is_empty() {
        return tokens;
    }
    // A span has no comparison, but it prints its place: the application's tokens have their own.
    renamed(tokens, taken, &format!("{:?}", Span::call_site()))
}

fn renamed(tokens: TokenStream, taken: &HashSet<String>, ours: &str) -> TokenStream {
    // After `::` a letter is an item of the path before it, as in `__private::H`.
    let mut colons = 0;
    tokens
        .into_iter()
        .map(|token| {
            let item = colons == 2;
            colons = match &token {
                TokenTree::Punct(punct) if punct.as_char() == ':' => (colons % 2) + 1,
                _ => 0,
            };
            (token, item)
        })
        .map(|(token, item)| match token {
            TokenTree::Group(group) => {
                let mut inner = Group::new(group.delimiter(), renamed(group.stream(), taken, ours));
                inner.set_span(group.span());
                TokenTree::Group(inner)
            }
            TokenTree::Ident(ident)
                if !item
                    && taken.contains(&ident.to_string())
                    && format!("{:?}", ident.span()) == ours =>
            {
                TokenTree::Ident(Ident::new(&format!("__{ident}"), ident.span()))
            }
            other => other,
        })
        .collect()
}
