//! `adapters/postgresql/array_test.rb`, the `deferred(oracle-trace)` rows (unit XN, D3300): every
//! row of the file that has a recording is ported across this file and `postgresql_array.rs`.
//! Two rows have no counterpart: `test_not_compatible_with_serialize_array` and
//! `test_datetime_with_timezone_awareness` (Rails' `serialize` and `in_time_zone`).
use loco_orm::array_text::{ArrayText, ArrayValue};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::cast::Casted;
use loco_orm::write::tracked::Tracked;
use loco_orm::NaiveDateTime;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "pg_arrays")]
pub struct PgArray {
    pub id: Id<PgArray>,
    pub tags: Option<Vec<Option<String>>>,
    pub ratings: Option<Vec<i32>>,
    pub timestamps: Option<Vec<NaiveDateTime>>,
}

async fn setup(cx: &Cx) {
    raw::execute(
        "CREATE TABLE pg_arrays (id bigserial PRIMARY KEY, tags character varying(255)[], \
         ratings integer[], timestamps timestamp(6)[] DEFAULT '{}')",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Option return matches the column type at the call site"
)]
fn some(items: &[&str]) -> Option<Vec<Option<String>>> {
    Some(items.iter().map(|s| Some((*s).to_owned())).collect())
}

/// `assert_cycle(:tags, array)`: create with it, reload; create empty, assign, save, reload.
async fn cycle_tags(key_a: &str, key_b: &str, array: Option<Vec<Option<String>>>) {
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let x = PgArray::new()
        .set(PgArray::tags, array.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let x = x.reload().on(cx.db()).await.unwrap();
    check(key_a, &x.tags);
    let x = PgArray::new()
        .set(PgArray::tags, some(&[]))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let x = x
        .change()
        .set(PgArray::tags, array)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let x = x.reload().on(cx.db()).await.unwrap();
    check(key_b, &x.tags);
}

macro_rules! cycle {
    ($name:ident, $array:expr) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            cycle_tags("L385", "L392", $array).await;
        }
    };
}

cycle!(
    adapters__postgresql__array__test_with_empty_strings,
    some(&["1", "2", "", "4", "", "5"])
);
cycle!(
    adapters__postgresql__array__test_strings_with_quotes,
    some(&["this has", "some \"s that need to be escaped\""])
);
cycle!(
    adapters__postgresql__array__test_strings_with_commas,
    some(&["this,has", "many,values"])
);
cycle!(
    adapters__postgresql__array__test_strings_with_array_delimiters,
    some(&["{", "}"])
);
cycle!(
    adapters__postgresql__array__test_strings_with_null_strings,
    some(&["NULL", "NULL"])
);
cycle!(
    adapters__postgresql__array__test_contains_nils,
    Some(vec![Some("1".to_owned()), None, None])
);

#[tokio::test]
async fn adapters__postgresql__array__test_select_with_strings() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into pg_arrays (tags) VALUES ('{1,2,3}')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = PgArray::first().on(cx.db()).await.unwrap().unwrap();
    check("L170", &x.tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_rewrite_with_strings() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into pg_arrays (tags) VALUES ('{1,2,3}')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = PgArray::first().on(cx.db()).await.unwrap().unwrap();
    let x = x
        .change()
        .set(PgArray::tags, some(&["1", "2", "3", "4"]))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L178", &x.reload().on(cx.db()).await.unwrap().tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_select_with_integers() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into pg_arrays (ratings) VALUES ('{1,2,3}')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = PgArray::first().on(cx.db()).await.unwrap().unwrap();
    check("L184", &x.ratings);
}

#[tokio::test]
async fn adapters__postgresql__array__test_rewrite_with_integers() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into pg_arrays (ratings) VALUES ('{1,2,3}')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = PgArray::first().on(cx.db()).await.unwrap().unwrap();
    // `[2, "3", 4]`: the string is cast to an integer before it is assigned.
    let three = i32::try_from(loco_orm::types::cast::integer("3").unwrap()).unwrap();
    let x = x
        .change()
        .set(PgArray::ratings, Some(vec![2, three, 4]))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L192", &x.reload().on(cx.db()).await.unwrap().ratings);
}

#[tokio::test]
async fn adapters__postgresql__array__test_type_cast_integers() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `PgArray.new(ratings: ["1", "2"])`: the texts are cast before they are assigned, and read on the unsaved record.
    let ratings = ["1", "2"]
        .map(|text| i32::try_from(loco_orm::types::cast::integer(text).unwrap()).unwrap());
    let x = PgArray::new().set(PgArray::ratings, Some(ratings.to_vec()));
    check("L152", &x.attribute(PgArray::ratings));
    let x = x.create().on(cx.db()).await.unwrap();
    let x = x.reload().on(cx.db()).await.unwrap();
    check("L157", &x.ratings);
}

