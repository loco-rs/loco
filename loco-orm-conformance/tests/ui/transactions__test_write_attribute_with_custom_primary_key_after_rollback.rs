// transactions_test.rb:1297 `movie.write_attribute(:movieid, nil)` on a persisted record with a
// custom primary key. The `#[primary_key]` column is a plain `i64`, so a nil key is a type error.

use loco_orm_conformance::models::Movy;

fn clear(mut movie: Movy) {
    movie.movieid = None;
}

fn main() {}
