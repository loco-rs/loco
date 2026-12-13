//! Mark every generated function that has a body `#[inline]` (D3790).
//!
//! A non-generic function is a codegen root of the crate that defines it: rustc compiles it to
//! machine code even when nothing calls it, together with every generic loco-orm function it
//! instantiates. `#[model]` emits hundreds of such functions per model (finders, setters, change
//! readers, relation metadata), and an application calls a few of them, so most of a model crate's
//! release build was LLVM work on code nobody runs. An `#[inline]` function is not a root: it is
//! compiled in the codegen unit that calls it, and not at all when nothing does. The attribute
//! changes no behaviour; only where (and whether) the machine code is produced.

use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream, TokenTree};

/// `tokens` with `#[inline]` in front of every `fn` item that has a body, at any depth.
pub(crate) fn inline_fns(tokens: TokenStream) -> TokenStream {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::with_capacity(trees.len() + 8);
    // Where the item that is being copied started in `out` (after its attributes): the place
    // an `#[inline]` goes when the item turns out to be a function with a body.
    let mut item_start = 0usize;
    // Where the attributes of that item start: after the previous `;` or `{..}`.
    let mut attrs_start = 0usize;
    let mut at = 0usize;
    while at < trees.len() {
        match &trees[at] {
            TokenTree::Group(group) => {
                let mut copy = Group::new(group.delimiter(), inline_fns(group.stream()));
                copy.set_span(group.span());
                out.push(TokenTree::Group(copy));
            }
            TokenTree::Ident(ident) if ident == "fn" => {
                let named = matches!(trees.get(at + 1), Some(TokenTree::Ident(_)));
                if named && has_body(&trees[at + 1..]) && !inlined(&out[attrs_start..item_start]) {
                    let start = qualifiers_start(&out, item_start);
                    let attr = inline_attr();
                    out.splice(start..start, attr);
                }
                out.push(trees[at].clone());
            }
            other => out.push(other.clone()),
        }
        match boundary(&out) {
            Boundary::Item => {
                attrs_start = out.len();
                item_start = out.len();
            }
            Boundary::Attribute => item_start = out.len(),
            Boundary::None => {}
        }
        at += 1;
    }
    out.into_iter().collect()
}

/// What the tokens copied so far end with, as a place where an item may begin.
enum Boundary {
    /// `;` or a `{..}` body: the next item and its attributes start here.
    Item,
    /// An attribute `#[..]`: the item's own tokens start after it.
    Attribute,
    /// Inside an item.
    None,
}

fn boundary(out: &[TokenTree]) -> Boundary {
    match out.last() {
        Some(TokenTree::Punct(p)) if p.as_char() == ';' => Boundary::Item,
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => Boundary::Item,
        Some(TokenTree::Group(g))
            if g.delimiter() == Delimiter::Bracket
                && out.len() >= 2
                && matches!(&out[out.len() - 2], TokenTree::Punct(p) if p.as_char() == '#') =>
        {
            Boundary::Attribute
        }
        _ => Boundary::None,
    }
}

/// Back from `fn` over the qualifiers of the item (`pub`, `pub(crate)`, `const`, `async`,
/// `unsafe`, `extern "C"`, `default`) to where the item's own tokens start.
fn qualifiers_start(out: &[TokenTree], floor: usize) -> usize {
    let mut start = out.len();
    while start > floor {
        let qualifier = match &out[start - 1] {
            TokenTree::Ident(ident) => ["pub", "const", "async", "unsafe", "extern", "default"]
                .iter()
                .any(|q| ident == q),
            // `pub(crate)` / `pub(super)` and the ABI string of `extern "C"`.
            TokenTree::Group(group) => group.delimiter() == Delimiter::Parenthesis,
            TokenTree::Literal(_) => true,
            TokenTree::Punct(_) => false,
        };
        if !qualifier {
            break;
        }
        start -= 1;
    }
    start
}

/// Whether the function whose name starts `rest` has a body: a `{..}` comes before any `;`.
fn has_body(rest: &[TokenTree]) -> bool {
    for tree in rest {
        match tree {
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => return true,
            TokenTree::Punct(p) if p.as_char() == ';' => return false,
            _ => {}
        }
    }
    false
}

/// Whether the attributes in front of the item already hold an `#[inline..]`.
fn inlined(attrs: &[TokenTree]) -> bool {
    attrs.windows(2).any(|pair| match pair {
        [TokenTree::Punct(hash), TokenTree::Group(group)] => {
            hash.as_char() == '#'
                && group.delimiter() == Delimiter::Bracket
                && matches!(group.stream().into_iter().next(), Some(TokenTree::Ident(i)) if i == "inline")
        }
        _ => false,
    })
}

/// The tokens of `#[inline]`.
fn inline_attr() -> [TokenTree; 2] {
    let span = Span::call_site();
    let mut hash = Punct::new('#', Spacing::Alone);
    hash.set_span(span);
    let inner: TokenStream = TokenTree::Ident(Ident::new("inline", span)).into();
    let mut group = Group::new(Delimiter::Bracket, inner);
    group.set_span(span);
    [TokenTree::Punct(hash), TokenTree::Group(group)]
}