#[tokio::test]
async fn adapters__postgresql__array__test_insert_fixture() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `@connection.insert_fixture({ "tags" => tag_values }, "pg_arrays")`
    loco_orm::fixtures::Fixtures::new()
        .table::<PgArray>(
            "one:\n  tags: [\"val1\", \"val2\", \"val3_with_'_multiple_quote_'_chars\"]\n",
        )
        .unwrap()
        .load()
        .on(cx.db())
        .await
        .unwrap();
    let last = PgArray::query().last().on(cx.db()).await.unwrap().unwrap();
    check("L238", &last.tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_escaping() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let tags = some(&["hello_foo\\\",bar,baz,\\"]);
    let ar = PgArray::new()
        .set(PgArray::tags, tags)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L256", &ar.reload().on(cx.db()).await.unwrap().tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_string_quoting_rules_match_pg_behavior() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let tags = some(&[
        "", "one{", "two}", "three\"", "four\\", "five ", "six\t", "seven\n", "eight,", "nine",
        "ten\r", "NULL",
    ]);
    let x = PgArray::new()
        .set(PgArray::tags, tags.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let x = x.reload().on(cx.db()).await.unwrap();
    // `assert_not_predicate x, :changed?`: the array read back is the one assigned.
    let again = x.change().set(PgArray::tags, tags);
    check("L264", &!again.has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__array__test_precision_is_respected_on_timestamp_columns() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let time = chrono::DateTime::from_timestamp_micros(1_700_000_000_000_123)
        .unwrap()
        .naive_utc();
    let record = PgArray::new()
        .set(PgArray::timestamps, Some(vec![time]))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L375",
        &record
            .timestamps
            .as_ref()
            .map(|t| t[0].and_utc().timestamp_subsec_micros()),
    );
    let record = record.reload().on(cx.db()).await.unwrap();
    check(
        "L377",
        &record
            .timestamps
            .as_ref()
            .map(|t| t[0].and_utc().timestamp_subsec_micros()),
    );
}

/// The same table through a model that maps the columns as three-dimensional arrays.
#[model(table_name = "pg_arrays")]
pub struct PgArray3 {
    pub id: Id<PgArray3>,
    pub tags: Option<Vec<Vec<Vec<String>>>>,
    pub ratings: Option<Vec<Vec<Vec<i32>>>>,
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Option return matches the column type at the call site"
)]
fn grid(items: &[&[&[&str]]]) -> Option<Vec<Vec<Vec<String>>>> {
    Some(
        items
            .iter()
            .map(|plane| {
                plane
                    .iter()
                    .map(|row| row.iter().map(|s| (*s).to_owned()).collect())
                    .collect()
            })
            .collect(),
    )
}

