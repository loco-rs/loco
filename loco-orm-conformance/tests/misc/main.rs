//! Conformance tests, area `misc` (D255): one module per batch file, one test per manifest row,
//! named exactly after its id. See PORTING.md.
#![allow(non_snake_case)]

mod base_test;
mod r10;
mod quoting;
mod small;
mod instrumentation;
mod cache_key;
mod i18n;
