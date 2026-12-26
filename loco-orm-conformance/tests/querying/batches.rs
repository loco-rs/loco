//! `batches_test.rb` (the query-cache rows of unit Q2; the rest of the file is ported elsewhere).

use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::l1::{
    PostWithDefaultScope, PostWithDestroyCallback, StampedDeveloper,
};
use loco_orm_conformance::ar::assoc::q2::Comment;
use loco_orm_conformance::ar::assoc::r1::{Comment as JoinedComment, Post as JoinedPost};
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;
use std::cell::RefCell;

/// `fixtures :posts, :subscribers, :developers, :cpk_orders` (`batches_test.rb:10`); the
/// composite-key orders are not modelled.
const FIXTURES: &[&str] = &["posts", "subscribers", "developers"];

/// The two `@total = Post.count` / `Post.count("id")` statements of `setup` are inside the
/// window Rails recorded; they are not part of any `assert_queries_count`, so a port counts
/// the statements it sent itself.
const fn sent(sql: &Sql) -> usize {
    sql.statements.len()
}

/// A statement as Rails' regexps read it: `$1` placeholders are `?`.
fn plain(statement: &str) -> String {
    let mut out = String::new();
    let mut chars = statement.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out
}

/// `assert_queries_match(pattern, count:)`: `None` when exactly `count` statements (at
/// least one without a count) satisfy `matches`, else what went wrong. Rails records the
/// passing assertion as `nil`.
fn queries_match(
    sql: &Sql,
    count: Option<usize>,
    matches: impl Fn(&str) -> bool,
) -> Option<String> {
    let n = sql.statements.iter().filter(|s| matches(&plain(s))).count();
    match count {
        Some(c) if n != c => Some(format!("{n} statements matched, wanted {c}")),
        None if n == 0 => Some("no statement matched".to_owned()),
        _ => None,
    }
}

/// `assert_kind_of Array, batch; assert_kind_of Post, batch.first` in the `nth` block: the type says the rest, the
/// first row has to be there.
fn check_first<T>(key: &str, nth: &mut usize, first: Option<&T>) {
    check(&format!("{key}/{}:assert", 2 * *nth + 1), &first.is_some());
    *nth += 1;
}

/// `assert_raise(.., match: text)`: where `text` is in the message, without the label our `Display` leads with.
fn matched_at<T>(result: &Result<T>, text: &str) -> Option<usize> {
    let error = result.as_ref().err()?;
    let message = error.to_string();
    let bare = message
        .strip_prefix(&format!("{}: ", error.label()))
        .unwrap_or(&message);
    bare.find(text)
}

/// `assert_nothing_raised`: Rails records `nil`; an `Err` is its message.
fn raised<T>(r: &Result<T>) -> Option<String> {
    r.as_ref().err().map(ToString::to_string)
}

#[tokio::test]
async fn batches__test_in_batches_should_error_on_ignore_the_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `default_scope { order(:title) }` is an order the walk would drop.
    let each = PostWithDefaultScope::query()
        .in_batches()
        .error_on_ignore(true)
        .each(async |_| Ok(()))
        .on(&tx)
        .await;
    check_err("L320", &each);
    check(
        "L320/2:assert",
        &matched_at(&each, "Scoped order is ignored"),
    );
    let delete = PostWithDefaultScope::query()
        .in_batches()
        .error_on_ignore(true)
        .delete_all()
        .on(&tx)
        .await;
    check_err("L324", &delete);
    check(
        "L324/2:assert",
        &matched_at(&delete, "Scoped order is ignored"),
    );
}

