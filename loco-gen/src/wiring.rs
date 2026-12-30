//! Adds code to a Rust file at a place found by parsing it, whatever the file's
//! layout: a signature over several lines, a body on one, no marker comment.

use std::ops::Range;

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use serde::{Deserialize, Deserializer};
use syn::{
    spanned::Spanned, FnArg, ImplItem, Item, ItemFn, ItemImpl, ItemStruct, Macro, Pat, Signature,
    Stmt, UseTree,
};

/// A place in an app's source. Where the file has it once for every `#[cfg(..)]`, all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The start of `fn draw`, which names its argument `routes`.
    Routes,
    /// The end of `Hooks::jobs`, `Hooks::tasks` or `Hooks::models`; the method
    /// is added when the app has none.
    Hook(Hook),
    /// The start of `impl Hooks for ..`: a new method.
    Hooks,
    /// The end of the `migrations!(..)` list.
    Migrations,
    /// Above `struct <name>`, below its attributes.
    Struct(String),
}

/// A method of `Hooks` that registers things on its one argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hook {
    Jobs,
    Tasks,
    Models,
}

impl Hook {
    /// The name of the method and of its argument.
    const fn name(self) -> &'static str {
        match self {
            Self::Jobs => "jobs",
            Self::Tasks => "tasks",
            Self::Models => "models",
        }
    }

    const fn argument_type(self) -> &'static str {
        match self {
            Self::Jobs => "loco_rs::jobs::Jobs",
            Self::Tasks => "loco_rs::task::Tasks",
            Self::Models => "loco_rs::describe::Models",
        }
    }
}

impl std::str::FromStr for Place {
    type Err = String;

    fn from_str(place: &str) -> Result<Self, String> {
        Ok(match place {
            "routes" => Self::Routes,
            "jobs" => Self::Hook(Hook::Jobs),
            "tasks" => Self::Hook(Hook::Tasks),
            "models" => Self::Hook(Hook::Models),
            "hooks" => Self::Hooks,
            "migrations" => Self::Migrations,
            _ => match place.strip_prefix("struct ") {
                Some(name) => Self::Struct(name.to_string()),
                None => {
                    return Err(format!(
                        "unknown place `{place}`: expected `routes`, `jobs`, `tasks`, `models`, \
                         `hooks`, `migrations` or `struct <Name>`"
                    ))
                }
            },
        })
    }
}

