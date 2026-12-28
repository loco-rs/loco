//! Conditions made of very many: a list of them may come from a request, and must not end the process.
use loco_orm::Cond;

use super::*;

type Is = Cond<Shop>;

const MANY: i64 = 5_000;

/// Runs `work` as a server does: a task on a worker with tokio's 2 MiB of stack.
fn on_a_worker<F: Future<Output = ()> + Send + 'static>(work: F) {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_stack_size(2 * 1024 * 1024)
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { tokio::spawn(work).await.unwrap() });
}

fn ranks(from: i64) -> impl Iterator<Item = Is> {
    (from..from + MANY).map(|n| Shop::rank.eq(n))
}

/// `North` has rank 1 and `South` rank -2.
async fn names(db: &Db, cond: Is) -> Vec<String> {
    let shops = Shop::filter(cond).order(Shop::id).all().on(db).await;
    shops.unwrap().into_iter().map(|s| s.name).collect()
}

#[test]
fn many_conditions_joined_by_or() {
    on_a_worker(async {
        for db in shops("own_qb_long_or").await {
            let zigzag = |a: Is, (n, b): (usize, Is)| if n % 2 == 0 { a | b } else { b | a };
            let ways = [
                ranks(1).reduce(|a, b| a | b).unwrap(),
                ranks(1).reduce(|a, b| b | a).unwrap(),
                ranks(1).enumerate().fold(Shop::rank.eq(0), zigzag),
                Cond::any_of(ranks(1)),
                ranks(1).fold(Shop::rank.eq(0), |a, b| a | (b & Shop::name.ne("x"))),
            ];
            for (n, any) in ways.into_iter().enumerate() {
                let at = format!("{:?} {n}", db.dialect());
                assert_eq!(names(&db, any.clone()).await, ["North"], "{at}");
                assert_eq!(names(&db, !any.clone()).await, ["South"], "{at}");
                assert_eq!(names(&db, any | Shop::rank.eq(-2)).await.len(), 2, "{at}");
            }
        }
    });
}

#[test]
fn many_conditions_joined_by_and() {
    on_a_worker(async {
        for db in shops("own_qb_long_and").await {
            let not = || (2..2 + MANY).map(|n| Shop::rank.ne(n));
            let ways = [
                not().reduce(|a, b| a & b).unwrap(),
                not().reduce(|a, b| b & a).unwrap(),
                Cond::all_of(not()),
            ];
            for (n, all) in ways.into_iter().enumerate() {
                let at = format!("{:?} {n}", db.dialect());
                let one = all.clone() & Shop::rank.gt(0);
                assert_eq!(names(&db, all).await.len(), 2, "{at}");
                assert_eq!(names(&db, one).await, ["North"], "{at}");
            }
            let query = not().fold(Shop::query(), |q, c| q.filter(c));
            assert_eq!(query.clone().count().on(&db).await.unwrap(), 2);
            assert_eq!(
                query
                    .rewhere(Shop::rank.eq(3))
                    .count()
                    .on(&db)
                    .await
                    .unwrap(),
                0
            );
        }
    });
}

/// Rails `citations.inject(&:or)`.
#[test]
fn many_queries_joined_by_or() {
    on_a_worker(async {
        for db in shops("own_qb_long_queries").await {
            let query = (1..=1_500)
                .map(|n| Shop::filter(Shop::rank.eq(n)).filter(Shop::name.ne("x")))
                .reduce(loco_orm::Query::or)
                .unwrap();
            assert_eq!(query.count().on(&db).await.unwrap(), 1);
        }
    });
}

/// `((a OR b) AND c) OR d ..` can't be written flat: it runs up to the depth SQLite reads, and is an
/// error past it.
#[test]
fn conditions_nested_too_deep_are_an_error() {
    on_a_worker(async {
        let nested = |levels: i64| {
            (1..levels).fold(Shop::rank.eq(1), |a, n| match n % 2 {
                0 => a & Shop::rank.ne(-n),
                _ => a | Shop::rank.eq(n),
            })
        };
        // One comparison would take the opposite operator, so the innermost condition has two.
        let two = || Shop::rank.eq(1) & Shop::rank.ne(9);
        let negated = |levels: i64| (0..levels).fold(two(), |a, _| !a);
        for db in shops("own_qb_long_deep").await {
            for cond in [nested(900), nested(900).clone(), negated(898)] {
                assert!(cond.to_dot().len() > 900);
                assert_eq!(names(&db, cond).await, ["North"], "{:?}", db.dialect());
            }
            for cond in [nested(100_000), negated(100_000), !nested(2_000)] {
                let cond = cond & Shop::rank.eq(1);
                let failed = Shop::filter(cond).all().on(&db).await.unwrap_err();
                assert!(
                    matches!(&failed, loco_orm::Error::Configuration(m) if m.contains("nested")),
                    "{failed}"
                );
            }
        }
    });
}

/// The text is the one a short chain has.
#[tokio::test]
async fn a_long_condition_reads_as_a_short_one() {
    for db in shops("own_qb_long_text").await {
        for many in [2_usize, 31, 32, 33, 34, 80] {
            let any = (0..many)
                .map(|_| Shop::rank.eq(7))
                .reduce(|a, b| a | b)
                .unwrap();
            let sql = Shop::filter(any & Shop::name.eq("x"))
                .to_sql(db.dialect())
                .unwrap();
            assert_eq!(sql.matches(" OR ").count(), many - 1, "{sql}");
            assert_eq!(sql.matches(['(', ')']).count(), 2, "{sql}");
            assert!(sql.contains(") AND \"shops\".\"name\" = "), "{sql}");
        }
    }
}

/// Arithmetic made in a loop: it runs to a depth, and is an error past it.
#[test]
fn arithmetic_nested_too_deep_is_an_error() {
    on_a_worker(async {
        let sum = |terms: i64| (0..terms).fold(Shop::rank + 0, |sum, _| sum + 1);
        let cond = |terms: i64| sum(terms).eq(terms + 1);
        for db in shops("own_qb_long_sum").await {
            let both = cond(200) & cond(200).clone();
            assert_eq!(names(&db, both).await, ["North"], "{:?}", db.dialect());
            assert!(cond(200).to_dot().len() > 200);
            for deep in [cond(100_000), !cond(100_000)] {
                let failed = Shop::filter(deep).all().on(&db).await.unwrap_err();
                assert!(
                    matches!(&failed, loco_orm::Error::Configuration(m) if m.contains("nested")),
                    "{failed}"
                );
            }
        }
    });
}
