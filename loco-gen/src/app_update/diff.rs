//! A line diff: the unified form for `(d)iff`, conflict markers for `(m)erge`.

use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Same,
    Old,
    New,
}

/// Above this many cells the middle of the two files is shown as one change.
const LIMIT: usize = 16_000_000;

/// The edit script turning `old` into `new`, one entry per line.
fn script<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Op, &'a str)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let a = &old[head..old.len() - tail];
    let b = &new[head..new.len() - tail];

    let mut out: Vec<(Op, &str)> = old[..head].iter().map(|l| (Op::Same, *l)).collect();
    if (a.len() + 1).saturating_mul(b.len() + 1) > LIMIT {
        out.extend(a.iter().map(|l| (Op::Old, *l)));
        out.extend(b.iter().map(|l| (Op::New, *l)));
    } else {
        // Longest common subsequence, filled from the end.
        let width = b.len() + 1;
        let mut lcs = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                lcs[i * width + j] = if a[i] == b[j] {
                    lcs[(i + 1) * width + j + 1] + 1
                } else {
                    lcs[(i + 1) * width + j].max(lcs[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push((Op::Same, a[i]));
                i += 1;
                j += 1;
            } else if i < a.len()
                && (j == b.len() || lcs[(i + 1) * width + j] >= lcs[i * width + j + 1])
            {
                out.push((Op::Old, a[i]));
                i += 1;
            } else {
                out.push((Op::New, b[j]));
                j += 1;
            }
        }
    }
    out.extend(old[old.len() - tail..].iter().map(|l| (Op::Same, *l)));
    out
}

/// A unified diff with three lines of context; empty when the two are equal.
#[must_use]
pub fn unified(old: &str, new: &str, path: &str) -> String {
    const CONTEXT: usize = 3;
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let ops = script(&old_lines, &new_lines);
    let changed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (op, _))| *op != Op::Same)
        .map(|(i, _)| i)
        .collect();
    if changed.is_empty() {
        return String::new();
    }

    // Changes closer than twice the context share a hunk.
    let mut hunks: Vec<(usize, usize)> = Vec::new();
    for &at in &changed {
        let start = at.saturating_sub(CONTEXT);
        let end = (at + CONTEXT + 1).min(ops.len());
        match hunks.last_mut() {
            Some(last) if start <= last.1 => last.1 = end,
            _ => hunks.push((start, end)),
        }
    }

    let mut out = format!("--- {path} (yours)\n+++ {path} (loco)\n");
    for (start, end) in hunks {
        let before = |op: Op| ops[..start].iter().filter(|(o, _)| *o != op).count();
        let within = |op: Op| ops[start..end].iter().filter(|(o, _)| *o != op).count();
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            out,
            "@@ -{},{} +{},{} @@",
            before(Op::New) + 1,
            within(Op::New),
            before(Op::Old) + 1,
            within(Op::Old),
        );
        for (op, line) in &ops[start..end] {
            let sign = match op {
                Op::Same => ' ',
                Op::Old => '-',
                Op::New => '+',
            };
            let _ = writeln!(out, "{sign}{line}");
        }
    }
    out
}

/// `old` with every difference wrapped in conflict markers.
#[must_use]
pub fn conflict_markers(old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let ops = script(&old_lines, &new_lines);
    let mut out = String::new();
    let mut i = 0;
    while i < ops.len() {
        if ops[i].0 == Op::Same {
            out.push_str(ops[i].1);
            out.push('\n');
            i += 1;
            continue;
        }
        let end = i + ops[i..]
            .iter()
            .take_while(|(op, _)| *op != Op::Same)
            .count();
        let side = |want: Op| {
            ops[i..end]
                .iter()
                .filter(move |(op, _)| *op == want)
                .map(|(_, line)| format!("{line}\n"))
                .collect::<String>()
        };
        out.push_str("<<<<<<< yours\n");
        out.push_str(&side(Op::Old));
        out.push_str("=======\n");
        out.push_str(&side(Op::New));
        out.push_str(">>>>>>> loco\n");
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_files_have_no_diff() {
        assert_eq!(unified("a\nb\n", "a\nb\n", "f"), "");
        assert_eq!(conflict_markers("a\nb\n", "a\nb\n"), "a\nb\n");
    }

    #[test]
    fn a_change_is_a_hunk_with_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        assert_eq!(
            unified(old, new, "f"),
            "--- f (yours)\n+++ f (loco)\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n"
        );
    }

    #[test]
    fn additions_and_removals_keep_both_sides() {
        assert_eq!(
            conflict_markers("a\nmine\nc\n", "a\nc\nd\n"),
            "a\n<<<<<<< yours\nmine\n=======\n>>>>>>> loco\nc\n<<<<<<< yours\n=======\nd\n\
             >>>>>>> loco\n"
        );
    }
}
