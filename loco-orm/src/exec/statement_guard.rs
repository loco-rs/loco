//! What a protected pinned transaction accepts.
//!
//! The database is what keeps a [`Protection::ReadOnly`] transaction from writing: its SQLite
//! connection is opened read-only, its PostgreSQL transaction is `READ ONLY` and has run a query,
//! after which the server refuses to change that. The guard covers what the database would still
//! do inside such a transaction: end it, change the session, or call a function whose effect a
//! rollback does not undo. It reads every statement with a tokenizer and lets through the kinds it
//! knows; anything else is refused. After each statement it asks the database whether the
//! transaction is still the one it opened, and refuses all further work when it is not.

use std::collections::{BTreeSet, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex as StdMutex;

use super::{lock, plain, Dialect};
use crate::ast::Statement;
use crate::driver;
use crate::error::{Error, Result};
use crate::types::{Bind, Element};

/// What a protected pinned database may do; see [`Db::pinned_protected`](super::Db::pinned_protected).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    /// The database refuses every write.
    ReadOnly,
    /// Rows and tables can be changed; the transaction is rolled back at the end.
    Sandbox,
}

/// Statements that only read.
const READS: [&str; 5] = ["select", "with", "values", "table", "show"];

/// Statements a sandbox also takes: a rollback undoes them.
const SANDBOX_WRITES: [&str; 6] = ["insert", "update", "delete", "merge", "replace", "truncate"];

/// `CREATE`, `ALTER` and `DROP` of these objects. Functions, triggers and rules are left out: they
/// would run code the guard has not seen.
const SANDBOX_OBJECTS: [&str; 5] = ["table", "index", "view", "type", "sequence"];

/// Words between `CREATE` and the object.
const OBJECT_MODIFIERS: [&str; 7] = [
    "or",
    "replace",
    "temp",
    "temporary",
    "unlogged",
    "unique",
    "materialized",
];

/// Statements that steer the transaction or the session; only the wording of the refusal uses this.
const CONTROL: [&str; 12] = [
    "begin",
    "start",
    "commit",
    "end",
    "rollback",
    "abort",
    "savepoint",
    "release",
    "set",
    "reset",
    "prepare",
    "discard",
];

/// The options of `EXPLAIN (..)`.
const EXPLAIN_OPTIONS: [&str; 11] = [
    "analyze",
    "verbose",
    "costs",
    "settings",
    "generic_plan",
    "buffers",
    "serialize",
    "wal",
    "timing",
    "summary",
    "memory",
];

/// SQLite pragmas that read, whatever their argument.
const PRAGMA_READS: [&str; 10] = [
    "table_info",
    "table_xinfo",
    "table_list",
    "index_list",
    "index_info",
    "index_xinfo",
    "foreign_key_list",
    "foreign_key_check",
    "integrity_check",
    "quick_check",
];

/// SQLite pragmas that read when they are given no value.
const PRAGMA_READS_BARE: [&str; 20] = [
    "application_id",
    "auto_vacuum",
    "busy_timeout",
    "cache_size",
    "collation_list",
    "compile_options",
    "data_version",
    "database_list",
    "encoding",
    "foreign_keys",
    "freelist_count",
    "function_list",
    "journal_mode",
    "module_list",
    "page_count",
    "page_size",
    "pragma_list",
    "query_only",
    "schema_version",
    "user_version",
];

/// Volatile functions of PostgreSQL's own catalog that change nothing. Those that read any file
/// or folder of the server (`pg_read_file`, `pg_ls_dir`) are not here: what they return is not the
/// database's.
const PG_HARMLESS: [&str; 86] = [
    "amvalidate",
    "array_sample",
    "array_shuffle",
    "bernoulli",
    "clock_timestamp",
    "current_query",
    "currval",
    "gen_random_uuid",
    "lastval",
    "pg_blocking_pids",
    "pg_collation_actual_version",
    "pg_control_checkpoint",
    "pg_control_init",
    "pg_control_recovery",
    "pg_control_system",
    "pg_current_logfile",
    "pg_current_wal_flush_lsn",
    "pg_current_wal_insert_lsn",
    "pg_current_wal_lsn",
    "pg_database_collation_actual_version",
    "pg_database_size",
    "pg_get_backend_memory_contexts",
    "pg_get_multixact_members",
    "pg_get_shmem_allocations",
    "pg_get_wal_replay_pause_state",
    "pg_get_wal_resource_managers",
    "pg_hba_file_rules",
    "pg_ident_file_mappings",
    "pg_index_column_has_property",
    "pg_indexes_size",
    "pg_is_in_recovery",
    "pg_is_wal_replay_paused",
    "pg_jit_available",
    "pg_last_committed_xact",
    "pg_last_wal_receive_lsn",
    "pg_last_wal_replay_lsn",
    "pg_last_xact_replay_timestamp",
    "pg_lock_status",
    "pg_ls_archive_statusdir",
    "pg_ls_logdir",
    "pg_ls_logicalmapdir",
    "pg_ls_logicalsnapdir",
    "pg_ls_replslotdir",
    "pg_ls_tmpdir",
    "pg_ls_waldir",
    "pg_notification_queue_usage",
    "pg_partition_ancestors",
    "pg_partition_tree",
    "pg_prepared_xact",
    "pg_relation_size",
    "pg_replication_origin_progress",
    "pg_safe_snapshot_blocking_pids",
    "pg_sequence_last_value",
    "pg_show_all_file_settings",
    "pg_show_replication_origin_status",
    "pg_stat_file",
    "pg_stat_get_io",
    "pg_stat_get_recovery_prefetch",
    "pg_stat_get_xact_blocks_fetched",
    "pg_stat_get_xact_blocks_hit",
    "pg_stat_get_xact_function_calls",
    "pg_stat_get_xact_function_self_time",
    "pg_stat_get_xact_function_total_time",
    "pg_stat_get_xact_numscans",
    "pg_stat_get_xact_tuples_deleted",
    "pg_stat_get_xact_tuples_fetched",
    "pg_stat_get_xact_tuples_hot_updated",
    "pg_stat_get_xact_tuples_inserted",
    "pg_stat_get_xact_tuples_newpage_updated",
    "pg_stat_get_xact_tuples_returned",
    "pg_stat_get_xact_tuples_updated",
    "pg_stat_have_stats",
    "pg_table_size",
    "pg_tablespace_size",
    "pg_total_relation_size",
    "pg_xact_commit_timestamp",
    "pg_xact_commit_timestamp_origin",
    "pg_xact_status",
    "random",
    "random_normal",
    "system",
    "timeofday",
    "txid_status",
    "uuid_generate_v4",
    "uuidv4",
    "uuidv7",
];

