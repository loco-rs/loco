//! Conformance tests, area `misc` (D255): one module per batch file, one test per manifest row,
//! named exactly after its id. See PORTING.md.
#![allow(non_snake_case)]

mod base_test;
mod cache_key;
mod gaps_be;
mod i18n;
mod instrumentation;
mod quoting;
mod r10;
mod small;