impl<'de> Deserialize<'de> for Place {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// `source` with `content` at `place`, or why there is no such place.
///
/// # Errors
///
/// When `source` does not parse or does not have the place.
pub fn add(source: &str, place: &Place, content: &str) -> Result<String, String> {
    let (bom, source) = source
        .strip_prefix('\u{feff}')
        .map_or(("", source), |rest| ("\u{feff}", rest));
    let file = syn::parse_file(source).map_err(|err| {
        format!(
            "it does not parse as Rust, at line {}: {err}",
            err.span().start().line
        )
    })?;
    let edits = match place {
        Place::Routes => {
            let content = in_scope(&file.items, "controllers", content);
            draws(&file.items)?
                .into_iter()
                .flat_map(|f| {
                    let (content, rename) =
                        on_argument(source, &f.sig, &f.block, "routes", &content);
                    with(
                        rename,
                        Body::of(source, &f.sig, &f.block).at_start(&content),
                    )
                })
                .collect()
        }
        Place::Hook(hook) => hooks_impls(&file.items)?
            .into_iter()
            .flat_map(|hooks| register(source, hooks, *hook, content))
            .collect(),
        Place::Hooks => hooks_impls(&file.items)?
            .into_iter()
            .flat_map(|hooks| add_method(source, hooks, content))
            .collect(),
        Place::Migrations => every(
            &file.items,
            "`migrations!(..)` list",
            |list: &&Macro| list.path.span(),
            &|item| match item {
                Item::Macro(item)
                    if item
                        .mac
                        .path
                        .segments
                        .last()
                        .is_some_and(|name| name.ident == "migrations") =>
                {
                    Some(&item.mac)
                }
                _ => None,
            },
        )?
        .into_iter()
        .flat_map(|list| add_to_list(source, list, content))
        .collect(),
        Place::Struct(name) => every(
            &file.items,
            &format!("`struct {name}`"),
            |item: &&ItemStruct| item.ident.span(),
            &|item| match item {
                Item::Struct(item) if item.ident == name => Some(item),
                _ => None,
            },
        )?
        .into_iter()
        .flat_map(|item| above_struct(source, item, content))
        .collect(),
    };
    Ok(format!("{bom}{}", apply(source, edits)))
}

/// Whether the file declares `mod <name>`.
pub fn declares(source: &str, name: &str) -> bool {
    syn::parse_file(source).map_or_else(
        // Not Rust yet: read it line by line.
        |_| {
            source.lines().any(|line| {
                let line = line.trim();
                line.strip_prefix("pub ").unwrap_or(line) == format!("mod {name};")
            })
        },
        |file| {
            file.items
                .iter()
                .any(|item| matches!(item, Item::Mod(module) if module.ident == name))
        },
    )
}

/// A replacement of a range of the source.
type Edit = (Range<usize>, String);

fn with(rename: Option<Edit>, mut edits: Vec<Edit>) -> Vec<Edit> {
    edits.extend(rename);
    edits
}

fn apply(source: &str, mut edits: Vec<Edit>) -> String {
    // From the end, so earlier ranges still hold. The sort is stable: of two
    // edits at one place the one listed first ends up first.
    edits.reverse();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut out = source.to_string();
    for (range, text) in edits {
        out.replace_range(range, &text);
    }
    out
}

/// Every item of the file that `pick` takes: more than one when they are for different
/// `#[cfg(..)]`. Without any, the one of a module in it.
fn every<'a, T>(
    items: &'a [Item],
    what: &str,
    at: fn(&T) -> Span,
    pick: &impl Fn(&'a Item) -> Option<T>,
) -> Result<Vec<T>, String> {
    let own: Vec<T> = items.iter().filter_map(pick).collect();
    if !own.is_empty() {
        return Ok(own);
    }
    let mut nested = Vec::new();
    let mut modules: Vec<&Item> = items.iter().collect();
    while let Some(item) = modules.pop() {
        if let Item::Mod(module) = item
            && let Some((_, items)) = &module.content
        {
            nested.extend(items.iter().filter_map(pick));
            modules.extend(items);
        }
    }
    match nested.len() {
        0 => Err(format!("there is no {what} in it")),
        1 => Ok(nested),
        _ => Err(format!(
            "it has a {what} in more than one module, at lines {}, and none of its own to add to",
            lines(&nested, at)
        )),
    }
}

/// Where the items start: `2 and 5`.
fn lines<T>(items: &[T], at: fn(&T) -> Span) -> String {
    let mut lines: Vec<usize> = items.iter().map(|item| at(item).start().line).collect();
    lines.sort_unstable();
    let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
    lines.join(" and ")
}

/// Every `fn draw` that takes the routes.
fn draws(items: &[Item]) -> Result<Vec<&ItemFn>, String> {
    every(
        items,
        "`fn draw(routes: &mut RouteSet)`",
        |f: &&ItemFn| f.sig.fn_token.span,
        &|item| match item {
            Item::Fn(f) if f.sig.ident == "draw" && argument(&f.sig).is_some() => Some(f),
            _ => None,
        },
    )
}

/// Every `impl Hooks for ..`, all for one app.
fn hooks_impls(items: &[Item]) -> Result<Vec<&ItemImpl>, String> {
    let hooks = every(
        items,
        "`impl Hooks for ..`",
        |hooks: &&ItemImpl| hooks.impl_token.span,
        &|item| match item {
            Item::Impl(item)
                if item.trait_.as_ref().is_some_and(|(_, path, _)| {
                    path.segments
                        .last()
                        .is_some_and(|name| name.ident == "Hooks")
                }) =>
            {
                Some(item)
            }
            _ => None,
        },
    )?;
    let app = |hooks: &ItemImpl| hooks.self_ty.span().source_text();
    if hooks.iter().any(|other| app(other) != app(hooks[0])) {
        return Err(format!(
            "it has an `impl Hooks for ..` for more than one type, at lines {}",
            lines(&hooks, |hooks| hooks.impl_token.span)
        ));
    }
    Ok(hooks)
}

/// `content` in every method `hook` of `hooks`, or in a new one.
fn register(source: &str, hooks: &ItemImpl, hook: Hook, content: &str) -> Vec<Edit> {
    let name = hook.name();
    let mut methods = hooks
        .items
        .iter()
        .filter_map(|item| match item {
            ImplItem::Fn(f) if f.sig.ident == name => Some(f),
            _ => None,
        })
        .peekable();
    if methods.peek().is_none() {
        let method = format!(
            "fn {name}({name}: &mut {}) {{\n{}\n}}",
            hook.argument_type(),
            indent(content, "    ")
        );
        return add_method(source, hooks, &method);
    }
    methods
        .flat_map(|f| {
            let (content, rename) = on_argument(source, &f.sig, &f.block, name, content);
            with(
                rename,
                Body::of(source, &f.sig, &f.block).at_end(&content, &format!("{name}-inject")),
            )
        })
        .collect()
}

/// The pattern of the first argument.
fn argument(sig: &Signature) -> Option<&Pat> {
    match sig.inputs.first()? {
        FnArg::Typed(argument) => Some(&argument.pat),
        FnArg::Receiver(_) => None,
    }
}

/// `content` written for the name the function gives its argument. An argument
/// nothing used yet (`_`, `_jobs`) gets the name `content` has for it.
fn on_argument(
    source: &str,
    sig: &Signature,
    block: &syn::Block,
    name: &str,
    content: &str,
) -> (String, Option<Edit>) {
    let Some(pat) = argument(sig) else {
        return (content.to_string(), None);
    };
    match pat {
        Pat::Ident(pat) if pat.ident == name => (content.to_string(), None),
        Pat::Ident(pat) => {
            let own = pat.ident.to_string();
            let body = &source[inside(block.brace_token.span)];
            if own.starts_with('_') && !has_word(body, &own) {
                let rename = (pat.ident.span().byte_range(), name.to_string());
                (content.to_string(), Some(rename))
            } else {
                (rename_local(content, name, &own), None)
            }
        }
        _ => (
            content.to_string(),
            Some((pat.span().byte_range(), name.to_string())),
        ),
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c| !is_word(c)).any(|w| w == word)
}

/// Replaces the variable `from`, leaving paths (`controllers::from`,
/// `from::x`), fields and string contents alone.
fn rename_local(code: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            quoted = !quoted;
        }
        let word = &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())];
        if word.is_empty() {
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        rest = &rest[word.len()..];
        let variable =
            word == from && !quoted && !out.ends_with([':', '.']) && !rest.starts_with("::");
        out.push_str(if variable { to } else { word });
    }
    out
}