/// Locks that end with the transaction, as those on rows do. A sandbox takes them; the lock is held
/// until it is rolled back.
const PG_SANDBOX_LOCKS: [&str; 4] = [
    "pg_advisory_xact_lock",
    "pg_advisory_xact_lock_shared",
    "pg_try_advisory_xact_lock",
    "pg_try_advisory_xact_lock_shared",
];

/// Functions of PostgreSQL and its extensions that are declared stable and run the SQL, read the
/// relations or check the type they are given as text or by number. What they reach is in no name of
/// the statement, so it cannot be looked up: a view, a policy or a domain can call any function.
const PG_RUNS_TEXT: [&str; 20] = [
    "array_in",
    "connectby",
    "crosstab",
    "crosstab2",
    "crosstab3",
    "crosstab4",
    "crosstab_hash",
    "database_to_xml",
    "database_to_xml_and_xmlschema",
    "domain_in",
    "multirange_in",
    "pg_input_error_info",
    "pg_input_is_valid",
    "range_in",
    "record_in",
    "schema_to_xml",
    "schema_to_xml_and_xmlschema",
    "table_to_xml",
    "table_to_xml_and_xmlschema",
    "xpath_table",
];

/// Functions of PostgreSQL that are declared stable and use up a transaction id, which a rollback
/// does not give back.
const PG_TAKES_ID: [&str; 2] = ["pg_current_xact_id", "txid_current"];

/// SQLite functions not marked deterministic that change nothing.
const SQLITE_HARMLESS: [&str; 51] = [
    "avg",
    "bm25",
    "changes",
    "count",
    "cume_dist",
    "current_date",
    "current_time",
    "current_timestamp",
    "date",
    "datetime",
    "dense_rank",
    "first_value",
    "fts5_get_locale",
    "fts5_insttoken",
    "fts5_locale",
    "group_concat",
    "highlight",
    "julianday",
    "lag",
    "last_insert_rowid",
    "last_value",
    "lead",
    "match",
    "matchinfo",
    "max",
    "min",
    "nth_value",
    "ntile",
    "offsets",
    "percent_rank",
    "random",
    "randomblob",
    "rank",
    "row_number",
    "rtreecheck",
    "rtreedepth",
    "rtreenode",
    "snippet",
    "sqlite_compileoption_get",
    "sqlite_compileoption_used",
    "sqlite_offset",
    "sqlite_source_id",
    "sqlite_version",
    "strftime",
    "string_agg",
    "sum",
    "time",
    "timediff",
    "total",
    "total_changes",
    "unixepoch",
];

/// Counts a name's uses that must be refused: a volatile function outside `pg_catalog`, or one in
/// it that is not known to be harmless. The C libraries of `pgcrypto` and `uuid-ossp` only compute,
/// so their functions do not count; a function from a library is a superuser's to declare.
const PG_FUNCTIONS: &str = "SELECT p.proname::pg_catalog.text, \
    pg_catalog.bool_or(f.volatile)::pg_catalog.text, \
    pg_catalog.bool_or(f.volatile AND n.nspname <> 'pg_catalog')::pg_catalog.text, \
    pg_catalog.bool_or(f.volatile AND p.pronargs >= 1 AND \
    p.pronargs - p.pronargdefaults <= 1 AND t.typtype IN ('c', 'd', 'p'))::pg_catalog.text \
    FROM pg_catalog.pg_proc p \
    CROSS JOIN LATERAL (SELECT p.provolatile = 'v' AND NOT (p.prolang = 13 AND \
    coalesce(p.probin IN ('$libdir/pgcrypto', '$libdir/uuid-ossp'), false)) AS volatile) f \
    JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace \
    LEFT JOIN pg_catalog.pg_type t ON t.oid = p.proargtypes[0] \
    WHERE p.proname::pg_catalog.text = ANY ($1) GROUP BY p.proname";

