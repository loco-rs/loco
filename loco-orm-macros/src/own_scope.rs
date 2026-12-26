//! Generated `impl` blocks in a scope of their own.
//!
//! The compiler knows an `impl` by its number among those of its scope, and numbers the ones
//! written by hand before the ones a macro generates. Beside the user's own, every generated
//! `impl` would get another number when one is added to the file, and an incremental build would
//! take them all, and all that uses them, for new.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::quote;

/// `tokens` (a list of items) with its `impl` blocks moved into one `const _`.
pub(crate) fn move_impls(tokens: TokenStream) -> TokenStream {
    let (mut items, mut impls) = (TokenStream::new(), TokenStream::new());
    for item in split(tokens) {
        if is_impl(&item) {
            impls.extend(item);
        } else {
            items.extend(item);
        }
    }
    if impls.is_empty() {
        return items;
    }
    quote! {
        #items
        const _: () = { #impls };
    }
}

/// The items of a list, each with its attributes.
fn split(tokens: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut items = Vec::new();
    let mut item: Vec<TokenTree> = Vec::new();
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let ends = match &token {
            TokenTree::Punct(punct) => punct.as_char() == ';',
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                // `const A: T = { .. };` ends at its semicolon, `Of<{ N }>` goes on.
                !matches!(tokens.peek(), Some(TokenTree::Punct(next)) if matches!(next.as_char(), ';' | '>' | ','))
            }
            _ => false,
        };
        item.push(token);
        if ends {
            items.push(std::mem::take(&mut item));
        }
    }
    if !item.is_empty() {
        items.push(item);
    }
    items
}

/// Whether an item is an `impl`, or the macro call the console's `impl` is written in.
fn is_impl(item: &[TokenTree]) -> bool {
    let mut words = item.iter().filter_map(|token| match token {
        TokenTree::Ident(word) => Some(word.to_string()),
        _ => None,
    });
    let first = words.find(|word| word != "pub" && word != "unsafe");
    first.is_some_and(|word| word == "impl") || words.any(|word| word == "__console_items")
}

#[cfg(test)]
mod tests {
    use super::move_impls;
    use quote::quote;

    #[test]
    fn only_impls_move() {
        let kept = quote! {
            use a::{b, c};
            #[doc = "impl"]
            pub(crate) struct Of<T>(T);
            struct Named { impls: u8 }
            const N: Holder = Holder { n: 1 };
            type Of2 = Of<{ N }>;
            pub fn read() -> impl Iterator { a() }
            #[doc(hidden)]
            mod inner { impl X {} }
        };
        let moved = quote! {
            #[automatically_derived]
            impl<T: A<{ N }>> Clone for Of<T> where T: Clone { fn clone(&self) -> Self { b } }
            unsafe impl Send for Named {}
            ::loco_orm::__console_items! { impl Named {} }
        };
        let mixed = quote!(#moved #kept #moved);
        assert_eq!(
            move_impls(mixed).to_string(),
            quote!(#kept const _: () = { #moved #moved };).to_string()
        );
        assert_eq!(move_impls(kept.clone()).to_string(), kept.to_string());
    }
}