#[tokio::test]
async fn batches__test_in_batches_should_yield_relation_if_block_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .each(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L338", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_should_be_enumerable_if_no_block_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `each` on the enumerator is `collect` here: the batches, then a walk over them.
    let (walked, sql) = capture(Post::query().batch_size(2).in_batches().all().on(&tx)).await;
    walked.unwrap();
    check("L346", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_each_record_should_yield_record_if_block_is_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_predicate post.title, :present?` is the first of three records per post.
    let mut nth = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .each_record(|post| {
                check(
                    &format!("L354/{}:assert", 3 * nth),
                    &!post.title.trim().is_empty(),
                );
                nth += 1;
                async { Ok(()) }
            })
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L354", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_each_record_should_return_enumerator_if_no_block_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_predicate post.title, :present?` is the first of three records per post.
    let mut nth = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .each_record(|post| {
                check(
                    &format!("L363/{}:assert", 3 * nth),
                    &!post.title.trim().is_empty(),
                );
                nth += 1;
                async { Ok(()) }
            })
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L363", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_update_all_affect_all_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .update_all(|c| c.set(Post::title, "updated-title"))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L381", &sent(&sql));
    let titles = Post::query().select(Post::title).all().on(&tx).await;
    check("L384", &titles);
}

#[tokio::test]
async fn batches__test_in_batches_update_all_returns_rows_affected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::query()
        .batch_size(2)
        .in_batches()
        .update_all(|c| c.set(Post::title, "updated-title"))
        .on(&tx)
        .await;
    check("L388", &n);
}

#[tokio::test]
async fn batches__test_in_batches_update_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::filter(condition("1=0"))
        .batch_size(2)
        .in_batches()
        .update_all(|c| c.set(Post::title, "updated-title"))
        .on(&tx)
        .await;
    check("L392", &n);
}

#[tokio::test]
async fn batches__test_in_batches_touch_all_affect_all_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let time = loco_orm::Timestamp::from_timestamp(946_684_800, 0).unwrap_or_default();
    let (walked, sql) = Box::pin(capture(
        StampedDeveloper::query()
            .batch_size(2)
            .in_batches()
            .touch_all(Some(time))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L397", &sent(&sql));
    let stamps = StampedDeveloper::query()
        .select(StampedDeveloper::legacy_updated_at)
        .all()
        .on(&tx)
        .await;
    check("L400", &stamps);
}

#[tokio::test]
async fn batches__test_in_batches_touch_all_returns_rows_affected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = StampedDeveloper::query()
        .batch_size(2)
        .in_batches()
        .touch_all(None)
        .on(&tx)
        .await;
    check("L404", &n);
}

#[tokio::test]
async fn batches__test_in_batches_delete_all_returns_rows_affected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::query()
        .batch_size(2)
        .in_batches()
        .delete_all()
        .on(&tx)
        .await;
    check("L419", &n);
}

#[tokio::test]
async fn batches__test_in_batches_destroy_all_returns_rows_affected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // One row is not destroyed because of the callback.
    let n = PostWithDestroyCallback::query()
        .batch_size(2)
        .in_batches()
        .destroy_all()
        .on(&tx)
        .await;
    check("L435", &n);
}

#[tokio::test]
async fn batches__test_in_batches_destroy_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::filter(condition("1=0"))
        .batch_size(2)
        .in_batches()
        .destroy_all()
        .on(&tx)
        .await;
    check("L439", &n);
}

#[tokio::test]
async fn batches__test_in_batches_should_not_be_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Post::query()
        .batch_size(1)
        .in_batches()
        .each(async |b| {
            check("L444", &!b.loaded());
            Ok(())
        })
        .on(&tx)
        .await;
    let second = Post::query()
        .batch_size(1)
        .in_batches()
        .load(false)
        .each(async |b| {
            check("L448", &!b.loaded());
            Ok(())
        })
        .on(&tx)
        .await;
    first.and(second).unwrap();
}

#[tokio::test]
async fn batches__test_in_batches_should_be_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let r = Post::query()
        .batch_size(1)
        .in_batches()
        .load(true)
        .each(async |b| {
            check("L454", &b.loaded());
            Ok(())
        })
        .on(&tx)
        .await;
    r.unwrap();
}

#[tokio::test]
async fn batches__test_in_batches_if_not_loaded_executes_more_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let loaded = RefCell::new(Vec::new());
    let (_, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .load(false)
            .each(async |b| {
                loaded.borrow_mut().push(b.loaded());
                Ok(())
            })
            .on(&tx),
    )
    .await;
    // `assert_not_predicate relation, :loaded?` in the block, once for each post.
    for (i, loaded) in loaded.into_inner().into_iter().enumerate() {
        check(
            &format!("L459/{}:refute", 1 + 3 * i),
            &loaded.then_some(true),
        );
    }
    check("L459", &sent(&sql));
}