/// What runs when a statement names something: the text of a view, the function behind an operator.
/// Each row is a name and a text in SQL, whose own names are looked up in turn. `$1` holds the
/// names, each after a letter: see [`Names::tags`].
///
/// A row without a text is a foreign table, or a table with one among its partitions or children:
/// what reading it runs is on another server.
///
/// Inside a view the policies of a table hold for the view's owner, whoever reads it, unless the view
/// is a `security_invoker` one: those of a table it reads are looked up with the view.
///
/// Objects made by users have an oid of 16384 or more. PostgreSQL's own do not call theirs.
const PG_DEFINITIONS: &str = "WITH tag AS (SELECT $1::pg_catalog.text[] AS s, \
    ARRAY(SELECT pg_catalog.substr(t.name, 3)::pg_catalog.name \
    FROM pg_catalog.unnest($1::pg_catalog.text[]) AS t(name) WHERE t.name LIKE 'n:%') AS named), \
    used AS MATERIALIZED (SELECT a.atttypid AS type FROM pg_catalog.pg_class c \
    JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid \
    WHERE c.relname = ANY ((SELECT named FROM tag)::pg_catalog.name[]) AND a.atttypid >= 16384), \
    called AS NOT MATERIALIZED (SELECT p.oid, pg_catalog.quote_ident(p.proname) || '(' AS text \
    FROM pg_catalog.pg_proc p) \
    \
    SELECT c.relname::pg_catalog.text, pg_catalog.pg_get_viewdef(c.oid) \
    FROM pg_catalog.pg_class c, tag \
    WHERE c.oid >= 16384 AND c.relkind = 'v' AND 'n:' || c.relname = ANY (tag.s) \
    \
    UNION ALL SELECT c.relname::pg_catalog.text, pg_catalog.pg_get_expr(l.polqual, l.polrelid) \
    FROM pg_catalog.pg_policy l JOIN pg_catalog.pg_class c ON c.oid = l.polrelid, tag \
    WHERE 'n:' || c.relname = ANY (tag.s) AND l.polqual IS NOT NULL \
    AND pg_catalog.row_security_active(c.oid) \
    \
    UNION ALL SELECT v.relname::pg_catalog.text, pg_catalog.pg_get_expr(l.polqual, l.polrelid) \
    FROM pg_catalog.pg_class v JOIN pg_catalog.pg_rewrite w ON w.ev_class = v.oid \
    JOIN pg_catalog.pg_depend d ON d.objid = w.oid \
    AND d.classid = 'pg_catalog.pg_rewrite'::pg_catalog.regclass \
    AND d.refclassid = 'pg_catalog.pg_class'::pg_catalog.regclass \
    JOIN pg_catalog.pg_class c ON c.oid = d.refobjid AND c.relrowsecurity \
    JOIN pg_catalog.pg_policy l ON l.polrelid = c.oid AND l.polqual IS NOT NULL \
    JOIN pg_catalog.pg_roles o ON o.oid = v.relowner, tag \
    WHERE v.relkind = 'v' AND 'n:' || v.relname = ANY (tag.s) \
    AND (pg_catalog.array_to_string(v.reloptions, ',') LIKE '%security_invoker%' \
    OR NOT (o.rolsuper OR o.rolbypassrls OR (NOT c.relforcerowsecurity \
    AND pg_catalog.pg_has_role(v.relowner, c.relowner, 'USAGE')))) \
    \
    UNION ALL SELECT o.oprname::pg_catalog.text, f.text \
    FROM pg_catalog.pg_operator o JOIN called f ON f.oid = o.oprcode, tag \
    WHERE o.oid >= 16384 AND EXISTS (SELECT 1 FROM pg_catalog.unnest(tag.s) AS t(run) \
    WHERE (t.run LIKE 'q:%' OR (t.run LIKE 'o:%' AND pg_catalog.pg_operator_is_visible(o.oid))) \
    AND pg_catalog.strpos(t.run, o.oprname::pg_catalog.text) > 0) \
    \
    UNION ALL SELECT t.typname::pg_catalog.text, f.text \
    FROM pg_catalog.pg_cast k JOIN called f ON f.oid = k.castfunc \
    JOIN pg_catalog.pg_type s ON s.oid = k.castsource \
    JOIN pg_catalog.pg_type t ON t.oid = k.casttarget, tag \
    WHERE k.oid >= 16384 AND ('n:' || s.typname = ANY (tag.s) OR 'n:' || t.typname = ANY (tag.s) \
    OR (s.oid < 16384 AND t.oid < 16384 \
    AND CASE k.castcontext WHEN 'i' THEN 'i:' ELSE 'c:' END = ANY (tag.s)) \
    OR s.oid IN (SELECT type FROM used) OR t.oid IN (SELECT type FROM used)) \
    \
    UNION ALL SELECT p.proname::pg_catalog.text, f.text \
    FROM pg_catalog.pg_aggregate a JOIN pg_catalog.pg_proc p ON p.oid = a.aggfnoid \
    JOIN called f ON f.oid IN (a.aggtransfn, a.aggfinalfn, a.aggcombinefn, a.aggserialfn, \
    a.aggdeserialfn, a.aggmtransfn, a.aggminvtransfn, a.aggmfinalfn), tag \
    WHERE p.oid >= 16384 AND 'f:' || p.proname = ANY (tag.s) \
    \
    UNION ALL SELECT p.proname::pg_catalog.text, pg_catalog.pg_get_expr(p.proargdefaults, 0) \
    FROM pg_catalog.pg_proc p, tag \
    WHERE p.oid >= 16384 AND p.proargdefaults IS NOT NULL AND 'f:' || p.proname = ANY (tag.s) \
    \
    UNION ALL SELECT p.proname::pg_catalog.text, pg_catalog.quote_ident(u.typname) \
    FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_type u ON u.oid = p.prorettype \
    OR u.oid = ANY (p.proargtypes) OR u.oid = ANY (p.proallargtypes), tag \
    WHERE p.oid >= 16384 AND u.oid >= 16384 AND 'f:' || p.proname = ANY (tag.s) \
    \
    UNION ALL SELECT t.typname::pg_catalog.text, pg_catalog.pg_get_constraintdef(c.oid) \
    FROM pg_catalog.pg_constraint c JOIN pg_catalog.pg_type t ON t.oid = c.contypid, tag \
    WHERE c.oid >= 16384 AND c.contype = 'c' AND 'n:' || t.typname = ANY (tag.s) \
    \
    UNION ALL SELECT t.typname::pg_catalog.text, pg_catalog.quote_ident(u.typname) \
    FROM pg_catalog.pg_type t LEFT JOIN pg_catalog.pg_range r ON r.rngtypid = t.oid \
    JOIN pg_catalog.pg_type u ON u.oid IN (t.typbasetype, t.typelem, r.rngsubtype), tag \
    WHERE t.oid >= 16384 AND u.oid >= 16384 AND 'n:' || t.typname = ANY (tag.s) \
    \
    UNION ALL SELECT c.relname::pg_catalog.text, pg_catalog.quote_ident(u.typname) \
    FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
    JOIN pg_catalog.pg_type u ON u.oid = a.atttypid, tag \
    WHERE c.oid >= 16384 AND u.oid >= 16384 AND a.attnum > 0 \
    AND ((c.relkind = 'c' AND 'n:' || c.relname = ANY (tag.s)) OR 'r:' || c.relname = ANY (tag.s)) \
    \
    UNION ALL (WITH RECURSIVE far (id) AS (SELECT ftrelid FROM pg_catalog.pg_foreign_table \
    UNION SELECT i.inhparent FROM pg_catalog.pg_inherits i JOIN far ON i.inhrelid = far.id) \
    SELECT c.relname::pg_catalog.text, NULL FROM pg_catalog.pg_class c \
    JOIN far ON c.oid = far.id, tag WHERE 'n:' || c.relname = ANY (tag.s))";

/// The state of the pinned transaction: whose it is, when it began, and whether it can write.
const PG_STATE: &str = "SELECT pg_catalog.concat_ws(' ', pg_catalog.pg_backend_pid(), \
    pg_catalog.transaction_timestamp(), \
    pg_catalog.current_setting('transaction_read_only')), \
    pg_catalog.current_setting('standard_conforming_strings')";

/// One token of a statement. White space and comments are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A name or keyword, folded as the database folds it.
    Word {
        name: String,
        quoted: bool,
    },
    /// A string literal and, for SQLite, where one can name a function, its text.
    Text(String),
    Number,
    /// A placeholder.
    Param,
    Symbol(char),
}

