//! Rails `references_values` and `eager_loading?`: the tables a relation refers to, and whether an `includes(..)`
//! include must therefore be read through a join.
//!
//! A table is referenced by `references(..)`, by a typed condition (`where` / `having`) or order term on a column of
//! another table, and by a raw order text that starts with `table.` (Rails `extract_table_name_from`:
//! `/^\W?(\w+)\W?\./`; a text such as `"a.x, b.y"` names its first table only and `"foo(a.x)"` none). A raw `where`
//! string names none, as in Rails.

use crate::ast::{Node, OrderAst, SelectAst};

/// The table a raw order text starts with (Rails `extract_table_name_from`).
pub fn text_table(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    for lead in [false, true] {
        let mut i = usize::from(lead);
        if lead && chars.first().is_none_or(|c| word(*c)) {
            continue;
        }
        let start = i;
        while chars.get(i).is_some_and(|c| word(*c)) {
            i += 1;
        }
        if i == start {
            continue;
        }
        let name: String = chars[start..i].iter().collect();
        if chars.get(i) == Some(&'.') {
            return Some(name);
        }
        if chars.get(i).is_some_and(|c| !word(*c)) && chars.get(i + 1) == Some(&'.') {
            return Some(name);
        }
    }
    None
}

fn columns(n: &Node, out: &mut Vec<&'static str>) {
    match n {
        Node::Column { table, .. } => out.push(table),
        Node::Binary(a, _, b) => {
            columns(a, out);
            columns(b, out);
        }
        Node::Logic(long) => long.items.iter().for_each(|n| columns(n, out)),
        Node::Not(a)
        | Node::BitNot(a)
        | Node::Prefix(_, a)
        | Node::IsNull(a)
        | Node::IsNotNull(a)
        | Node::Keyed(a, _)
        | Node::Aliased(a, _)
        | Node::Cast(a, _)
        | Node::Collate(a, _) => columns(a, out),
        Node::In { expr, list, .. } => {
            columns(expr, out);
            for n in list {
                columns(n, out);
            }
        }
        Node::Between { expr, low, high } => {
            columns(expr, out);
            columns(low, out);
            columns(high, out);
        }
        Node::Like { expr, pattern, .. } | Node::Regexp { expr, pattern, .. } => {
            columns(expr, out);
            columns(pattern, out);
        }
        Node::StartsWith { expr, .. }
        | Node::EndsWith { expr, .. }
        | Node::Contains { expr, .. } => {
            columns(expr, out);
        }
        Node::Func(_, args) => args.iter().for_each(|n| columns(n, out)),
        _ => {}
    }
}

fn order(list: &[OrderAst], owner: &str, out: &mut Vec<String>) {
    for term in list {
        match &term.expr {
            Node::Fragment { text, .. } if term.bare => out.extend(text_table(text)),
            Node::Column { table, .. } if *table != owner => out.push((*table).to_owned()),
            _ => {}
        }
    }
}

/// Rails `references_values`: the tables named with `references`, then those the conditions, `HAVING` and order name.
pub fn values(ast: &SelectAst) -> Vec<String> {
    let mut out: Vec<String> = ast.references.clone();
    let mut tables = Vec::new();
    for node in [&ast.filter, &ast.having].into_iter().flatten() {
        columns(node, &mut tables);
    }
    out.extend(
        tables
            .into_iter()
            .filter(|t| *t != ast.table)
            .map(str::to_owned),
    );
    order(&ast.order, ast.table, &mut out);
    let mut seen = Vec::new();
    out.retain(|t| {
        let fresh = !seen.contains(t);
        seen.push(t.clone());
        fresh
    });
    out
}

/// Rails `tables_in_string`: the lower-cased words a SQL text follows with a `.` (`/[a-zA-Z_][.\w]+(?=.?\.)/`), once each, without
/// `raw_sql_`.
pub fn tables_in_string(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            // `[a-zA-Z_][.\w]+` is greedy and then backs off until `.?\.` follows: take the longest run and try each end.
            let mut end = i + 1;
            while end < chars.len()
                && (chars[end] == '.' || chars[end].is_alphanumeric() || chars[end] == '_')
            {
                end += 1;
            }
            let mut found = None;
            let mut stop = end;
            while stop > i + 1 {
                let follows = chars.get(stop) == Some(&'.')
                    || (chars.get(stop).is_some() && chars.get(stop + 1) == Some(&'.'));
                if follows {
                    found = Some(stop);
                    break;
                }
                stop -= 1;
            }
            match found {
                Some(stop) => {
                    let word: String = chars[i..stop]
                        .iter()
                        .collect::<String>()
                        .to_ascii_lowercase();
                    if word != "raw_sql_" && !out.contains(&word) {
                        out.push(word);
                    }
                    i = stop;
                }
                None => i = end,
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Rails `references_eager_loaded_tables?`: a referenced table that is neither the model's own nor one `joins` reads
/// (a typed join, or a table a join text names).
pub fn names_unjoined_table(ast: &SelectAst) -> bool {
    let text_joined: Vec<String> = ast
        .raw_joins
        .iter()
        .flat_map(|j| tables_in_string(j))
        .collect();
    values(ast).iter().any(|t| {
        t != ast.table
            && !ast
                .joins
                .iter()
                .any(|j| j.alias.unwrap_or(j.table) == t.as_str())
            && !text_joined.contains(t)
    })
}