/// A loaded relation is a `Vec` of rows: `loaded_batches` slices it in memory.
#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().all().on(&tx).await.unwrap();
    let size = posts.len();
    let (batches, sql) =
        capture(async { loco_orm::loaded_batches(posts, 1, None, None, BatchOrder::Asc) }).await;
    check("L471", &sent(&sql));
    let ids: Vec<_> = batches.iter().flatten().map(|post| post.id).collect();
    // `assert_operator last_id, :<=, relation.map(&:id).min` of each batch.
    let in_order = ids.is_sorted() && ids.len() == size;
    check("L480", &in_order.then_some(batches.len()));
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries_with_order_argument() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let size = posts.len();
    let (batches, sql) =
        capture(async { loco_orm::loaded_batches(posts, 1, None, None, BatchOrder::Desc) }).await;
    check("L488", &sent(&sql));
    let ids: Vec<_> = batches.iter().flatten().map(|post| post.id).collect();
    // `assert_operator last_id, :>=, relation.map(&:id).max` of each batch.
    let in_order = ids.is_sorted_by(|a, b| a >= b) && ids.len() == size;
    check("L497", &in_order.then_some(batches.len()));
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries_with_start_and_end_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let start = posts[1].id;
    let finish = posts[posts.len() - 2].id;
    let (batches, sql) = capture(async {
        loco_orm::loaded_batches(posts, 1, Some(&start), Some(&finish), BatchOrder::Asc)
    })
    .await;
    check("L507", &sent(&sql));
    check("L514", &batches.len());
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries_with_start_and_end_arguments_and_reverse_order(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().order(Post::id).all().on(&tx).await.unwrap();
    let start = posts[posts.len() - 2].id;
    let finish = posts[1].id;
    let (batches, sql) = capture(async {
        loco_orm::loaded_batches(posts, 1, Some(&start), Some(&finish), BatchOrder::Desc)
    })
    .await;
    check("L524", &sent(&sql));
    check("L531", &batches.len());
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_can_return_an_enum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().all().on(&tx).await.unwrap();
    let (batches, sql) =
        capture(async { loco_orm::loaded_batches(posts, 1, None, None, BatchOrder::Asc) }).await;
    check("L539", &sent(&sql));
    check("L546", &batches.len());
}

#[tokio::test]
async fn batches__test_in_batches_should_return_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .each(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L590", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_should_start_from_the_start_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (relation, sql) = Box::pin(capture(async {
        let batch = Post::query()
            .batch_size(1)
            .in_batches()
            .start(2)
            .first()
            .on(&tx)
            .await?;
        match batch {
            Some(b) => b.relation().first().on(&tx).await,
            None => Ok(None),
        }
    }))
    .await;
    check("L599/0:assert_equal", &relation.unwrap());
    check("L599", &sent(&sql));
}

/// `Post.where("id < ?", 5)`.
fn before_five() -> Query<Post> {
    Post::filter(Post::id.lt(Id::new(5)))
}

const POST_ID: &str = r#""posts"."id""#;