/// Reads one statement the way the database's own lexer does. What the two could read differently
/// is an error, not a guess.
struct Lexer<'a> {
    sql: &'a str,
    at: usize,
    dialect: Dialect,
    /// PostgreSQL's `standard_conforming_strings`: a backslash in `'..'` is a plain character.
    plain_strings: bool,
}

const fn starts_name(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

const fn in_name(c: char) -> bool {
    starts_name(c) || c.is_ascii_digit() || c == '$'
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.sql[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> String {
        let taken: String = self.rest().chars().take_while(|c| keep(*c)).collect();
        self.at += taken.len();
        taken
    }

    fn block_comment(&mut self) -> std::result::Result<(), String> {
        let nested = self.dialect == Dialect::Postgres;
        let mut depth = 0_usize;
        loop {
            if self.rest().starts_with("/*") && (depth == 0 || nested) {
                depth += 1;
                self.at += 2;
            } else if self.rest().starts_with("*/") {
                depth -= 1;
                self.at += 2;
                if depth == 0 {
                    return Ok(());
                }
            } else {
                let Some(c) = self.peek() else {
                    return Err("a comment is not closed".into());
                };
                self.at += c.len_utf8();
            }
        }
    }

    /// The text up to the closing `quote`; a doubled one stands for itself.
    fn quoted(&mut self, quote: char, escapes: bool) -> std::result::Result<String, String> {
        self.at += 1;
        let mut text = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err("a quote is not closed".into());
            };
            self.at += c.len_utf8();
            if c == quote {
                if self.peek() != Some(quote) {
                    return Ok(text);
                }
                self.at += 1;
            } else if c == '\\' && escapes {
                let Some(next) = self.peek() else {
                    return Err("a quote is not closed".into());
                };
                self.at += next.len_utf8();
            }
            text.push(c);
        }
    }

    fn string(&mut self) -> std::result::Result<Token, String> {
        let text = self.quoted('\'', false)?;
        if self.dialect == Dialect::Postgres && !self.plain_strings && text.contains('\\') {
            return Err(
                "a backslash in a string is ambiguous while standard_conforming_strings is off"
                    .into(),
            );
        }
        Ok(Token::Text(text))
    }

    fn dollar_quoted(&mut self) -> std::result::Result<Option<Token>, String> {
        let rest = self.rest();
        let tag: String = rest[1..]
            .chars()
            .take_while(|c| in_name(*c) && *c != '$')
            .collect();
        if !rest[1 + tag.len()..].starts_with('$')
            || tag.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            return Ok(None);
        }
        let mark = format!("${tag}$");
        let Some(end) = rest[mark.len()..].find(&mark) else {
            return Err("a dollar quote is not closed".into());
        };
        self.at += mark.len() * 2 + end;
        Ok(Some(Token::Text(String::new())))
    }

    fn number(&mut self) -> std::result::Result<Token, String> {
        let rest = self.rest();
        let radix = rest.starts_with('0') && rest[1..].starts_with(['x', 'X', 'o', 'O', 'b', 'B']);
        if radix {
            self.at += 2;
            self.take_while(|c| c.is_ascii_hexdigit() || c == '_');
        } else {
            let digits = |c: char| c.is_ascii_digit() || c == '_';
            self.take_while(digits);
            if self.peek() == Some('.') {
                self.at += 1;
                self.take_while(digits);
            }
            let exponent = self.rest().strip_prefix(['e', 'E']).is_some_and(|r| {
                r.strip_prefix(['+', '-'])
                    .unwrap_or(r)
                    .starts_with(|c: char| c.is_ascii_digit())
            });
            if exponent {
                self.at += 2;
                self.take_while(digits);
            }
        }
        if self.peek().is_some_and(in_name) {
            return Err("a number runs into a name; put a space between them".into());
        }
        Ok(Token::Number)
    }

    fn word(&mut self) -> std::result::Result<Token, String> {
        let raw = self.take_while(in_name);
        let name = raw.to_ascii_lowercase();
        if self.dialect == Dialect::Postgres {
            if self.peek() == Some('\'') && name == "e" {
                let text = self.quoted('\'', true)?;
                // The next literal could continue this one, backslashes and all.
                let end = self.at;
                if self.next()?.is_some_and(|t| matches!(t, Token::Text(_))) {
                    return Err("write a string with escapes as one literal".into());
                }
                self.at = end;
                return Ok(Token::Text(text));
            }
            if name == "u" && self.rest().starts_with('&') {
                if self.rest().starts_with("&\"") {
                    return Err("write the name without Unicode escapes".into());
                }
                if self.rest().starts_with("&'") {
                    self.at += 1;
                    return self.string();
                }
            }
        }
        Ok(Token::Word {
            name,
            quoted: false,
        })
    }

    fn name(&mut self, close: char) -> std::result::Result<Token, String> {
        let name = if close == ']' {
            let Some(end) = self.rest().find(']') else {
                return Err("a quote is not closed".into());
            };
            let name = self.rest()[1..end].to_owned();
            self.at += end + 1;
            name
        } else {
            self.quoted(close, false)?
        };
        Ok(Token::Word {
            name: if self.dialect == Dialect::Sqlite {
                name.to_ascii_lowercase()
            } else {
                name
            },
            quoted: true,
        })
    }

    fn next(&mut self) -> std::result::Result<Option<Token>, String> {
        let sqlite = self.dialect == Dialect::Sqlite;
        loop {
            let Some(c) = self.peek() else {
                return Ok(None);
            };
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                self.at += 1;
                continue;
            }
            if self.rest().starts_with("--") {
                // PostgreSQL also ends the comment at a carriage return, SQLite does not.
                let end = self.rest().find(['\n', '\r']);
                if sqlite && end.is_some_and(|end| self.rest()[end..].starts_with('\r')) {
                    let line = self.rest().split('\n').next().unwrap_or_default();
                    if !line.trim_end_matches('\r').contains('\r') {
                        self.at += line.len();
                        continue;
                    }
                    return Err("a comment holds a carriage return".into());
                }
                self.at = end.map_or(self.sql.len(), |end| self.at + end);
                continue;
            }
            if self.rest().starts_with("/*") {
                self.block_comment()?;
                continue;
            }
            if c.is_control() || c == '\u{feff}' {
                return Err(format!("the character U+{:04X} is not allowed", c as u32));
            }
            let second = self.peek_second();
            let token = match c {
                '\'' => self.string()?,
                '"' => self.name('"')?,
                '`' if sqlite => self.name('`')?,
                '[' if sqlite => self.name(']')?,
                '0'..='9' => self.number()?,
                '.' if second.is_some_and(|c| c.is_ascii_digit()) => self.number()?,
                '$' if !sqlite => {
                    if let Some(token) = self.dollar_quoted()? {
                        token
                    } else {
                        self.at += 1;
                        if self.take_while(|c| c.is_ascii_digit()).is_empty()
                            || self.peek().is_some_and(in_name)
                        {
                            return Err("a stray `$`".into());
                        }
                        Token::Param
                    }
                }
                '?' | '$' | ':' | '@' | '#' if sqlite => {
                    self.at += 1;
                    self.take_while(|c| in_name(c) || c == ':');
                    if self.peek() == Some('(') {
                        return Err("a placeholder cannot take an argument".into());
                    }
                    Token::Param
                }
                c if starts_name(c) => self.word()?,
                c => {
                    self.at += c.len_utf8();
                    Token::Symbol(c)
                }
            };
            return Ok(Some(token));
        }
    }
}