/// `content` with `<module>::` written `crate::<module>::` when the file does
/// not import the module.
fn in_scope(items: &[Item], module: &str, content: &str) -> String {
    fn names(tree: &UseTree, module: &str) -> bool {
        match tree {
            UseTree::Path(path)
                if path.ident == "crate" && matches!(&*path.tree, UseTree::Glob(_)) =>
            {
                true
            }
            UseTree::Path(path) => match &*path.tree {
                // `use crate::controllers::{self, posts};`
                UseTree::Group(group) if path.ident == module => group
                    .items
                    .iter()
                    .any(|tree| matches!(tree, UseTree::Name(name) if name.ident == "self")),
                tree => names(tree, module),
            },
            UseTree::Name(name) => name.ident == module,
            UseTree::Rename(rename) => rename.rename == module,
            UseTree::Group(group) => group.items.iter().any(|tree| names(tree, module)),
            UseTree::Glob(_) => false,
        }
    }
    let imported = items.iter().any(|item| match item {
        Item::Use(item) => names(&item.tree, module),
        Item::Mod(item) => item.ident == module,
        _ => false,
    });
    if imported {
        return content.to_string();
    }
    let path = format!("{module}::");
    let mut out = String::new();
    let mut rest = content;
    while let Some(at) = rest.find(&path) {
        out.push_str(&rest[..at]);
        if !out.ends_with(|c| is_word(c) || c == ':') {
            out.push_str("crate::");
        }
        out.push_str(&path);
        rest = &rest[at + path.len()..];
    }
    out + rest
}

/// What is between a pair of delimiters.
fn inside(delimiters: proc_macro2::extra::DelimSpan) -> Range<usize> {
    delimiters.open().byte_range().end..delimiters.close().byte_range().start
}