#[tokio::test]
async fn batches__test_in_batches_executes_range_queries_when_unconstrained() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (relations, sql) = capture(Post::query().batch_size(2).in_batches().all().on(&tx)).await;
    let peeks = queries_match(&sql, Some(6), |s| {
        s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ? OFFSET ?"))
    });
    let plucks = queries_match(&sql, Some(1), |s| {
        s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ?")) && !s.contains("OFFSET")
    });
    check("L616", &peeks.or(plucks));
    let (walked, sql) = Box::pin(capture(async {
        for (i, b) in relations.unwrap().iter().enumerate() {
            let first = b.relation().first().on(&tx).await?;
            check(&format!("L622/{i}:assert"), &first.is_some());
        }
        Ok::<_, Error>(())
    }))
    .await;
    walked.unwrap();
    check(
        "L622",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("WHERE {POST_ID} > ? AND {POST_ID} <= ?"))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_executes_in_queries_when_unconstrained_and_opted_out_of_ranges() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (relations, sql) = capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .use_ranges(false)
            .all()
            .on(&tx),
    )
    .await;
    check(
        "L630",
        &queries_match(&sql, Some(6), |s| {
            s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ?"))
        }),
    );
    let (walked, sql) = Box::pin(capture(async {
        for (i, b) in relations.unwrap().iter().enumerate() {
            let first = b.relation().first().on(&tx).await?;
            check(&format!("L634/{i}:assert"), &first.is_some());
        }
        Ok::<_, Error>(())
    }))
    .await;
    walked.unwrap();
    check(
        "L634",
        &queries_match(&sql, None, |s| s.contains(&format!("{POST_ID} IN (?, ?)"))),
    );
}

#[tokio::test]
async fn batches__test_in_batches_executes_in_queries_when_constrained() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (relations, sql) = capture(before_five().batch_size(2).in_batches().all().on(&tx)).await;
    check(
        "L642",
        &queries_match(&sql, Some(3), |s| {
            s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ?"))
        }),
    );
    let (walked, sql) = Box::pin(capture(async {
        for (i, b) in relations.unwrap().iter().enumerate() {
            let first = b.relation().first().on(&tx).await?;
            check(&format!("L646/{i}:assert"), &first.is_some());
        }
        Ok::<_, Error>(())
    }))
    .await;
    walked.unwrap();
    check(
        "L646",
        &queries_match(&sql, None, |s| s.contains(&format!("{POST_ID} IN (?, ?)"))),
    );
}

