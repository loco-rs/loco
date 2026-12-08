//! `filter_attributes_test.rb`: `filter_attributes` redacts attribute values in `inspect` and
//! `pretty_print`; loco-orm has no such API (known gap `filter-attributes`, GAPS-AT-forbidden).
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes() {
    // filter_attributes_test.rb:23: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_affects_attribute_for_inspect() {
    // filter_attributes_test.rb:35: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_string_filter_attributes_perform_partial_match() {
    // filter_attributes_test.rb:41: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_regex_filter_attributes_are_accepted() {
    // filter_attributes_test.rb:49: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_proc_filter_attributes_are_accepted() {
    // filter_attributes_test.rb:61: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_could_be_overwritten_by_models() {
    // filter_attributes_test.rb:74: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_not_filter_nil_value() {
    // filter_attributes_test.rb:98: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_should_handle_filtered_value_properly() {
    // filter_attributes_test.rb:106: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print() {
    // filter_attributes_test.rb:116: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_not_filter_nil_value() {
    // filter_attributes_test.rb:125: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}

#[tokio::test]
async fn filter_attributes__test_filter_attributes_on_pretty_print_should_handle_filtered_value_properly(
) {
    // filter_attributes_test.rb:135: needs `filter_attributes` (redacted attribute values in `inspect`/`pretty_print`).
    if gap("filter-attributes") {
        return;
    }
    unreachable!("known gap: filter-attributes");
}
