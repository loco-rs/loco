//! Conformance tests, area `adapters` (D2909): Rails' `adapter_test.rb` and the files under
//! `test/cases/adapters/postgresql/` and `adapters/sqlite3/`. One module per Rails file, one test per manifest
//! row, named exactly after its id (`adapters__postgresql__infinity__test_load_infinity_and_beyond`,
//! `adapter__test_..`). See PORTING.md: when you port the first test of a module, replace its inline
//! `mod x {}` with `mod x;` and create `tests/adapters/x.rs`. Run PG-only files with `ORM_DIALECT=postgres`;
//! a row Rails skips on a dialect is skipped by `rails_skipped()`.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]

mod adapter_test {}
mod postgresql__active_schema {}
mod postgresql__array {}
mod postgresql__bind_parameter {}
mod postgresql__bit_string {}
mod postgresql__bytea {}
mod postgresql__case_insensitive {}
mod postgresql__change_schema {}
mod postgresql__cidr {}
mod postgresql__citext {}
mod postgresql__collation {}
mod postgresql__composite {}
mod postgresql__connection {}
mod postgresql__create_unlogged_tables {}
mod postgresql__datatype {}
mod postgresql__date {}
mod postgresql__dbconsole {}
mod postgresql__deferred_constraints {}
mod postgresql__domain {}
mod postgresql__enum {}
mod postgresql__explain {}
mod postgresql__extension_migration {}
mod postgresql__foreign_table {}
mod postgresql__full_text {}
mod postgresql__geometric {}
mod postgresql__hstore {}
mod postgresql__infinity {}
mod postgresql__integer {}
mod postgresql__interval {}
mod postgresql__invertible_migration {}
mod postgresql__json {}
mod postgresql__ltree {}
mod postgresql__money {}
mod postgresql__network {}
mod postgresql__numbers {}
mod postgresql__optimizer_hints {}
mod postgresql__partitions {}
mod postgresql__postgresql_adapter_prevent_writes {}
mod postgresql__postgresql_adapter {}
mod postgresql__postgresql_rake {}
mod postgresql__prepared_statements_disabled {}
mod postgresql__quoting {}
mod postgresql__range {}
mod postgresql__referential_integrity {}
mod postgresql__rename_table {}
mod postgresql__schema_authorization {}
mod postgresql__schema {}
mod postgresql__serial {}
mod postgresql__statement_pool {}
mod postgresql__timestamp {}
mod postgresql__transaction_nested {}
mod postgresql__transaction {}
mod postgresql__type_lookup {}
mod postgresql__utils {}
mod postgresql__uuid {}
mod postgresql__virtual_column {}
mod postgresql__xml {}
mod sqlite3__bind_parameter {}
mod sqlite3__collation {}
mod sqlite3__copy_table {}
mod sqlite3__dbconsole {}
mod sqlite3__explain {}
mod sqlite3__json {}
mod sqlite3__quoting {}
mod sqlite3__sqlite3_adapter_prevent_writes {}
mod sqlite3__sqlite3_adapter {}
mod sqlite3__sqlite3_create_folder {}
mod sqlite3__sqlite_rake {}
mod sqlite3__statement_pool {}
mod sqlite3__transaction {}
mod sqlite3__virtual_column {}
mod sqlite3__virtual_table {}