#[tokio::test]
async fn batches__test_in_batches_executes_range_queries_when_constrained_and_opted_in_into_ranges()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (relations, sql) = capture(
        before_five()
            .batch_size(2)
            .in_batches()
            .use_ranges(true)
            .all()
            .on(&tx),
    )
    .await;
    let peeks = queries_match(&sql, Some(3), |s| {
        s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ? OFFSET ?"))
    });
    let plucks = queries_match(&sql, Some(1), |s| {
        s.ends_with(&format!("ORDER BY {POST_ID} ASC LIMIT ?")) && !s.contains("OFFSET")
    });
    check("L654", &peeks.or(plucks));
    let (walked, sql) = Box::pin(capture(async {
        for (i, b) in relations.unwrap().iter().enumerate() {
            let first = b.relation().first().on(&tx).await?;
            check(&format!("L660/{i}:assert"), &first.is_some());
        }
        Ok::<_, Error>(())
    }))
    .await;
    walked.unwrap();
    check(
        "L660",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("{POST_ID} > ? AND {POST_ID} <= ?"))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_no_subqueries_for_whole_tables_batching() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .delete_all()
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check(
        "L667",
        &queries_match(&sql, None, |s| {
            s.contains(&format!(
                r#"DELETE FROM "posts" WHERE {POST_ID} > ? AND {POST_ID} <="#
            ))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_shouldnt_execute_query_unless_needed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let total = Post::query().count().on(&tx).await.unwrap();
    let total = u64::try_from(total).unwrap_or(0);
    let (walked, sql) = capture(
        Post::query()
            .batch_size(total)
            .in_batches()
            .each(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L673", &sent(&sql));
    let (walked, sql) = capture(
        Post::query()
            .batch_size(total + 1)
            .in_batches()
            .each(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L677", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_should_unscope_cursor_after_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all_ids = Post::query()
        .limit(2)
        .pluck(Post::id)
        .on(&tx)
        .await
        .unwrap();
    let found = RefCell::new(Vec::<Option<Id<Post>>>::new());
    // Only a single clause on id (not `id IN (..) AND id = ?`, but only `id = ?`).
    let (walked, sql) = Box::pin(capture(async {
        Post::filter(Post::id.in_list(all_ids.clone()))
            .batch_size(1)
            .in_batches()
            .each(async |b| {
                let first = b.relation().pick(Post::id).on(&tx).await?;
                found.borrow_mut().push(first);
                Ok(())
            })
            .on(&tx)
            .await
    }))
    .await;
    walked.unwrap();
    check(
        "L686",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("WHERE {POST_ID} = ? LIMIT"))
        }),
    );
    let mut sorted = all_ids;
    sorted.sort();
    check("L691#0", &sorted);
    check("L691#0", &found.into_inner());
}

#[tokio::test]
async fn batches__test_in_batches_loaded_should_unscope_cursor_after_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all_ids = match tx.dialect() {
        // `Post.limit(2).pluck(:id)` is the first two rows of the table: SQLite stores
        // fixtures 1 and 3 first, PostgreSQL 1 and 2.
        Dialect::Sqlite => vec![Id::<Post>::new(1), Id::new(3)],
        _ => vec![Id::<Post>::new(1), Id::new(2)],
    };
    let (_, sql) = Box::pin(capture(async {
        Post::filter(Post::id.in_list(all_ids.clone()))
            .batch_size(1)
            .in_batches()
            .load(true)
            .each(async |b| b.delete_all().on(&tx).await.map(|_| ()))
            .on(&tx)
            .await
    }))
    .await;
    check(
        "L697",
        &queries_match(&sql, None, |s| s.ends_with(&format!("WHERE {POST_ID} = ?"))),
    );
}

#[tokio::test]
async fn batches__test_in_batches_should_quote_batch_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let nth = RefCell::new(0);
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .each(async |b| {
                let first = b.relation().first().on(&tx).await?;
                check_first("L705", &mut nth.borrow_mut(), first.as_ref());
                Ok(())
            })
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check(
        "L705",
        &queries_match(&sql, None, |s| s.contains(&format!("ORDER BY {POST_ID}"))),
    );
}

#[tokio::test]
async fn batches__test_in_batches_enumerator_should_quote_batch_order_with_desc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (first, sql) = Box::pin(capture(async {
        let batch = Post::query()
            .batch_size(1)
            .in_batches()
            .order(BatchOrder::Desc)
            .first()
            .on(&tx)
            .await?;
        match batch {
            Some(b) => b.relation().first().on(&tx).await,
            None => Ok(None),
        }
    }))
    .await;
    check("L723/1:assert", &first.unwrap().is_some());
    check(
        "L723",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("ORDER BY {POST_ID} DESC"))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_enumerator_each_record_should_quote_batch_order_with_desc_order()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .order(BatchOrder::Desc)
            .each_record(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check(
        "L731",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("ORDER BY {POST_ID} DESC"))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_should_not_use_records_after_yielding_them_in_case_original_array_is_modified(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rows are owned by the batch; nothing the block does to its own `Vec` reaches them.
    let r = Post::query()
        .batch_size(1)
        .in_batches()
        .each(async |b| {
            let first = b.relation().first().on(&tx).await?;
            b.relation().count().on(&tx).await?;
            first.map(|_| ()).ok_or(Error::not_found("Post"))
        })
        .on(&tx)
        .await;
    check("L744", &raised(&r));
}

#[tokio::test]
async fn batches__test_in_batches_relations_with_condition_should_not_overlap_with_each_other() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Post::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .and_then(|p| p.author_id)
        .unwrap_or_default();
    let by_author = Post::query()
        .select(Post::id)
        .filter(Post::author_id.eq(author))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = RefCell::new(Vec::<Id<Post>>::new());
    Post::query()
        .batch_size(2)
        .in_batches()
        .each(async |b| {
            let ids = b
                .relation()
                .filter(Post::author_id.eq(author))
                .select(Post::id)
                .all()
                .on(&tx)
                .await?;
            seen.borrow_mut().extend(ids);
            Ok(())
        })
        .on(&tx)
        .await
        .unwrap();
    let mut seen = seen.into_inner();
    seen.sort();
    let mut expected = by_author;
    expected.sort();
    check("L815#0", &expected);
    check("L815#0", &seen);
}

#[tokio::test]
async fn batches__test_in_batches_relations_update_all_should_not_affect_matching_records_in_other_batches(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Post::query()
        .all_rows()
        .change()
        .set(Post::author_id, 0)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let person = Post::query().last().on(&tx).await.unwrap().unwrap();
    let person = person
        .change()
        .set(Post::author_id, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    Post::query()
        .batch_size(2)
        .in_batches()
        .each(async |b| {
            b.relation()
                .filter(Post::author_id.ge(1))
                .change()
                .set(Post::author_id, Post::author_id + 1)
                .update_all()
                .on(&tx)
                .await
                .map(|_| ())
        })
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Post::find(person.id).on(&tx).await.map(|p| p.author_id);
    check("L826", &reloaded);
}

#[tokio::test]
async fn batches__test_in_batches_should_not_execute_any_query() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // Building the walk is not running it.
    let (_walk, sql) = capture(async { Post::query().batch_size(2).in_batches() }).await;
    check("L314", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_has_attribute_readers() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let no_comments = || {
        JoinedPost::query()
            .left_joins(JoinedPost::comments)
            .filter(JoinedComment::id.is_null())
    };
    let walk = no_comments()
        .batch_size(2)
        .in_batches()
        .start(42)
        .finish(84);
    // Rails compares two unloaded relations, recorded as their SQL.
    // `*` is written for the list of columns.
    let text = walk.relation().to_sql(tx.dialect()).unwrap();
    let from = text.find(" FROM ").unwrap();
    let relation = serde_json::json!({
        "__relation": "Post",
        "unloaded_sql": format!("SELECT \"posts\".*{}", &text[from..]),
    });
    check("L331", &relation);
    check("L332", &walk.batch_size());
    check("L333", &walk.start_at().map(|k| *k.get()));
    check("L334", &walk.finish_at().map(|k| *k.get()));
}

#[tokio::test]
async fn batches__test_in_batches_each_record_should_be_ordered_by_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut i = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(2)
            .in_batches()
            .each_record(|post| {
                check(&format!("L373/{}:assert_equal", 2 * i), &post.id);
                i += 1;
                async { Ok(()) }
            })
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L373", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_delete_all_should_not_delete_records_in_other_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let not_deleted = Post::filter(Post::id.le(Id::new(2)))
        .count()
        .on(&tx)
        .await
        .unwrap();
    Post::filter(Post::id.gt(Id::new(2)))
        .batch_size(2)
        .in_batches()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L414",
        &Post::filter(Post::id.gt(Id::new(2))).count().on(&tx).await,
    );
    check("L415#0", &not_deleted);
    check("L415#0", &Post::query().count().on(&tx).await);
}