/// The tokens of `sql`, which must be one statement; a `;` may end it.
fn tokens(
    sql: &str,
    dialect: Dialect,
    plain_strings: bool,
) -> std::result::Result<Vec<Token>, String> {
    if sql.contains('\0') {
        return Err("the character U+0000 is not allowed".into());
    }
    let mut lexer = Lexer {
        sql,
        at: 0,
        dialect,
        plain_strings,
    };
    let mut tokens = Vec::new();
    let mut ended = false;
    while let Some(token) = lexer.next()? {
        if token == Token::Symbol(';') {
            ended = true;
        } else if ended {
            return Err("send one statement at a time".into());
        } else {
            tokens.push(token);
        }
    }
    Ok(tokens)
}

fn keyword(tokens: &[Token], at: usize) -> Option<&str> {
    match tokens.get(at) {
        Some(Token::Word {
            name,
            quoted: false,
        }) => Some(name),
        _ => None,
    }
}

fn symbol(tokens: &[Token], at: usize, c: char) -> bool {
    tokens.get(at) == Some(&Token::Symbol(c))
}

fn pragma_reads(name: &str, bare: bool) -> bool {
    PRAGMA_READS.contains(&name) || (bare && PRAGMA_READS_BARE.contains(&name))
}

/// Whether the kind of statement `tokens` starts with is one the protection knows.
fn check_kind(
    tokens: &[Token],
    dialect: Dialect,
    protection: Protection,
) -> std::result::Result<(), String> {
    let mut at = 0;
    while symbol(tokens, at, '(') {
        at += 1;
    }
    let Some(word) = keyword(tokens, at) else {
        return Err("this is not a statement it knows".into());
    };
    if READS.contains(&word) {
        return Ok(());
    }
    if at == 0 {
        match (word, dialect) {
            ("explain", _) => return check_explained(tokens, dialect, protection),
            ("pragma", Dialect::Sqlite) => {
                let name_at = if symbol(tokens, 2, '.') { 3 } else { 1 };
                let reads = matches!(
                    tokens.get(name_at),
                    Some(Token::Word { name, .. })
                        if pragma_reads(name, tokens.len() == name_at + 1)
                );
                return if reads {
                    Ok(())
                } else {
                    Err("the session's settings cannot be changed from SQL".into())
                };
            }
            _ => {}
        }
        if protection == Protection::Sandbox {
            if SANDBOX_WRITES.contains(&word) {
                return Ok(());
            }
            if matches!(word, "create" | "alter" | "drop") {
                let object = (1..tokens.len())
                    .map(|at| keyword(tokens, at).unwrap_or_default())
                    .find(|word| !OBJECT_MODIFIERS.contains(word))
                    .unwrap_or_default();
                if SANDBOX_OBJECTS.contains(&object) {
                    return Ok(());
                }
                return Err(format!(
                    "a sandbox does not take `{} {}`",
                    word.to_uppercase(),
                    object.to_uppercase()
                ));
            }
        }
    }
    let shown = word.to_uppercase();
    Err(if CONTROL.contains(&word) {
        format!(
            "the session is one transaction; it cannot be ended or changed from SQL (`{shown}`)"
        )
    } else if protection == Protection::Sandbox {
        format!("a sandbox does not take `{shown}`")
    } else {
        format!("the session is read-only and `{shown}` is not a read")
    })
}

/// `EXPLAIN` runs or plans another statement, which must pass on its own.
fn check_explained(
    tokens: &[Token],
    dialect: Dialect,
    protection: Protection,
) -> std::result::Result<(), String> {
    let mut at = 1;
    if dialect == Dialect::Sqlite {
        if keyword(tokens, 1) == Some("query") && keyword(tokens, 2) == Some("plan") {
            at = 3;
        }
    } else if symbol(tokens, 1, '(')
        && keyword(tokens, 2).is_some_and(|w| w == "format" || EXPLAIN_OPTIONS.contains(&w))
    {
        at = tokens
            .iter()
            .position(|t| *t == Token::Symbol(')'))
            .map_or(tokens.len(), |close| close + 1);
    } else {
        while matches!(keyword(tokens, at), Some("analyze" | "verbose")) {
            at += 1;
        }
    }
    let explained = &tokens[at..];
    // PostgreSQL runs `EXPLAIN ANALYZE SELECT .. INTO` in a read-only transaction too.
    if protection == Protection::ReadOnly
        && (0..explained.len()).any(|at| keyword(explained, at) == Some("into"))
    {
        return Err("the session is read-only and `INTO` writes".into());
    }
    if keyword(explained, 0) == Some("explain") {
        return Err("`EXPLAIN` explains one statement".into());
    }
    check_kind(explained, dialect, protection)
}

/// The names a statement may call: every one before a `(`, and on PostgreSQL every one after a
/// `.`, since `row.f` calls `f(row)`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Names {
    called: BTreeSet<String>,
    dotted: BTreeSet<String>,
    /// Every other name on PostgreSQL: one may be a view, whose text calls functions too.
    others: BTreeSet<String>,
    /// The operators on PostgreSQL. Two with only a space between them are kept as one text.
    operators: BTreeSet<String>,
    /// Whether the statement turns a value into another type.
    casts: bool,
    /// Whether an operator is written with its schema.
    qualified: bool,
}