async fn cycle_grid(array: Option<Vec<Vec<Vec<String>>>>) {
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let x = PgArray3::new()
        .set(PgArray3::tags, array.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L385", &x.reload().on(cx.db()).await.unwrap().tags);
    let x = PgArray3::new()
        .set(PgArray3::tags, Some(Vec::new()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let x = x
        .change()
        .set(PgArray3::tags, array)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L392", &x.reload().on(cx.db()).await.unwrap().tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_multi_dimensional_with_strings() {
    if rails_skipped() {
        return;
    }
    cycle_grid(grid(&[&[&["1"], &["2"]], &[&["2"], &["3"]]])).await;
}

#[tokio::test]
async fn adapters__postgresql__array__test_with_multi_dimensional_empty_strings() {
    if rails_skipped() {
        return;
    }
    cycle_grid(grid(&[&[&["1", "2"], &["", "4"], &["", "5"]]])).await;
}

#[tokio::test]
async fn adapters__postgresql__array__test_with_arbitrary_whitespace() {
    if rails_skipped() {
        return;
    }
    cycle_grid(grid(&[&[&["1", "2"], &["    ", "4"], &["    ", "5"]]])).await;
}

#[tokio::test]
async fn adapters__postgresql__array__test_multi_dimensional_with_integers() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let array = Some(vec![vec![vec![1], vec![7]], vec![vec![8], vec![10]]]);
    let x = PgArray3::new()
        .set(PgArray3::ratings, array.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L385", &x.reload().on(cx.db()).await.unwrap().ratings);
    let x = PgArray3::new()
        .set(PgArray3::ratings, Some(Vec::new()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let x = x
        .change()
        .set(PgArray3::ratings, array)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L392", &x.reload().on(cx.db()).await.unwrap().ratings);
}

/// The elements of one array dimension as Ruby sees them (`nil` for NULL).
fn flat(items: Vec<ArrayValue>) -> Vec<Option<String>> {
    items
        .into_iter()
        .map(|v| match v {
            ArrayValue::Text(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn texts(items: &[&str]) -> Vec<ArrayValue> {
    items
        .iter()
        .map(|s| ArrayValue::Text((*s).to_owned()))
        .collect()
}

#[tokio::test]
async fn adapters__postgresql__array__test_type_cast_array() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let codec = ArrayText::default();
    check("L144", &flat(codec.deserialize("{1,2,3}").unwrap()));
    check("L145", &flat(codec.deserialize("{}").unwrap()));
    check("L146", &flat(codec.deserialize("{NULL}").unwrap()));
}

#[tokio::test]
async fn adapters__postgresql__array__test_quoting_non_standard_delimiters() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let strings = texts(&["hello,", "world;"]);
    check("L274", &ArrayText::default().serialize(&strings));
    check("L275", &ArrayText::with_delimiter(';').serialize(&strings));
}

#[tokio::test]
async fn adapters__postgresql__array__test_encoding_arrays_of_utf8_strings() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let codec = ArrayText::default();
    let strings = texts(&["nový", "ファイル"]);
    check(
        "L367",
        &flat(codec.deserialize(&codec.serialize(&strings)).unwrap()),
    );
    let nested = vec![ArrayValue::Array(strings)];
    let back = codec.deserialize(&codec.serialize(&nested)).unwrap();
    let rows: Vec<Vec<Option<String>>> = back
        .into_iter()
        .map(|v| match v {
            ArrayValue::Array(inner) => flat(inner),
            _ => Vec::new(),
        })
        .collect();
    check("L368", &rows);
}

/// `validates_uniqueness_of :tags`.
#[model(table_name = "pg_arrays")]
pub struct PgArrayUnique {
    pub id: Id<PgArrayUnique>,
    #[validate(uniqueness)]
    pub tags: Vec<String>,
}

#[tokio::test]
async fn adapters__postgresql__array__test_uniqueness_validation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let tags = vec!["black".to_owned(), "blue".to_owned()];
    let e1 = PgArrayUnique::new()
        .set(PgArrayUnique::tags, tags.clone())
        .create()
        .on(cx.db())
        .await;
    check("L357", &e1.is_ok());
    let e2 = PgArrayUnique::new()
        .set(PgArrayUnique::tags, tags)
        .create()
        .on(cx.db())
        .await;
    check("L360", &e2.is_ok());
    let messages: Vec<String> = match &e2 {
        Err(Error::Validation(e)) => e.on(PgArrayUnique::tags).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    check("L361", &!messages.is_empty());
    check("L362", &messages);
}

/// `PgArray.new(tags: value)` then `save`, `reload`: the attribute, its raw input and the
/// round trip. An array column takes no text, so the cast stands beside the record and the record gets its value.
async fn assign_string(input: &str, keys: [&str; 4]) {
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let tags = Casted::from_user(input, |text| Some(flat(ArrayText::default().cast(text))));
    check(keys[0], tags.value());
    check(keys[1], tags.before_type_cast());
    let record = PgArray::new()
        .set(PgArray::tags, tags.value().clone())
        .create()
        .on(cx.db())
        .await;
    check(keys[2], &record.is_ok());
    let record = record.unwrap();
    let reloaded = record.reload().on(cx.db()).await.unwrap();
    check(keys[3], &reloaded.tags);
}

#[tokio::test]
async fn adapters__postgresql__array__test_assigning_non_array_value() {
    if rails_skipped() {
        return;
    }
    assign_string("not-an-array", ["L322", "L323", "L324", "L325"]).await;
}

#[tokio::test]
async fn adapters__postgresql__array__test_assigning_empty_string() {
    if rails_skipped() {
        return;
    }
    assign_string("", ["L330", "L331", "L332", "L333"]).await;
}

#[tokio::test]
async fn adapters__postgresql__array__test_assigning_valid_pg_array_literal() {
    if rails_skipped() {
        return;
    }
    assign_string("{1,2,3}", ["L338", "L339", "L340", "L341"]).await;
}

/// All the columns `array_test.rb` creates.
#[model(table_name = "pg_arrays")]
pub struct PgArrayFull {
    pub id: Id<PgArrayFull>,
    pub tags: Option<Vec<Option<String>>>,
    pub ratings: Option<Vec<i32>>,
    pub datetimes: Option<Vec<NaiveDateTime>>,
    pub hstores: Option<loco_orm::pg::HstoreArray>,
    pub decimals: Option<Vec<loco_orm::Decimal>>,
    pub timestamps: Option<Vec<NaiveDateTime>>,
}

async fn setup_full(cx: &Cx) {
    raw::execute("CREATE EXTENSION IF NOT EXISTS hstore")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE pg_arrays (id bigserial PRIMARY KEY, tags character varying(255)[], \
         ratings integer[], datetimes timestamp[], hstores hstore[], \
         decimals numeric(10,2)[] DEFAULT '{}', timestamps timestamp(6)[] DEFAULT '{}')",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__array__test_where_by_attribute_with_array() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup_full(&cx).await;
    let tags = vec![Some("black".to_owned()), Some("blue".to_owned())];
    PgArrayFull::new()
        .set(PgArrayFull::tags, Some(tags.clone()))
        .set(PgArrayFull::decimals, Some(Vec::new()))
        .set(PgArrayFull::timestamps, Some(Vec::new()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let found = PgArrayFull::filter(PgArrayFull::tags.eq(tags))
        .take()
        .on(cx.db())
        .await
        .unwrap();
    // The whole record, as Rails records it: `PgArray` with every column.
    let record = found.as_ref().map(|r| {
        use loco_orm_conformance::ser::Ser;
        serde_json::json!({
            "__record": "PostgresqlArrayTest::PgArray",
            "attributes": {
                "id": r.id.ser(),
                "tags": r.tags.ser(),
                "ratings": r.ratings.ser(),
                "datetimes": r.datetimes.ser(),
                "hstores": r.hstores.as_ref().map(|h| h.0.len()),
                "decimals": r.decimals.ser(),
                "timestamps": r.timestamps.ser(),
            }
        })
    });
    check("L347", &record);
}

#[tokio::test]
async fn adapters__postgresql__array__test_mutate_value_in_array() {
    if rails_skipped() {
        return;
    }
    use loco_orm::pg::{Hstore, HstoreArray};
    let cx = Cx::isolated(&[]).await;
    setup_full(&cx).await;
    let x = PgArrayFull::new()
        .set(
            PgArrayFull::hstores,
            Some(HstoreArray::of([
                Hstore::new().with("a", "a"),
                Hstore::new().with("b", "b"),
            ])),
        )
        .set(PgArrayFull::decimals, Some(Vec::new()))
        .set(PgArrayFull::timestamps, Some(Vec::new()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `x.hstores.first["a"] = "c"; x.save!`: the first store's value changes in place, and the save writes what differs.
    let mut x = Tracked::new(x);
    let first = x.hstores.as_mut().unwrap().0.first_mut().unwrap();
    first
        .as_mut()
        .unwrap()
        .0
        .insert("a".to_owned(), Some("c".to_owned()));
    let (_, stores) = x
        .attribute_change(PgArrayFull::hstores)
        .expect("changed in place");
    let x = x
        .original()
        .change()
        .set(PgArrayFull::hstores, stores)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let x = Tracked::new(x.reload().on(cx.db()).await.unwrap());
    let read: Vec<Option<serde_json::Value>> = x
        .hstores
        .as_ref()
        .map(|h| {
            h.0.iter()
                .map(|s| s.as_ref().map(|s| serde_json::json!(s.0)))
                .collect()
        })
        .unwrap_or_default();
    check("L296", &read);
    check("L297", &!x.changed());
}

/// `x.tags << "three"; x.save!; x.reload`: the array is taken out of the record, grown, and written
/// back through `change()` (a record is a value, so there is no in-place edit to detect).
#[tokio::test]
async fn adapters__postgresql__array__test_mutate_array() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let x = PgArray::new()
        .set(PgArray::tags, some(&["one", "two"]))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `x.tags << "three"; x.save!`: the array is edited in place, and the save writes what differs.
    let mut x = Tracked::new(x);
    x.tags.as_mut().unwrap().push(Some("three".to_owned()));
    let (_, tags) = x.attribute_change(PgArray::tags).expect("changed in place");
    let x = x
        .original()
        .change()
        .set(PgArray::tags, tags)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let x = Tracked::new(x.reload().on(cx.db()).await.unwrap());
    check("L285", &x.tags);
    check("L286", &!x.changed());
}