#[tokio::test]
async fn batches__test_in_batches_destroy_all_should_not_destroy_records_in_other_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let not_destroyed = Post::filter(Post::id.le(Id::new(2))).count().on(&tx).await;
    check("L430#0", &not_destroyed);
    Post::filter(Post::id.gt(Id::new(2)))
        .batch_size(2)
        .in_batches()
        .destroy_all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L429",
        &Post::filter(Post::id.gt(Id::new(2))).count().on(&tx).await,
    );
    check("L430#0", &Post::query().count().on(&tx).await);
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_iterates_using_custom_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ordered = Post::query()
        .order(Post::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `cursor: :id` is the key; the unique index on `title` Rails adds only proves the
    // cursor is unique, which the primary key always is.
    let (batches, sql) = capture(async {
        loco_orm::loaded_batches(ordered.clone(), 1, None, None, BatchOrder::Desc)
    })
    .await;
    check("L578", &sent(&sql));
    let posts: Vec<Post> = batches.into_iter().flatten().collect();
    check("L584", &posts);
}

#[tokio::test]
async fn batches__test_in_batches_should_end_at_the_finish_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (last, sql) = Box::pin(capture(async {
        // `load: true` on the enumerator is ignored by Rails (`reverse_each` goes through
        // `each`, which loads nothing): the walk is the unloaded range walk.
        let walk = Post::query()
            .batch_size(1)
            .in_batches()
            .finish(5)
            .all()
            .on(&tx)
            .await?;
        match walk.into_iter().next_back() {
            Some(b) => b.relation().last().on(&tx).await,
            None => Ok(None),
        }
    }))
    .await;
    check("L607/0:assert_equal", &last.unwrap());
    check("L607", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_should_quote_batch_order_with_desc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let nth = RefCell::new(0);
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .order(BatchOrder::Desc)
            .each(async |b| {
                let first = b.relation().first().on(&tx).await?;
                check_first("L714", &mut nth.borrow_mut(), first.as_ref());
                Ok(())
            })
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check(
        "L714",
        &queries_match(&sql, None, |s| {
            s.contains(&format!("ORDER BY {POST_ID} DESC"))
        }),
    );
}

