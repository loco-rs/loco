//! D1118: Rails inflects `-sis` as `-ses` (`diagnosis` -> `diagnoses`), so a model named
//! `Diagnosis` reads the `diagnoses` table without a `table =` override.
use loco_orm::prelude::*;

#[model]
pub struct Diagnosis {
    pub id: Id<Diagnosis>,
    pub code: String,
}

#[test]
fn diagnosis_table_is_diagnoses() {
    assert_eq!(Diagnosis::TABLE, "diagnoses");
}
