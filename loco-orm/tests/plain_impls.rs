//! A generated struct has the `Clone`, `Debug`, `Default` and `PartialEq` that `#[derive]` writes.
#![allow(clippy::float_cmp, reason = "a value compared with its own copy")]

use loco_orm::prelude::*;

#[model]
pub struct Parcel {
    pub id: Id<Parcel>,
    pub r#type: String,
    pub note: Option<String>,
    pub weight: f64,
}

mod derived {
    use loco_orm::prelude::*;

    #[derive(Clone, Debug, PartialEq)]
    pub struct Parcel {
        pub id: Id<super::Parcel>,
        pub r#type: String,
        pub note: Option<String>,
        pub weight: f64,
    }
}

fn pair(note: Option<&str>, weight: f64) -> (Parcel, derived::Parcel) {
    let (id, r#type, note) = (Id::new(7), "box".to_string(), note.map(ToString::to_string));
    let twin = derived::Parcel {
        id,
        r#type: r#type.clone(),
        note: note.clone(),
        weight,
    };
    let parcel = Parcel {
        id,
        r#type,
        note,
        weight,
    };
    (parcel, twin)
}

#[test]
fn a_model_prints_as_a_derive_does() {
    let (parcel, twin) = pair(Some("left at \"3\""), 1.5);
    assert_eq!(format!("{parcel:?}"), format!("{twin:?}"));
    assert_eq!(format!("{parcel:#?}"), format!("{twin:#?}"));
}

#[test]
fn a_model_compares_every_field() {
    let (parcel, twin) = pair(Some("a"), 1.5);
    assert!(parcel == parcel.clone() && twin == twin.clone());
    for (note, weight) in [(None, 1.5), (Some("b"), 1.5), (Some("a"), 2.0)] {
        let (other, other_twin) = pair(note, weight);
        assert!(parcel != other && twin != other_twin);
    }
    let (unlike, unlike_twin) = pair(None, f64::NAN);
    assert_eq!(unlike == unlike.clone(), unlike_twin == unlike_twin.clone());
}

#[test]
fn an_empty_change_sets_nothing() {
    let ParcelChanges {
        r#type,
        note,
        weight,
    } = ParcelChanges::default();
    assert!(r#type.is_none() && note.is_none() && weight.is_none());
}