impl Names {
    /// What [`PG_DEFINITIONS`] looks for: `n:` and a name of any use, `f:` one that may be a
    /// function, `o:` operators, `q:` ones with a schema, `r:` a relation a row may be cast to,
    /// `c:` for any cast and `i:` for the casts `PostgreSQL` makes unasked.
    fn tags(&self, casts: bool) -> BTreeSet<String> {
        let tag = |letter: char| move |name: &String| format!("{letter}:{name}");
        let named = || self.others.union(&self.called);
        let mut tags: BTreeSet<String> = named().map(tag('n')).collect();
        tags.extend(self.called.union(&self.dotted).map(tag('f')));
        tags.extend(
            self.operators
                .iter()
                .map(tag(if self.qualified { 'q' } else { 'o' })),
        );
        if casts {
            tags.extend(named().map(tag('r')));
            tags.insert("c:".to_owned());
        }
        tags.insert("i:".to_owned());
        // What writes JSON uses the casts to it, also for a value inside another one.
        let mut functions = self.called.union(&self.dotted);
        if functions.any(|name| name.contains("json")) {
            tags.extend(["n:json".to_owned(), "n:jsonb".to_owned()]);
        }
        tags
    }
}

/// The operators a keyword stands for.
fn operators_of(keyword: &str) -> &'static [&'static str] {
    match keyword {
        "in" | "any" | "some" | "all" | "case" | "nullif" | "distinct" | "using" | "natural" => {
            &["=", "<>"]
        }
        "between" => &["<=", ">=", "<", ">"],
        "like" => &["~~", "!~~"],
        "ilike" => &["~~*", "!~~*"],
        "similar" => &["~", "!~"],
        _ => &[],
    }
}

/// Adds the operators of `tokens` to `found`, and whether there is a cast.
fn operators(tokens: &[Token], found: &mut Names) {
    let mut run = String::new();
    for at in 0..=tokens.len() {
        match tokens.get(at) {
            Some(Token::Symbol(c)) if "+-*/<>=~!@#%^&|`?".contains(*c) => {
                run.push(*c);
                continue;
            }
            Some(Token::Symbol(':')) if symbol(tokens, at + 1, ':') => found.casts = true,
            _ => {}
        }
        if let Some(word) = keyword(tokens, at) {
            found.casts |= word == "cast";
            found.qualified |= word == "operator";
            let implied = operators_of(word).iter().map(|op| (*op).to_owned());
            found.operators.extend(implied);
        }
        if !run.is_empty() {
            if run.contains("!=") {
                found.operators.insert(run.replace("!=", "<>"));
            }
            found.operators.insert(std::mem::take(&mut run));
        }
    }
    // `jsonb_populate_record` and its like make a row of a type without a cast.
    found.casts |= found
        .called
        .iter()
        .any(|name| name.contains("populate_record"));
}

fn names(tokens: &[Token], dialect: Dialect) -> std::result::Result<Names, String> {
    let mut found = Names::default();
    for (at, token) in tokens.iter().enumerate() {
        let called = symbol(tokens, at + 1, '(');
        let name = match (token, dialect) {
            (Token::Word { name, .. }, Dialect::Postgres) => {
                // An identifier is cut to 63 bytes, on a character boundary.
                let mut end = name.len().min(63);
                while !name.is_char_boundary(end) {
                    end -= 1;
                }
                name[..end].to_owned()
            }
            (Token::Word { name, .. }, _) => name.clone(),
            (Token::Text(name), Dialect::Sqlite) => name.to_ascii_lowercase(),
            _ => continue,
        };
        if dialect == Dialect::Sqlite {
            let bare = !called || symbol(tokens, at + 2, ')');
            let table = matches!(token, Token::Word { .. }) || called;
            if table
                && let Some(pragma) = name.strip_prefix("pragma_")
                && !pragma_reads(pragma, bare)
            {
                return Err(format!("`{name}` is not known to only read"));
            }
        }
        if called {
            found.called.insert(name);
        } else if dialect == Dialect::Postgres {
            if at > 0 && symbol(tokens, at - 1, '.') {
                found.dotted.insert(name.clone());
            }
            found.others.insert(name);
        }
    }
    // `CREATE TABLE .. AS EXECUTE` runs a statement prepared earlier on the connection.
    let runs_prepared = (1..tokens.len())
        .any(|at| keyword(tokens, at) == Some("execute") && keyword(tokens, at - 1) == Some("as"));
    if runs_prepared {
        return Err("a prepared statement cannot be run".into());
    }
    if dialect == Dialect::Postgres {
        operators(tokens, &mut found);
    }
    Ok(found)
}

/// The guard of one pinned transaction.
pub struct StatementGuard {
    protection: Protection,
    dialect: Dialect,
    /// The connection of an in-memory SQLite database, which has no other one to open read-only: it
    /// is held by `PRAGMA query_only`, which [`StatementGuard::lift`] takes back.
    query_only: bool,
    in_memory: bool,
    plain_strings: bool,
    /// [`PG_STATE`] when the transaction began.
    state: String,
    /// A statement went out and the transaction has not been looked at since.
    unverified: AtomicBool,
    /// SQLite functions that may have effects, read when the transaction began.
    effectful: HashSet<String>,
    /// Names already found harmless on PostgreSQL.
    known: StdMutex<HashSet<String>>,
    /// Names on PostgreSQL, as [`Names::tags`] writes them, that run only harmless functions.
    known_definitions: StdMutex<HashSet<String>>,
    refusals: StdMutex<Vec<String>>,
    /// Other databases of the same session, protected on their own.
    beside: StdMutex<Vec<super::Db>>,
    broken: StdMutex<Option<String>>,
}

impl StatementGuard {
    pub(super) const fn protection(&self) -> Protection {
        self.protection
    }