/// The whitespace the line around `at` starts with.
fn indent_at(source: &str, at: usize) -> &str {
    let line = &source[line_start(source, at)..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn line_start(source: &str, at: usize) -> usize {
    source[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

/// `content` moved so its least indented line is at `indent`.
fn indent(content: &str, indent: &str) -> String {
    let content = content.trim_matches('\n').trim_end();
    let least = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or_default();
    content
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                format!("{indent}{}", &line[least..])
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The body of a function.
struct Body<'a> {
    source: &'a str,
    block: &'a syn::Block,
    range: Range<usize>,
    /// The indentation of the function.
    outer: &'a str,
}

impl<'a> Body<'a> {
    fn of(source: &'a str, sig: &Signature, block: &'a syn::Block) -> Self {
        Self {
            source,
            block,
            range: inside(block.brace_token.span),
            outer: indent_at(source, sig.fn_token.span.byte_range().start),
        }
    }

    fn text(&self) -> &'a str {
        &self.source[self.range.clone()]
    }

    /// The content one level into the body.
    fn block(&self, content: &str) -> String {
        indent(content, &format!("{}    ", self.outer))
    }

    /// A body on one line, opened up.
    fn open(&self, before: &str, after: &str) -> Vec<Edit> {
        let mut lines = vec![String::new()];
        for part in [before, self.text().trim(), after] {
            if !part.is_empty() {
                lines.push(self.block(part));
            }
        }
        lines.push(self.outer.to_string());
        vec![(self.range.clone(), lines.join("\n"))]
    }

    fn at_start(&self, content: &str) -> Vec<Edit> {
        let text = self.text();
        let Some(newline) = text.find('\n') else {
            return self.open(content, "");
        };
        let content = self.block(content);
        // Code or a comment that goes on may follow the brace on its line.
        let first = text[..newline].trim();
        if first.is_empty() || first.starts_with("//") {
            let at = self.range.start + newline + 1;
            vec![(at..at, format!("{content}\n"))]
        } else {
            let at = self.range.start;
            let gap = text.len() - text.trim_start().len();
            vec![(at..at + gap, format!("\n{content}\n{}    ", self.outer))]
        }
    }

    /// After the last statement, or above a line that is the comment `marker`.
    fn at_end(&self, content: &str, marker: &str) -> Vec<Edit> {
        let semicolon = match self.block.stmts.last() {
            // A tail expression is followed by a statement now.
            Some(Stmt::Expr(expr, None)) if !is_block(expr) => Some(expr.span().byte_range().end),
            Some(Stmt::Macro(last)) if last.semi_token.is_none() => {
                Some(last.span().byte_range().end)
            }
            _ => None,
        };
        let mut edits: Vec<Edit> = semicolon
            .map(|at| (at..at, ";".to_string()))
            .into_iter()
            .collect();

        let text = self.text();
        if !text.contains('\n') {
            if semicolon.is_some() {
                // The statement moves with the body, so the two edits are one.
                let body = Self {
                    range: self.range.clone(),
                    ..*self
                };
                let mut opened = body.open("", content);
                let statement = self.block(text.trim());
                opened[0].1 = opened[0]
                    .1
                    .replacen(&statement, &format!("{statement};"), 1);
                return opened;
            }
            return self.open("", content);
        }
        let content = self.block(content);
        if let Some(at) = marker_line(self.source, &self.range, marker) {
            edits.push((at..at, format!("{content}\n")));
            return edits;
        }
        let end = self.range.end;
        let line = line_start(self.source, end);
        if self.source[line..end].trim().is_empty() {
            edits.push((line..line, format!("{content}\n")));
        } else {
            let kept = self.source[..end].trim_end().len();
            edits.push((kept..end, format!("\n{content}\n{}", self.outer)));
        }
        edits
    }
}

/// Whether an expression ends a statement without a semicolon.
const fn is_block(expr: &syn::Expr) -> bool {
    matches!(
        expr,
        syn::Expr::Block(_)
            | syn::Expr::ForLoop(_)
            | syn::Expr::If(_)
            | syn::Expr::Loop(_)
            | syn::Expr::Match(_)
            | syn::Expr::Unsafe(_)
            | syn::Expr::While(_)
    )
}

/// Where to insert above the comment with `marker` in it: the start of its line, or of the
/// statement it stands in, such as between an attribute and what that applies to.
fn marker_line(source: &str, range: &Range<usize>, marker: &str) -> Option<usize> {
    let mut at = line_start(source, range.start);
    for line in source[at..range.end].split_inclusive('\n') {
        let comment = line.trim_start().strip_prefix("//");
        if at >= range.start && comment.is_some_and(|comment| comment.contains(marker)) {
            let statement = source[range.clone()]
                .parse()
                .ok()
                .and_then(|tokens| cut_by(tokens, at - range.start))
                .map(|start| line_start(source, range.start + start));
            return Some(
                statement
                    .filter(|&start| start >= range.start)
                    .unwrap_or(at),
            );
        }
        at += line.len();
    }
    None
}

/// The start of the statement or list item that has tokens on both sides of `at`.
fn cut_by(tokens: TokenStream, at: usize) -> Option<usize> {
    let mut start = None;
    for token in tokens {
        let span = token.span().byte_range();
        if span.start >= at {
            return start;
        }
        match token {
            TokenTree::Group(group) if span.end > at => return cut_by(group.stream(), at),
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => start = None,
            TokenTree::Punct(punct) if matches!(punct.as_char(), ',' | ';') => start = None,
            _ => start = start.or(Some(span.start)),
        }
    }
    None
}

fn add_method(source: &str, item: &ItemImpl, method: &str) -> Vec<Edit> {
    let range = inside(item.brace_token.span);
    let outer = indent_at(source, item.impl_token.span.byte_range().start);
    let method = indent(method, &format!("{outer}    "));
    let text = &source[range.clone()];
    if text.trim().is_empty() {
        return vec![(range, format!("\n{method}\n{outer}"))];
    }
    let gap = text.len() - text.trim_start().len();
    let blank = text[..gap].contains('\n');
    let at = range.start;
    if blank {
        let next = at + text.find('\n').unwrap_or_default() + 1;
        vec![(at..next, format!("\n{method}\n\n"))]
    } else {
        vec![(at..at + gap, format!("\n{method}\n\n{outer}    "))]
    }
}

fn add_to_list(source: &str, list: &Macro, name: &str) -> Vec<Edit> {
    let delimiters = match &list.delimiter {
        syn::MacroDelimiter::Paren(d) => d.span,
        syn::MacroDelimiter::Brace(d) => d.span,
        syn::MacroDelimiter::Bracket(d) => d.span,
    };
    let range = inside(delimiters);
    let outer = indent_at(source, delimiters.open().byte_range().start);
    let name = indent(name, &format!("{outer}    "));
    let end_of_list = last_token(&list.tokens);
    let mut edits = Vec::new();
    if let Some((span, false)) = end_of_list {
        let end = span.byte_range().end;
        edits.push((end..end, ",".to_string()));
    }
    if let Some(at) = marker_line(source, &range, "inject-above") {
        edits.push((at..at, format!("{name}\n")));
        return edits;
    }
    let end = range.end;
    let line = line_start(source, end);
    if line >= range.start && source[line..end].trim().is_empty() {
        edits.push((line..line, format!("{name}\n")));
    } else {
        // The end of what is there, or of the comma that was just added.
        let kept = range.start + source[range].trim_end().len();
        edits.push((kept..end, format!("\n{name}\n{outer}")));
    }
    edits
}

/// The last token, and whether it separates (`,` or `;`).
fn last_token(tokens: &TokenStream) -> Option<(Span, bool)> {
    let last = tokens.clone().into_iter().last()?;
    let separates =
        matches!(&last, TokenTree::Punct(punct) if matches!(punct.as_char(), ',' | ';'));
    Some((last.span(), separates))
}

fn above_struct(source: &str, item: &ItemStruct, content: &str) -> Vec<Edit> {
    let at = match &item.vis {
        syn::Visibility::Public(token) => token.span,
        syn::Visibility::Restricted(vis) => vis.pub_token.span,
        syn::Visibility::Inherited => item.struct_token.span,
    }
    .byte_range()
    .start;
    let outer = indent_at(source, at);
    let content = indent(content, outer);
    vec![(at..at, format!("{}\n{outer}", content.trim_start()))]
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn added(source: &str, place: &str, content: &str) -> String {
        let out = add(source, &place.parse().unwrap(), content).unwrap();
        syn::parse_file(&out).unwrap_or_else(|err| panic!("{err} in\n{out}"));
        out
    }

    const ROUTE: &str = "    routes.get(\"/new\", crate::new);";

    #[rstest]
    #[case::usual(
        "pub fn draw(routes: &mut RouteSet) {\n    routes.root(a);\n}\n",
        "pub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n}\n"
    )]
    #[case::several_lines(
        "pub fn draw(\n    routes: &mut RouteSet,\n) {\n    routes.root(a);\n}\n",
        "pub fn draw(\n    routes: &mut RouteSet,\n) {\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n}\n"
    )]
    #[case::brace_below(
        "pub fn draw(routes: &mut RouteSet)\n{\n}\n",
        "pub fn draw(routes: &mut RouteSet)\n{\n    routes.get(\"/new\", crate::new);\n}\n"
    )]
    #[case::one_line(
        "pub fn draw(routes: &mut RouteSet) { routes.root(a); }\n",
        "pub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n}\n"
    )]
    #[case::empty(
        "pub fn draw(_: &mut RouteSet) {}\n",
        "pub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n}\n"
    )]
    #[case::comment_after_the_brace(
        "pub fn draw(routes: &mut RouteSet) { // all of them\n    routes.root(a);\n}\n",
        "pub fn draw(routes: &mut RouteSet) { // all of them\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n}\n"
    )]
    #[case::code_after_the_brace(
        "pub fn draw(routes: &mut RouteSet) { routes.root(a);\n    routes.root(b);\n}\n",
        "pub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n    routes.root(b);\n}\n"
    )]
    #[case::the_name_in_a_comment(
        "// fn draw() {\npub fn draw(routes: &mut RouteSet) {\n}\n",
        "// fn draw() {\npub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n}\n"
    )]
    #[case::another_argument_name(
        "pub fn draw(r: &mut RouteSet) {\n    r.root(a);\n}\n",
        "pub fn draw(r: &mut RouteSet) {\n    r.get(\"/new\", crate::new);\n    r.root(a);\n}\n"
    )]
    fn routes_go_into_draw(#[case] before: &str, #[case] after: &str) {
        assert_eq!(added(before, "routes", ROUTE), after);
    }

    #[test]
    fn routes_go_into_every_variant_of_draw() {
        let before = "#[cfg(feature = \"admin\")]\npub fn draw(routes: &mut RouteSet) {\n    routes.root(a);\n}\n\n\
                      #[cfg(not(feature = \"admin\"))]\npub fn draw(_: &mut RouteSet) {}\n";
        let after = "#[cfg(feature = \"admin\")]\npub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n    routes.root(a);\n}\n\n\
                     #[cfg(not(feature = \"admin\"))]\npub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n}\n";
        assert_eq!(added(before, "routes", ROUTE), after);
    }

    #[test]
    fn routes_go_into_the_draw_of_the_file_before_one_of_a_module() {
        let before = "mod admin {\n    pub fn draw(routes: &mut RouteSet) {}\n}\npub fn draw(routes: &mut RouteSet) {\n}\n";
        let after = "mod admin {\n    pub fn draw(routes: &mut RouteSet) {}\n}\npub fn draw(routes: &mut RouteSet) {\n    routes.get(\"/new\", crate::new);\n}\n";
        assert_eq!(added(before, "routes", ROUTE), after);
    }

    #[test]
    fn a_draw_in_each_of_two_modules_is_refused() {
        let source = "mod admin {\n    pub fn draw(routes: &mut RouteSet) {}\n}\nmod api {\n    pub fn draw(routes: &mut RouteSet) {}\n}\n";
        let err = add(source, &Place::Routes, ROUTE).unwrap_err();
        assert!(err.contains("lines 2 and 5"), "{err}");
    }

    #[rstest]
    #[case("use crate::controllers;\n", "controllers::a")]
    #[case("use crate::{controllers, models};\n", "controllers::a")]
    #[case("use crate::controllers::{self, b};\n", "controllers::a")]
    #[case("use crate::*;\n", "controllers::a")]
    #[case("use crate::controllers::{b, c};\n", "crate::controllers::a")]
    #[case("use crate::controllers::b;\n", "crate::controllers::a")]
    #[case("", "crate::controllers::a")]
    fn a_controller_is_named_so_it_resolves(#[case] import: &str, #[case] path: &str) {
        let out = added(
            &format!("{import}fn draw(routes: &mut RouteSet) {{}}\n"),
            "routes",
            "routes.root(controllers::a);",
        );
        assert!(out.contains(&format!("routes.root({path});")), "{out}");
    }

    #[rstest]
    #[case::usual(
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<A>();\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<A>();\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::unused(
        "    fn jobs(_jobs: &mut Jobs) {}\n",
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::several_lines(
        "    fn jobs(\n        _: &mut Jobs,\n    ) {\n    }\n",
        "    fn jobs(\n        jobs: &mut Jobs,\n    ) {\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::one_line(
        "    fn jobs(jobs: &mut Jobs) { jobs.register::<A>(); }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<A>();\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::tail(
        "    fn jobs(jobs: &mut Jobs) {\n        more::jobs(jobs)\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        more::jobs(jobs);\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::tail_on_one_line(
        "    fn jobs(jobs: &mut Jobs) { more::jobs(jobs) }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        more::jobs(jobs);\n        jobs.register::<B>();\n    }\n"
    )]
    #[case::marker(
        "    fn jobs(jobs: &mut Jobs) {\n        // jobs-inject (do not remove)\n        log();\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<B>();\n        // jobs-inject (do not remove)\n        log();\n    }\n"
    )]
    #[case::marker_under_an_attribute(
        "    fn jobs(jobs: &mut Jobs) {\n        log();\n        #[cfg(a)]\n        // jobs-inject (do not remove)\n        jobs.register::<A>();\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        log();\n        jobs.register::<B>();\n        #[cfg(a)]\n        // jobs-inject (do not remove)\n        jobs.register::<A>();\n    }\n"
    )]
    #[case::marker_under_an_attribute_in_a_block(
        "    fn jobs(jobs: &mut Jobs) {\n        if a() {\n            #[cfg(a)]\n            // jobs-inject\n            jobs.register::<A>();\n        }\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        if a() {\n        jobs.register::<B>();\n            #[cfg(a)]\n            // jobs-inject\n            jobs.register::<A>();\n        }\n    }\n"
    )]
    #[case::marker_in_a_chain(
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<A>()\n            // jobs-inject\n            .register::<C>();\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<B>();\n        jobs.register::<A>()\n            // jobs-inject\n            .register::<C>();\n    }\n"
    )]
    #[case::marker_after_a_tail(
        "    fn jobs(jobs: &mut Jobs) {\n        more::jobs(jobs)\n        // jobs-inject\n    }\n",
        "    fn jobs(jobs: &mut Jobs) {\n        more::jobs(jobs);\n        jobs.register::<B>();\n        // jobs-inject\n    }\n"
    )]
    #[case::missing(
        "    fn app_name() {}\n",
        "    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {\n        jobs.register::<B>();\n    }\n\n    fn app_name() {}\n"
    )]
    #[case::nothing_there(
        "",
        "    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {\n        jobs.register::<B>();\n    }\n"
    )]
    fn a_job_goes_into_hooks_jobs(#[case] before: &str, #[case] after: &str) {
        let app = |body| format!("impl loco_rs::app::Hooks for App {{\n{body}}}\n");
        assert_eq!(
            added(&app(before), "jobs", "jobs.register::<B>();"),
            app(after)
        );
    }

    #[test]
    fn paths_keep_their_name_when_the_argument_has_another() {
        assert_eq!(
            rename_local(
                "tasks.register(crate::tasks::a::A, tasks::b, \"tasks\")",
                "tasks",
                "t"
            ),
            "t.register(crate::tasks::a::A, tasks::b, \"tasks\")"
        );
    }

    #[rstest]
    #[case::marker(
        "migrations!(crate = o;\n    m1,\n    // inject-above\n);\n",
        "migrations!(crate = o;\n    m1,\n    m2,\n    // inject-above\n);\n"
    )]
    #[case::no_marker(
        "a::migrations!(crate = o;\n    m1,\n);\n",
        "a::migrations!(crate = o;\n    m1,\n    m2,\n);\n"
    )]
    #[case::no_comma(
        "migrations!(\n    m1 // one\n);\n",
        "migrations!(\n    m1, // one\n    m2,\n);\n"
    )]
    #[case::one_line(
        "migrations!(crate = o; m1);\n",
        "migrations!(crate = o; m1,\n    m2,\n);\n"
    )]
    #[case::empty("migrations![];\n", "migrations![\n    m2,\n];\n")]
    fn a_migration_goes_last(#[case] before: &str, #[case] after: &str) {
        assert_eq!(added(before, "migrations", "    m2,"), after);
    }

    #[test]
    fn an_attribute_goes_above_the_struct_below_the_others() {
        assert_eq!(
            added(
                "/// A post.\n#[model]\npub(crate)\nstruct Post { id: Id<Self> }\n",
                "struct Post",
                "#[has_many(comments: Comment)]"
            ),
            "/// A post.\n#[model]\n#[has_many(comments: Comment)]\npub(crate)\nstruct Post { id: Id<Self> }\n"
        );
    }

    const CFGS: [&str; 2] = [
        "#[cfg(feature = \"admin\")]",
        "#[cfg(not(feature = \"admin\"))]",
    ];

    /// The two items, each for one `#[cfg(..)]`.
    fn variants(first: &str, second: &str) -> String {
        format!("{}\n{first}\n{}\n{second}", CFGS[0], CFGS[1])
    }

    #[test]
    fn a_job_goes_into_every_variant_of_the_hooks() {
        let empty = "impl Hooks for App {\n}\n";
        let listed = "impl Hooks for App {\n    fn jobs(j: &mut Jobs) {\n        j.register::<A>();\n    }\n}\n";
        assert_eq!(
            added(&variants(empty, listed), "jobs", "jobs.register::<B>();"),
            variants(
                "impl Hooks for App {\n    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {\n        jobs.register::<B>();\n    }\n}\n",
                "impl Hooks for App {\n    fn jobs(j: &mut Jobs) {\n        j.register::<A>();\n        j.register::<B>();\n    }\n}\n"
            )
        );
    }

    #[test]
    fn a_job_goes_into_every_variant_of_the_method() {
        let app = |first: &str, second: &str| {
            format!(
                "impl Hooks for App {{\n    {}\n    fn jobs(jobs: &mut Jobs) {first}\n    {}\n    fn jobs(jobs: &mut Jobs) {second}\n}}\n",
                CFGS[0], CFGS[1]
            )
        };
        let one = "{\n        jobs.register::<B>();\n    }";
        assert_eq!(
            added(&app("{}", "{}"), "jobs", "jobs.register::<B>();"),
            app(one, one)
        );
    }

    #[test]
    fn a_method_goes_into_every_variant_of_the_hooks() {
        let before = "impl Hooks for App {\n}\n";
        let after = "impl Hooks for App {\n    fn new() {}\n}\n";
        assert_eq!(
            added(&variants(before, before), "hooks", "fn new() {}"),
            variants(after, after)
        );
    }

    #[test]
    fn a_migration_goes_into_every_variant_of_the_list() {
        assert_eq!(
            added(
                &variants("migrations!(\n    m1,\n);\n", "migrations!(\n    m0,\n);\n"),
                "migrations",
                "m2,"
            ),
            variants(
                "migrations!(\n    m1,\n    m2,\n);\n",
                "migrations!(\n    m0,\n    m2,\n);\n"
            )
        );
    }

    #[test]
    fn an_attribute_goes_above_every_variant_of_the_struct() {
        assert_eq!(
            added(
                &variants("struct Post { a: u8 }\n", "struct Post;\n"),
                "struct Post",
                "#[has_many(comments: Comment)]"
            ),
            variants(
                "#[has_many(comments: Comment)]\nstruct Post { a: u8 }\n",
                "#[has_many(comments: Comment)]\nstruct Post;\n"
            )
        );
    }

    #[rstest]
    #[case("jobs", "impl Hooks for App {}")]
    #[case("hooks", "impl Hooks for App {}")]
    #[case("migrations", "migrations!(m1);")]
    #[case("struct Post", "struct Post;")]
    fn one_in_each_of_two_modules_is_refused(#[case] place: &str, #[case] item: &str) {
        let source = format!(
            "mod a {{\n    /// One.\n    {item}\n}}\nmod b {{\n    /// Two.\n    {item}\n}}\n"
        );
        let err = add(&source, &place.parse().unwrap(), "x").unwrap_err();
        assert!(err.contains("lines 3 and 7"), "{err}");
    }

    #[rstest]
    #[case("jobs")]
    #[case("hooks")]
    fn the_hooks_of_two_apps_are_refused(#[case] place: &str) {
        let source = "impl Hooks for App {}\nimpl Hooks for Admin {}\n";
        let err = add(source, &place.parse().unwrap(), "x").unwrap_err();
        assert!(err.contains("lines 1 and 2"), "{err}");
    }

    #[rstest]
    #[case("hooks", "impl Hooks for App {\n}\n", "fn new() {}")]
    #[case("migrations", "migrations!(\n    m1,\n);\n", "m2,")]
    #[case("struct Post", "struct Post;\n", "#[x]")]
    fn the_one_of_the_file_is_taken_before_one_of_a_module(
        #[case] place: &str,
        #[case] item: &str,
        #[case] content: &str,
    ) {
        let module = format!("mod a {{\n{item}}}\n");
        assert_eq!(
            added(&format!("{module}{item}"), place, content),
            format!("{module}{}", added(item, place, content))
        );
    }

    #[rstest]
    #[case("fn main() {}\n", "routes", "no `fn draw")]
    #[case("fn main() {}\n", "jobs", "no `impl Hooks")]
    #[case("fn main() {}\n", "migrations", "no `migrations!")]
    #[case("fn main() {}\n", "struct Post", "no `struct Post`")]
    #[case("fn main() {\n", "routes", "does not parse")]
    fn a_place_that_is_not_there_is_named(
        #[case] source: &str,
        #[case] place: &str,
        #[case] reason: &str,
    ) {
        let err = add(source, &place.parse().unwrap(), "x").unwrap_err();
        assert!(err.contains(reason), "{err}");
    }
}
