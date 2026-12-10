//! `Error` is returned from nearly every async fn, so its size is in every future's frame. Growing it by 24 bytes (D2805) made deep
//! call chains overflow the 2 MiB stack of a test thread (`b7e_features`, `so_features`). Boxing a variant's payload keeps it flat: this
//! guard fails when `Error` or `ValidationErrors` grows, so the growth is a decision and not an accident.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::{Error, ValidationErrors};

/// Raise these only with a reason recorded in the decision that grows the type.
const MAX_ERROR: usize = 104;
const MAX_VALIDATION_ERRORS: usize = 104;

#[test]
fn error_does_not_grow() {
    let (e, v) = (
        std::mem::size_of::<Error>(),
        std::mem::size_of::<ValidationErrors>(),
    );
    eprintln!("size_of Error = {e}, ValidationErrors = {v}");
    assert!(
        e <= MAX_ERROR,
        "Error is {e} bytes (limit {MAX_ERROR}): box the payload of the variant that grew it"
    );
    assert!(
        v <= MAX_VALIDATION_ERRORS,
        "ValidationErrors is {v} bytes (limit {MAX_VALIDATION_ERRORS})"
    );
}