    /// Protects the transaction just begun on `tx`.
    pub(super) async fn install(
        tx: &mut driver::Tx,
        dialect: Dialect,
        protection: Protection,
        in_memory: bool,
    ) -> Result<Self> {
        let query_only = protection == Protection::ReadOnly && in_memory;
        let mut plain_strings = true;
        let mut state = String::new();
        let mut effectful = HashSet::new();
        if dialect == Dialect::Postgres {
            if protection == Protection::Sandbox {
                // Undone by the rollback. Were the transaction ever committed instead, the
                // statements after it would find the session read-only.
                tx.execute(plain("SET default_transaction_read_only = on".to_owned()))
                    .await?;
            }
            // Running a query also settles the transaction's mode: PostgreSQL takes no
            // `SET TRANSACTION READ WRITE` after one.
            (state, plain_strings) = pg_state(tx).await?;
            if protection == Protection::ReadOnly && !state.ends_with(" on") {
                return Err(Error::Refused(
                    "the database did not open a read-only transaction".into(),
                ));
            }
        } else {
            // name, builtin, type, enc, narg, flags; 2048 is SQLITE_DETERMINISTIC.
            for row in tx.fetch(plain("PRAGMA function_list".to_owned())).await? {
                let name = row.get_string(0)?.unwrap_or_default().to_ascii_lowercase();
                if row.get_i64(5)?.unwrap_or_default() & 2048 == 0
                    && !SQLITE_HARMLESS.contains(&name.as_str())
                {
                    effectful.insert(name);
                }
            }
            if query_only {
                tx.execute(plain("PRAGMA query_only = 1".to_owned()))
                    .await?;
            }
        }
        Ok(Self {
            protection,
            dialect,
            query_only,
            in_memory,
            plain_strings,
            state,
            unverified: AtomicBool::new(false),
            effectful,
            known: StdMutex::new(HashSet::new()),
            known_definitions: StdMutex::new(HashSet::new()),
            refusals: StdMutex::new(Vec::new()),
            beside: StdMutex::new(Vec::new()),
            broken: StdMutex::new(None),
        })
    }

    /// Hands an in-memory SQLite connection back able to write.
    pub(super) async fn lift(&self, tx: &mut driver::Tx) -> Result<()> {
        if self.query_only {
            tx.execute(plain("PRAGMA query_only = 0".to_owned()))
                .await?;
        }
        Ok(())
    }

    /// Whether the session runs on the pool it was made from: an in-memory SQLite database.
    pub(super) const fn shares_its_pool(&self) -> bool {
        self.in_memory
    }

    pub(super) fn refuse(&self, reason: impl Into<String>) -> Error {
        let reason = reason.into();
        lock(&self.refusals).push(reason.clone());
        Error::Refused(reason)
    }

    pub(super) fn take_refusals(&self) -> Vec<String> {
        let mut refusals = std::mem::take(&mut *lock(&self.refusals));
        for db in lock(&self.beside).iter() {
            refusals.extend(db.take_refusals());
        }
        refusals
    }

    pub(super) fn watch(&self, db: super::Db) {
        lock(&self.beside).push(db);
    }

    pub(super) fn broken(&self) -> Option<String> {
        lock(&self.broken).clone()
    }

    /// Why the session cannot go on: this transaction broke, or that of a database beside it.
    pub(super) fn session_broken(&self) -> Option<String> {
        self.broken().or_else(|| {
            lock(&self.beside)
                .iter()
                .find_map(super::Db::protection_lost)
        })
    }

    /// Whether `statement` may be sent.
    pub(super) async fn before(&self, tx: &mut driver::Tx, statement: &Statement) -> Result<()> {
        if self.unverified.load(Ordering::Acquire) {
            self.verify(tx).await?;
        }
        if let Some(reason) = self.broken() {
            return Err(self.refuse(reason));
        }
        let sql = statement.sql.as_str();
        let names = tokens(sql, self.dialect, self.plain_strings)
            .and_then(|tokens| {
                check_kind(&tokens, self.dialect, self.protection)?;
                names(&tokens, self.dialect)
            })
            .map_err(|reason| self.refuse(reason))?;
        let checked = async {
            if self.dialect == Dialect::Postgres {
                self.check_definitions(tx, &names).await?;
            }
            self.check_functions(tx, names).await
        }
        .await;
        if let Err(error) = checked {
            // The look-up may be the first to find the connection gone.
            if !matches!(error, Error::Refused(_)) {
                let _ = self.verify(tx).await;
            }
            return Err(error);
        }
        self.unverified.store(true, Ordering::Release);
        Ok(())
    }

    /// Looks at the transaction once `result` is back.
    pub(super) async fn after<T>(&self, tx: &mut driver::Tx, result: Result<T>) -> Result<T> {
        if let Err(error) = &result
            && refused_by_database(error)
        {
            lock(&self.refusals).push(error.to_string());
        }
        match (self.verify(tx).await, result) {
            (Err(broken), Ok(_)) => Err(broken),
            (_, result) => result,
        }
    }

    /// Whether `state` is that of the transaction the guard was installed on. A read-only block
    /// inside a sandbox can write less, not more, and PostgreSQL undoes it at its end.
    fn is_ours(&self, state: &str) -> bool {
        state == self.state
            || self
                .state
                .strip_suffix(" off")
                .is_some_and(|ours| state.strip_suffix(" on") == Some(ours))
    }

    async fn verify(&self, tx: &mut driver::Tx) -> Result<()> {
        if self.broken().is_some() {
            return Ok(());
        }
        let problem = match self.dialect {
            Dialect::Postgres => match pg_state(tx).await {
                Ok((state, _)) if self.is_ours(&state) => None,
                // A failed statement leaves the transaction open until its rollback.
                Err(Error::TransactionAborted) => None,
                Ok(_) => Some("the session's transaction has ended or changed".to_owned()),
                Err(error) => Some(format!("the session's transaction is lost: {error}")),
            },
            _ => self.sqlite_problem(tx).await,
        };
        self.unverified.store(false, Ordering::Release);
        let Some(problem) = problem else {
            return Ok(());
        };
        let problem = format!("{problem}; nothing more is run");
        *lock(&self.broken) = Some(problem.clone());
        Err(self.refuse(problem))
    }

    async fn sqlite_problem(&self, tx: &mut driver::Tx) -> Option<String> {
        // SQLite has no transaction inside a transaction: this fails while ours is open.
        match tx.execute(plain("BEGIN".to_owned())).await {
            Ok(_) => {
                let _ = tx.execute(plain("ROLLBACK".to_owned())).await;
                return Some("the session's transaction has ended".to_owned());
            }
            Err(error) if error.to_string().contains("within a transaction") => {}
            Err(error) => return Some(format!("the session's transaction is lost: {error}")),
        }
        if !self.query_only {
            return None;
        }
        let rows = tx.fetch(plain("PRAGMA query_only".to_owned())).await;
        match rows
            .as_deref()
            .map(|rows| rows.first().map(|r| r.get_i64(0)))
        {
            Ok(Some(Ok(Some(1)))) => None,
            _ => Some("the session is no longer read-only".to_owned()),
        }
    }