#[tokio::test]
async fn batches__test_in_batches_relations_should_not_overlap_with_each_other() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut seen: Vec<Post> = Vec::new();
    Post::query()
        .batch_size(2)
        .in_batches()
        .load(true)
        .each(|b| {
            for post in b.rows().unwrap_or_default() {
                check("L801", &seen.contains(post));
                seen.push(post.clone());
            }
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
}

// ---- the query cache (Q2 stubs, built by L1) ---------------------------------------------------

/// `Task.cache { .. }` is a `Cached` over the test's transaction; a walk's own statements
/// skip it and the statements inside the block use it.
#[tokio::test]
async fn batches__test_find_each_bypasses_the_query_cache_for_its_own_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::query().find_each(async |_| Ok(())).on(&cache).await?;
        Post::query().find_each(async |_| Ok(())).on(&cache).await
    }))
    .await;
    check("L995", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_each_does_not_disable_the_query_cache_inside_the_given_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::filter(Post::id.eq(Id::new(1)))
            .find_each(async |post| {
                let comments = || {
                    Comment::filter(Comment::post_id.eq(Id::new(*post.id.get())))
                        .count()
                        .on(&cache)
                };
                comments().await?;
                comments().await.map(|_| ())
            })
            .on(&cache)
            .await
    }))
    .await;
    // The walk's own `SELECT` is outside the counted block.
    check("L1005", &sent(&sql).saturating_sub(1));
}

#[tokio::test]
async fn batches__test_find_in_batches_bypasses_the_query_cache_for_its_own_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::query()
            .find_in_batches(async |_| Ok(()))
            .on(&cache)
            .await?;
        Post::query()
            .find_in_batches(async |_| Ok(()))
            .on(&cache)
            .await
    }))
    .await;
    check("L1015", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_does_not_disable_the_query_cache_inside_the_given_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::filter(Post::id.eq(Id::new(1)))
            .find_in_batches(async |batch| {
                let comments = || {
                    Comment::filter(Comment::post_id.eq(Id::new(*batch[0].id.get())))
                        .count()
                        .on(&cache)
                };
                comments().await?;
                comments().await.map(|_| ())
            })
            .on(&cache)
            .await
    }))
    .await;
    check("L1025", &sent(&sql).saturating_sub(1));
}

#[tokio::test]
async fn batches__test_in_batches_bypasses_the_query_cache_for_its_own_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::query()
            .in_batches()
            .each(async |_| Ok(()))
            .on(&cache)
            .await?;
        Post::query()
            .in_batches()
            .each(async |_| Ok(()))
            .on(&cache)
            .await
    }))
    .await;
    check("L1035", &sent(&sql));
}

#[tokio::test]
async fn batches__test_in_batches_does_not_disable_the_query_cache_inside_the_given_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        Post::query()
            .in_batches()
            .start(1)
            .finish(1)
            .each(async |relation| {
                let count = || relation.relation().count().on(&cache);
                count().await?;
                count().await.map(|_| ())
            })
            .on(&cache)
            .await
    }))
    .await;
    // The walk's own two statements (peek and read-all) are outside the counted block.
    check("L1045", &sent(&sql).saturating_sub(2));
}

#[tokio::test]
async fn batches__test_in_batches_should_not_ignore_default_scope_without_order_statements() {
    use loco_orm_conformance::ar::assoc::l1::SpecialPostWithDefaultScope as Special;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = RefCell::new(Vec::<Id<Special>>::new());
    Special::query()
        .in_batches()
        .each(async |batch| {
            let ids = batch.relation().select(Special::id).all().on(&tx).await?;
            seen.borrow_mut().extend(ids);
            Ok(())
        })
        .on(&tx)
        .await
        .unwrap();
    let mut seen = seen.into_inner();
    seen.sort();
    check("L760", &seen);
}