    /// Checks the functions that run without being called by name: those of the views, operators,
    /// casts, aggregates, domains and default arguments in `names`, and of what these use.
    async fn check_definitions(&self, tx: &mut driver::Tx, names: &Names) -> Result<()> {
        let mut casts = names.casts;
        let mut look = names.tags(casts);
        let mut checked = Vec::new();
        loop {
            {
                let known = lock(&self.known_definitions);
                look.retain(|tag| !known.contains(tag) && !checked.contains(tag));
            }
            if look.is_empty() {
                break;
            }
            let mut asked = plain(PG_DEFINITIONS.to_owned());
            asked.binds = vec![Bind::Array(
                Element::Text,
                look.iter().cloned().map(Bind::Text).collect(),
            )];
            checked.extend(std::mem::take(&mut look));
            for row in tx.fetch(asked).await? {
                let name = row.get_string(0)?.unwrap_or_default();
                let Some(text) = row.get_string(1)? else {
                    return Err(self.refuse(format!(
                        "`{name}` reads a foreign table, which can have an effect elsewhere that \
                         is not undone"
                    )));
                };
                let inside = tokens(&text, self.dialect, self.plain_strings)
                    .and_then(|tokens| self::names(&tokens, self.dialect))
                    .map_err(|reason| self.refuse(format!("`{name}`: {reason}")))?;
                casts |= inside.casts;
                look.extend(inside.tags(casts));
                self.check_functions(tx, inside).await?;
            }
        }
        // A sandbox can still create or replace any of them.
        if self.protection == Protection::ReadOnly {
            lock(&self.known_definitions).extend(checked);
        }
        Ok(())
    }

    async fn check_functions(&self, tx: &mut driver::Tx, names: Names) -> Result<()> {
        if self.dialect == Dialect::Sqlite {
            return match names.called.iter().find(|n| self.effectful.contains(*n)) {
                Some(name) => Err(self.refuse(effects(name))),
                None => Ok(()),
            };
        }
        // A column can share its name with a function, so what is known of `f(..)` and of `x.f`
        // is kept apart.
        let key = |name: &String, dotted: bool| format!("{}{name}", if dotted { "." } else { "" });
        let (called, dotted): (Vec<String>, Vec<String>) = {
            let known = lock(&self.known);
            let new = |names: BTreeSet<String>, dotted: bool| {
                names
                    .into_iter()
                    .filter(|name| !known.contains(&key(name, dotted)))
                    .collect()
            };
            (new(names.called, false), new(names.dotted, true))
        };
        if called.is_empty() && dotted.is_empty() {
            return Ok(());
        }
        self.check_pg_functions(tx, &called, &dotted).await?;
        let called = called.iter().map(|name| key(name, false));
        let dotted = dotted.iter().map(|name| key(name, true));
        lock(&self.known).extend(called.chain(dotted));
        Ok(())
    }

    async fn check_pg_functions(
        &self,
        tx: &mut driver::Tx,
        called: &[String],
        dotted: &[String],
    ) -> Result<()> {
        let mut asked = plain(PG_FUNCTIONS.to_owned());
        asked.binds = vec![Bind::Array(
            Element::Text,
            called
                .iter()
                .chain(dotted)
                .map(|name| Bind::Text(name.clone()))
                .collect(),
        )];
        let mut found = HashSet::new();
        for row in tx.fetch(asked).await? {
            let name = row.get_string(0)?.unwrap_or_default();
            // A NULL is a function with no volatile overload of that shape.
            let is = |at: usize| row.get_string(at).map(|v| v.as_deref() == Some("true"));
            let (volatile, foreign, on_row) = (is(1)?, is(2)?, is(3)?);
            let lock = !foreign && PG_SANDBOX_LOCKS.contains(&name.as_str());
            let harmless = !volatile
                || (!foreign && PG_HARMLESS.contains(&name.as_str()))
                || (lock && self.protection == Protection::Sandbox);
            if (called.contains(&name) && !harmless)
                || (dotted.contains(&name) && on_row && !harmless)
            {
                return Err(self.refuse(if lock {
                    format!("`{name}` takes a lock, which a read-only session does not")
                } else {
                    effects(&name)
                }));
            }
            found.insert(name);
        }
        for name in called {
            let refused =
                PG_RUNS_TEXT.contains(&name.as_str()) || PG_TAKES_ID.contains(&name.as_str());
            if refused && found.contains(name) {
                return Err(self.refuse(effects(name)));
            }
            // The server may fold or convert such a name in ways not repeated here.
            if !name.is_ascii() && !found.contains(name) {
                return Err(self.refuse(format!("the function `{name}` is not known")));
            }
        }
        Ok(())
    }
}

fn effects(name: &str) -> String {
    format!(
        "`{name}` is a function that may have effects a rollback does not undo, so neither a \
         read-only nor a sandbox session calls it"
    )
}

/// A write the database itself turned down.
fn refused_by_database(error: &Error) -> bool {
    match error {
        Error::ReadOnly { .. } => true,
        // SQLITE_READONLY and its extended codes.
        Error::Database(e) => {
            e.dialect == Dialect::Sqlite
                && e.code
                    .as_deref()
                    .and_then(|code| code.parse::<i32>().ok())
                    .is_some_and(|code| code & 0xff == 8)
        }
        _ => false,
    }
}

/// [`PG_STATE`]: the transaction's identity and mode, and whether strings are standard.
async fn pg_state(tx: &mut driver::Tx) -> Result<(String, bool)> {
    let rows = tx.fetch(plain(PG_STATE.to_owned())).await?;
    let row = rows
        .first()
        .ok_or_else(|| Error::Refused("the database did not answer".into()))?;
    Ok((
        row.get_string(0)?.unwrap_or_default(),
        row.get_string(1)?.as_deref() == Some("on"),
    ))
}

#[cfg(test)]
mod tests {
    use super::{tokens, Dialect};

    #[test]
    fn backslashes_are_refused_when_strings_are_not_standard() {
        let read = |sql, plain_strings| tokens(sql, Dialect::Postgres, plain_strings);
        let why = read("SELECT '\\''; COMMIT; --'", false).unwrap_err();
        assert!(why.contains("backslash"), "{why}");
        read("SELECT 'plain'", false).unwrap();
        read("SELECT 'a\\b'", true).unwrap();
    }
}