#[tokio::test]
async fn batches__test_in_batches_iterating_using_custom_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The unique index is there as in Rails: `cursor: :id` does not use it.
    loco_orm::raw::execute("CREATE UNIQUE INDEX index_posts_on_title ON posts (title)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    cx.db().clear_schema_cache();
    let expected = Post::query()
        .order(Post::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L897#0", &expected);
    // `cursor: :id, order: :desc`: the key, walked downwards.
    let mut posts: Vec<Post> = Vec::new();
    Post::query()
        .batch_size(1)
        .in_batches()
        .cursor(Post::id)
        .order(BatchOrder::Desc)
        .each_record(|post| {
            posts.push(post);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    check("L897#0", &posts);
}

/// `find_each(..).size` and `find_in_batches(..).size` are one `COUNT`; here the number is known only
/// after every row was read.
fn no_batch_size_count() -> bool {
    let missing = |dialect| known_gap(dialect, "batches-size");
    missing(loco_orm_conformance::oracle::Dialect::Sqlite)
        || missing(loco_orm_conformance::oracle::Dialect::Postgres)
}

/// What `walk` answered, if it only counted: Rails' `size` reads no batch.
async fn counted<T>(walk: impl IntoFuture<Output = loco_orm::Result<T>>) -> Option<T> {
    let (n, sql) = capture(walk).await;
    let only_counts = sql.statements.iter().all(|s| s.contains("COUNT("));
    only_counts.then(|| n.unwrap())
}

/// `find_each(..).size` is the number of rows the walk visits; Rust has no lazy enumerator,
/// so the size is what `each_record` answers (D575).
#[tokio::test]
async fn batches__test_each_should_return_a_sized_enumerator() {
    if no_batch_size_count() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = counted(
        Post::query()
            .batch_size(1)
            .in_batches()
            .each_record(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    check("L43", &all);
    let from7 = counted(
        Post::query()
            .batch_size(2)
            .in_batches()
            .start(7)
            .each_record(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    check("L44", &from7);
    let big = counted(
        Post::query()
            .batch_size(10_000)
            .in_batches()
            .each_record(async |_| Ok(()))
            .on(&tx),
    )
    .await;
    check("L45", &big);
}

/// `find_in_batches(..).size` is the number of batches; `each` answers it (D575).
#[tokio::test]
async fn batches__test_find_in_batches_should_return_a_sized_enumerator() {
    if no_batch_size_count() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L903",
        &counted(
            Post::query()
                .batch_size(1)
                .in_batches()
                .each(async |_| Ok(()))
                .on(&tx),
        )
        .await,
    );
    check(
        "L904",
        &counted(
            Post::query()
                .batch_size(2)
                .in_batches()
                .each(async |_| Ok(()))
                .on(&tx),
        )
        .await,
    );
    check(
        "L905",
        &counted(
            Post::query()
                .batch_size(2)
                .in_batches()
                .start(4)
                .each(async |_| Ok(()))
                .on(&tx),
        )
        .await,
    );
    check(
        "L906",
        &counted(
            Post::query()
                .batch_size(3)
                .in_batches()
                .each(async |_| Ok(()))
                .on(&tx),
        )
        .await,
    );
    check(
        "L907",
        &counted(
            Post::query()
                .batch_size(10_000)
                .in_batches()
                .each(async |_| Ok(()))
                .on(&tx),
        )
        .await,
    );
}

loco_orm::alias!(
    /// `Post.arel_table.alias("omg_posts")`.
    OmgPosts = Post as "omg_posts"
);

#[tokio::test]
async fn batches__test_find_each_respects_table_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Relation.create(Post, table: table_alias).find_each`: one statement, over the alias.
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .from_alias::<OmgPosts>()
            .find_each(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L985", &sent(&sql));
}
