# Corpus expressibility

Every workload step of the ten corpus applications (`loco-orm-corpus/apps/<app>/SPEC.md`),
classified against the API in [`SPEC.md`](../SPEC.md). Dialects: SQLite and PostgreSQL (D31).

**Status: unverified.** The classification was made by reading each step's text against
the specification. Nothing was compiled and no step was implemented; cell C1 and the
corpus ports are what confirm or overturn a row.

Classes:

- **A** — typed API only. Work the step itself places in the application (time zones,
  rounding, tree assembly) stays there and is noted.
- **R** — needs a raw fragment (`Expr::raw`, `Cond::raw`) or a raw statement
  (`raw::query`, `raw::execute`); the rest of the step stays typed.
- **G** — a gap: expressible today only with a raw fragment or by moving work to the
  application, and common enough that an API addition is proposed below.

## Totals

| App | Steps | A | R | G |
|---|---:|---:|---:|---:|
| analytics | 49 | 43 | 3 | 3 |
| booking | 43 | 43 | 0 | 0 |
| cms | 45 | 45 | 0 | 0 |
| commerce | 45 | 45 | 0 | 0 |
| jobs | 44 | 44 | 0 | 0 |
| ledger | 43 | 42 | 0 | 1 |
| legacy | 43 | 42 | 0 | 1 |
| messaging | 43 | 43 | 0 | 0 |
| saas | 46 | 46 | 0 | 0 |
| social | 45 | 45 | 0 | 0 |
| **all** | **446** | **438** | **3** | **5** |

## Gaps and proposed decisions

| Gap | Steps | Proposed decision |
|---|---|---|
| G1 time buckets | analytics.04, analytics.11, ledger G12 (also helps booking B18) | Add `bucket(Unit, ts)` with `Unit::{Hour, Day, Month, Year}` returning the UTC start of the bucket (`date_trunc` on PostgreSQL, `strftime` on SQLite). `date(ts)` stays as the day shorthand. ISO weeks stay raw (analytics.06). |
| G2 date and time arithmetic | analytics.36, legacy L26 (also analytics.03, booking B20, jobs J04) | Add `days_between(a, b) -> i64`, `seconds_between(a, b) -> i64` and `date + days(n)` (`a - b` / `EXTRACT(EPOCH ..)` on PostgreSQL, `julianday` / `unixepoch` on SQLite). With `date + days(n)` the recursive day series of analytics.03 becomes a typed `#[cte(recursive)]`. |

## Raw steps

| Step | Why raw stays the answer |
|---|---|
| analytics.03 | generated day series; becomes typed if G2 is adopted |
| analytics.06 | ISO-week label formatting differs per dialect and is rare; one `Expr::raw` |
| analytics.22 | writing through a `Replica` is a compile error by design; the step asks for the database's refusal, which only a raw statement can provoke |

## Notes that apply across apps

- Steps marked not applicable on SQLite by the corpus (network cuts, `SKIP LOCKED`,
  `SERIALIZABLE` conflicts) count as A: the same code runs, with the documented SQLite
  behaviour (`TxOptions::immediate()`, single writer, no-op lock clauses).
- MySQL rows and notes in the corpus specs are ignored (D31).
- Section numbers in the API column refer to `SPEC.md`.

## analytics

49 steps: 43 A, 3 R, 3 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| analytics.01 | `overview` | A | `select((count(), count_distinct(visit_id), count_distinct(visitor_id), count().filter(bounced)))` into a `#[projection]` |
| analytics.02 | `pageviews_by_day` | A | `group_by(date(occurred_at))` + `count()`, `count_distinct`; `date()` is the UTC day on both dialects |
| analytics.03 | `gap_filled_series` | R | `raw::query::<DayRow>`: recursive day series needs dialect date arithmetic (`day + 1` / `date(day,'+1 day')`); see G2 |
| analytics.04 | `hourly_buckets` | G | G1: hour truncation has no typed expression; today `Expr::raw` per dialect inside a typed `group_by` |
| analytics.05 | `local_day_buckets` | A | bounds computed in application; `filter(occurred_at.between(..))` + `count()` per day |
| analytics.06 | `iso_week_buckets` | R | `Expr::raw` for the ISO-week label (`to_char` / `strftime`), typed `group_by` and `count()` around it |
| analytics.07 | `top_pages` | A | `group_by(path).select((path, count(), count_distinct(visitor_id))).order_by((count().desc(), path)).limit(10)` |
| analytics.08 | `top_referrers` | A | `group_by(referrer_host)` + `count()`; NULL label in application |
| analytics.09 | `utm_breakdown` | A | `group_by((utm_source, utm_medium, utm_campaign))` + `count()` |
| analytics.10 | `first_touch_attribution` | A | `#[cte]` with `row_number().over(Window::partition_by(visitor_id).order_by(..))`, joined and filtered `rn.eq(1)` |
| analytics.11 | `retention_cohorts` | G | G1: month truncation of `first_seen_at`; rest is typed `group_by` + `count_distinct().filter(..)` |
| analytics.12 | `visit_gaps` | A | `select((id, started_at, lag(started_at).over(..)))`; gap computed in application |
| analytics.13 | `running_revenue` | A | `sum(sum(revenue)).over(Window::order_by(day))` over `group_by(date(occurred_at))` |
| analytics.14 | `page_rank_dense` | A | `#[cte]` with `dense_rank().over(Window::order_by(count().desc()))`, outer `filter(rank.le(5))` |
| analytics.15 | `median_duration` | A | `#[cte]` with `row_number()` and `count().over(Window::new())`; middle rows selected, median in application |
| analytics.16 | `funnel_conversion` | A | one `#[cte]` per step: `min(occurred_at)` grouped by visit with `path.like(pattern)` / `name.eq(..)`; joined, step conditions typed; window bound computed per row via `case` |
| analytics.17 | `goal_conversion_rates` | A | `Goal` left join grouped conversions (`count_distinct(visit_id)`), total by scalar subquery |
| analytics.18 | `promo_goal_like_escape` | A | `filter(path.like(pattern))` (LIKE always carries `ESCAPE '\'`), `count()`, `select(path).distinct()` |
| analytics.19 | `batch_scan_revenue` | A | manual keyset loop `filter(id.gt(last)).order_by(id).limit(10_000).select(..).timeout(5s)` |
| analytics.20 | `stream_export_digest` | A | `Event::all().order_by(id).stream(db)` |
| analytics.21 | `replica_dashboard` | A | same query on `db.replica()` |
| analytics.22 | `replica_write_rejected` | R | a typed insert on `Replica` does not compile (by design); the step's `read_only` is reached with `raw::execute` on the replica, mapped to `Error::ReadOnly` |
| analytics.23 | `json_property_filter` | A | `properties.path("plan").as_text().eq("pro")` |
| analytics.24 | `exists_and_count` | A | `exists(db)`; `limit(1001).count_rows(db)` |
| analytics.25 | `distinct_paths_large` | A | `select(count_distinct(path)).scalar`; `select(path).distinct().order_by(path).limit(5)` |
| analytics.26 | `float_roundtrip` | A | `select((id, screen_scale))`; `f64` round-trip policy 9.5 |
| analytics.27 | `device_mix_with_nulls` | A | `group_by((device, country_code.is_null()))`; a `Cond` is a boolean expression |
| analytics.28 | `latest_event_per_visitor` | A | `#[cte]` with `row_number()`, outer `filter(rn.eq(1))` |
| analytics.29 | `rollup_vs_raw` | A | two typed grouped reads, compared in application |
| analytics.30 | `visitors_by_ids_in_list` | A | `id.in_list(ids)` (empty list renders FALSE; long lists bind once, 13) |
| analytics.31 | `ingest_batch` | A | `Event::insert_many(rows).run(tx)` chunked by the bind limit |
| analytics.32 | `visitor_upsert` | A | `Visitor::upsert_many(rows).on_conflict((property_id, anonymous_id)).set(last_seen_at, excluded(last_seen_at)).returning` |
| analytics.33 | `rollup_rebuild_day` | A | `transaction`: `delete_all`, then `Rollup::insert_select(cols, grouped select)` five times |
| analytics.34 | `rollup_incremental_upsert` | A | `upsert(..).on_conflict(key).set(value, value + excluded(value))` |
| analytics.35 | `concurrent_rollup_upsert` | A | same, eight tasks; upsert is atomic on both dialects |
| analytics.36 | `close_stale_visits` | G | G2: "last event more than 30 minutes ago" is typed (`max(occurred_at)` subquery vs bound), but `duration_s` = seconds between two timestamps has no typed expression |
| analytics.37 | `retention_purge` | A | cutoff computed in application; `filter(..).order_by(id).limit(5000).delete_all(db)` in a loop |
| analytics.38 | `goal_backfill` | A | `GoalConversion::insert_select(cols, grouped select with min(..)).on_conflict_ignore()` |
| analytics.39 | `concurrent_goal_backfill` | A | same, two tasks; loser's unique conflict ignored |
| analytics.40 | `resumable_import` | A | per chunk `transaction`: `insert_many` + cursor `change().update` |
| analytics.41 | `import_failing_chunk` | A | chunk fails with `Error::ValueOutOfRange` (client-side check, 9.6); transaction rolls back, cursor unchanged |
| analytics.42 | `savepoint_event_batch` | A | `tx.savepoint(async \|sp\| ..)` per event; failed savepoints roll back alone |
| analytics.43 | `merge_visitor_identity` | A | `transaction`: `update_all` x2, counters by `set(col, col + n)`, `delete` |
| analytics.44 | `delete_property_manual_cascade` | A | `transaction`: batched `limit(5000).delete_all`, then parents |
| analytics.45 | `funnel_reorder` | A | `update_all().set(position, -position)`, then per-row `change()` |
| analytics.46 | `funnel_insert_step` | A | `filter(position.ge(2)).update_all().set(position, position + 1)` via negative trick, `create` |
| analytics.47 | `ingest_float_specials` | A | NaN/inf rejected before send with `Error::ValueOutOfRange`; subnormal written as is |
| analytics.48 | `bulk_device_update` | A | `filter(anonymous_id.in_list(ids)).update_all().set(device, ..)` |
| analytics.49 | `dedupe_events` | A | `filter(id.not_in_query(Event::all().group_by(dup key).select(min(id)))).delete_all` |

## booking

43 steps: 43 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| B01 | `location_offsets_now` | A | `Location::all().order_by(name)`; offsets computed in application (chrono-tz) |
| B02 | `availability_normal_day` | A | typed reads of hours, breaks, slots; availability in application |
| B03 | `availability_gap_day` | A | same; DST gap arithmetic in application |
| B04 | `availability_overlap_day` | A | same |
| B05 | `availability_lord_howe_half_hour` | A | same |
| B06 | `local_to_instant_table` | A | application only (local to instant); one typed read of locations |
| B07 | `bookings_on_local_date` | A | `filter(local_date.eq(d))` and `filter(starts_at.ge(a) & starts_at.lt(b))` |
| B08 | `overlap_query` | A | `filter(starts_at.lt(end) & ends_at.gt(start) & (status.in_list(..) \| (status.eq(Held) & hold_expires_at.gt(now))))` |
| B09 | `customer_upcoming` | A | `customer.related(bookings).filter(..).with(resource).order_by(..)` |
| B10 | `utilization_iso_week` | A | typed read of bookings in the week; minutes summed in application |
| B11 | `daily_counts_lord_howe` | A | `group_by(local_date)` + `count()`; missing dates filled in application |
| B12 | `leap_day` | A | `filter(local_date.eq(2028-02-29))` |
| B13 | `series_weekly_across_dst` | A | series expanded in application; `filter(series_id.eq(..))` |
| B14 | `series_monthly_31` | A | application only after reading the series |
| B15 | `availability_on_closure` | A | typed reads of closures |
| B16 | `waitlist_view` | A | `WaitlistEntry::all().filter(..).with(customer).order_by(position)` |
| B17 | `no_show_rates` | A | `group_by(customer_id).select((count(), count().filter(status.eq(NoShow)))).having(count().ge(5))`; pct in application |
| B18 | `busiest_local_hour_2025` | A | typed read, hour bucket computed in application from the local time column (or G1) |
| B19 | `revenue_by_service_q1` | A | `join(service).join(location).group_by(..).select((count(), sum(price)))` |
| B20 | `lead_time` | A | `select((created_at, starts_at))`, day differences floored in application (G2 would move it to SQL) |
| B21 | `book_normal` | A | `transaction`: `Booking::new()..create(tx)`, `Slot::insert_many(..).run(tx)` |
| B22 | `book_conflict` | A | slot insert hits the unique index: `Error::Unique`, mapped by the app to `validation:slot_taken` |
| B23 | `book_touching` | A | as B21 |
| B24 | `book_outside_hours` | A | application check before any write; `ValidationErrors` from a model-level validator |
| B25 | `book_in_gap` | A | as B21, instant resolved in application |
| B26 | `book_across_overlap` | A | as B21 |
| B27 | `book_over_stale_hold` | A | `transaction`: stale hold `change().status(Expired).update`, slots `delete_all`, new booking |
| B28 | `book_over_live_hold` | A | as B22 |
| B29 | `hold_then_confirm` | A | `create`, then `change().status(Confirmed).hold_expires_at(None).update` |
| B30 | `expire_holds` | A | `transaction`: `filter(status.eq(Held) & hold_expires_at.le(now))` ids, `update_all`, slots `delete_all` |
| B31 | `cancel_and_rebook` | A | `transaction`: `change()..update`, `delete_all`, then B21 |
| B32 | `reschedule_with_fallback` | A | `transaction` with `#[lock_version]` update; second run returns `Error::Unique`, block rolls back |
| B33 | `reschedule_stale_version` | A | `change().update` with caller-supplied version: `Error::Stale` |
| B34 | `materialize_series_with_collisions` | A | per occurrence `tx.savepoint(..)`; collisions (`Error::Unique`) skipped |
| B35 | `materialize_series_gap` | A | same |
| B36 | `close_location_day` | A | `transaction`: `Closure::new()..create`, `update_all().set(status, Cancelled)`, slots `delete_all` |
| B37 | `waitlist_promote` | A | `transaction`: cancel, `order_by(position).for_update().first`, `change().update` |
| B38 | `customer_email_case` | A | normalisation in `before_create` hook; `Error::Unique { constraint }` |
| B39 | `unicode_name_exact` | A | `filter(name.eq("Zoë"))`; binary comparison, no normalisation (9.5) |
| B40 | `race_same_slot` | A | eight tasks; seven get `Error::Unique` |
| B41 | `race_partial_overlap` | A | two tasks; one `Error::Unique` |
| B42 | `race_distinct_slots` | A | 32 tasks on the pool; no conflicts |
| B43 | `lock_wait_on_uncommitted_slot` | A | `transaction_with(TxOptions::new().lock_timeout(..))`: `Error::LockTimeout` (SQLite: `busy_timeout`, single writer) |

## cms

45 steps: 45 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| cms.01 | `page_by_path` | A | NFC in application; `filter(site_id.eq(1) & path_digest.in_list(digests))`, binary `path` compare |
| cms.02 | `breadcrumbs` | A | `page.ancestors().include_self().all(db)` (recursive CTE, cycle-guarded by `max_depth`) |
| cms.03 | `subtree` | A | `filter(path.starts_with("/about/"))` (escaped prefix LIKE) |
| cms.04 | `navigation_tree` | A | `Page::all().filter(parent_id.is_null()).with(children.with(children))`: one query per level; `nav` flag checked in application |
| cms.05 | `post_index_with_tags` | A | `.with(author).with(tags).with_count(comments).paginate(1, 10)`; `tags` is has-many-through the polymorphic `taggings` |
| cms.06 | `comment_thread` | A | `post.related(comments).filter(status.eq(Approved)).order_by(..)`; tree built in application |
| cms.07 | `tagged_items` | A | one query per type: `Post::all().filter(taggings.any(tag_id.eq(t)))`, same for `Page` |
| cms.08 | `tag_cloud` | A | `filter(taggings_count.gt(0)).order_by((taggings_count.desc(), slug, id))` |
| cms.09 | `featured_posts_json` | A | `metadata.path("featured").as_bool().eq(true)` |
| cms.10 | `json_null_vs_sql_null` | A | `metadata.is_null()`, `metadata.eq(Json(Value::Null))`, neither; three `count().filter(..)` in one select |
| cms.11 | `series_lookup_json` | A | `metadata.path("series").path("name").as_text().eq(name)` |
| cms.12 | `version_history_digest` | A | `page.related(versions).order_by(version_number)` |
| cms.13 | `moderation_queue` | A | `Comment::all().filter(status.eq(Pending) & (commentable.is_a::<Post>() & commentable_id.in_query(posts of site) \| ..Page..)).with(commentable).paginate` |
| cms.14 | `attachment_search_like` | A | `filename.contains("100%_")` (wildcards escaped) |
| cms.15 | `attachment_blobs` | A | `select((id, thumbnail))`; `Option<Vec<u8>>` keeps empty vs NULL |
| cms.16 | `orphan_attachment_bytes` | A | `filter(attachable_id.is_null()).group_by(site_id).select((site_id, count(), sum(byte_size)))` |
| cms.17 | `resolve_redirects` | A | loop of `filter(from_path_digest.eq(d)).first`, at most 5 hops |
| cms.18 | `top_posts_per_author` | A | `#[cte]` with `row_number().over(Window::partition_by(author_id).order_by((view_count.desc(), id)))`, `filter(rn.le(n))` |
| cms.19 | `due_for_publishing` | A | `filter(status.eq(Scheduled) & publish_at.le(now)).ids` on both models |
| cms.20 | `page_children_counts` | A | `left_join(children).group_by(id).having(count_of(child.id).gt(0))` with `alias!` |
| cms.21 | `create_page_with_version` | A | `transaction`: `Page::new()..create`, `PageVersion::new()..create` |
| cms.22 | `duplicate_child_slug` | A | `Error::Unique`; block rolls back |
| cms.23 | `duplicate_root_slug` | A | `Error::Unique { constraint }` from the partial root index (declared with `.filter(..)` in the migration) |
| cms.24 | `edit_page_new_version` | A | `transaction`: version `create`, `page.change()..update` under `#[lock_version]` |
| cms.25 | `edit_page_stale` | A | second save returns `Error::Stale` |
| cms.26 | `move_subtree` | A | `transaction`: `page.descendants().include_self().for_update().all`, per-row `change().update`, `Redirect::insert_many` |
| cms.27 | `move_into_own_subtree` | A | descendant check via `descendants().filter(id.eq(new_parent)).count`; `conflict` raised by the app |
| cms.28 | `delete_page_with_children` | A | `page.destroy(db)` returns `Error::ForeignKey` |
| cms.29 | `delete_leaf_page_cleanup` | A | `transaction`: `delete_all` on taggings, comments, versions; counters `set(col, col - n)`; `delete` |
| cms.30 | `publish_due` | A | `transaction_with(TxOptions::new().immediate())`: `.for_update().skip_locked()` (no-op on SQLite), `update_all` |
| cms.31 | `concurrent_publish_due` | A | same, eight tasks |
| cms.32 | `schedule_local_time` | A | local time resolved in application; `change().publish_at(..).update` |
| cms.33 | `approve_comment` | A | `transaction`: `change().status(..).update`, `update_all().set(comments_count, comments_count + 1)` |
| cms.34 | `mark_spam_bulk` | A | `transaction`: `count`, `update_all().set(status, Spam)`, counter decrement |
| cms.35 | `delete_comment_thread` | A | `comment.descendants().count(db)`, `delete`, counter recomputed with a scalar-subquery `set` |
| cms.36 | `tag_find_or_create` | A | slug in application; `Tag::first_or_create` keyed on `(site_id, slug)`; `Tagging` upsert with `on_conflict_ignore` |
| cms.37 | `concurrent_tag_create` | A | `create_or_find`: `Error::Unique` handled by re-reading |
| cms.38 | `upload_attachments` | A | `Attachment::insert_many(rows).returning(tx)` |
| cms.39 | `update_json_metadata` | A | read `Json<Value>`, edit in application, `change().metadata(..).update`; 64-bit integers round-trip exactly (9.4) |
| cms.40 | `savepoint_import_pages` | A | nested `tx.savepoint(async \|sp\| sp.savepoint(..))` |
| cms.41 | `deep_savepoints` | A | five nested `savepoint` calls; returning `Err` rolls a level back |
| cms.42 | `concurrent_redirect_hits` | A | `filter(id.eq(7)).update_all().set(hits, hits + 1).set(last_hit_at, now)` |
| cms.43 | `rename_slug_with_redirects` | A | as cms.26 |
| cms.44 | `purge_old_versions` | A | per batch `transaction`: `filter(page_id.in_list(batch) & (page_id, id).in_query(ranked cte with rn > 2)).delete_all` |
| cms.45 | `export_posts_stream` | A | `Post::all().batches(500, db)` (id keyset) |

## commerce

45 steps: 45 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| commerce.01 | `catalog_page` | A | `Product::active().with(variants).paginate(1, 24)` |
| commerce.02 | `product_stock` | A | `join(levels).join(warehouse).filter(warehouse.active).group_by(variant.id).select(sum(on_hand - reserved))` |
| commerce.03 | `legacy_compare_at` | A | `filter(cast::<Decimal>(compare_at_price_cents).gt(price * 100))` |
| commerce.04 | `customer_order_history` | A | `customer.related(orders).with(lines).with(payments)` |
| commerce.05 | `order_lookup_exact` | A | `filter(number.in_list(inputs))`; text equality is binary on both dialects |
| commerce.06 | `revenue_by_day` | A | `group_by(date(placed_at)).select((date(placed_at), count(), sum(total)))` |
| commerce.07 | `top_products_by_units` | A | `LineItem` inner joins `variant`, `product`, `order`; `group_by(product.id)`, `sum(quantity)` |
| commerce.08 | `customer_ltv_rank` | A | `select((id, total_spent, rank().over(Window::order_by(total_spent.desc()))))` |
| commerce.09 | `average_order_value` | A | `select((count(), sum(total)))`; division in application |
| commerce.10 | `low_stock` | A | `filter((on_hand - reserved).lt(5))` with joins |
| commerce.11 | `discount_lookup` | A | `filter(lower(code).eq(input.to_lowercase()))` |
| commerce.12 | `orders_needing_capture` | A | `filter(payments.any(kind.eq(Authorization) & status.eq(Succeeded)) & payments.none(kind.eq(Capture)))` |
| commerce.13 | `guest_vs_registered` | A | `group_by(customer_id.is_null())` + `count()` |
| commerce.14 | `in_list_skus` | A | `sku.in_list(list)`; 40,000 values bind once (13) |
| commerce.15 | `payment_reconciliation` | A | `Payment` join `order`, `group_by((order.status, kind))`, `sum(amount)` |
| commerce.16 | `paid_orders_keyset_walk` | A | `.filter(placed_at.is_not_null()).order_by((placed_at.desc(), id.desc())).keyset(100)` |
| commerce.17 | `create_customer_normalised` | A | normalise in `before_create`; second insert `Error::Unique` |
| commerce.18 | `place_order` | A | `transaction`: locked reads `.for_update()`, `Order::new()..create`, `LineItem::insert_many`, `update_all().set(reserved, reserved + q)` |
| commerce.19 | `place_order_idempotent_replay` | A | `create_or_find` on the idempotency key |
| commerce.20 | `place_order_out_of_stock` | A | guarded `update_all` affects 0 rows; block returns the app's error and rolls back |
| commerce.21 | `concurrent_last_units` | A | `filter(id.eq(l) & (on_hand - reserved).ge(q)).update_all()`; row count decides |
| commerce.22 | `concurrent_idempotency_race` | A | `create_or_find`; losers read the winner's row |
| commerce.23 | `concurrent_single_use_code` | A | guarded counter update `filter(used_count.lt(max_uses))`; loser gets 0 rows |
| commerce.24 | `capture_payment` | A | `transaction`: `Payment::new()..create`, `order.change()..update` (`lock_version`) |
| commerce.25 | `capture_stale` | A | second run `Error::Stale` |
| commerce.26 | `partial_refund` | A | `transaction`: `Order::all().for_update().find(id)`, check, `create`, `change().update` |
| commerce.27 | `full_refund_restock` | A | as commerce.26 plus `Movement::insert_many` and `update_all` on levels |
| commerce.28 | `cancel_pending_order` | A | `transaction`: `change().update`, grouped read of reservations, `update_all().set(reserved, reserved - q)` |
| commerce.29 | `cancel_paid_rejected` | A | model-level validator returns `ValidationErrors` |
| commerce.30 | `fulfil_order` | A | as commerce.28 with two movement rows per level |
| commerce.31 | `deadlock_opposite_order` | A | `transaction_with(TxOptions::new().retry(Retry::times(n)))`; `Error::Deadlock` is retryable (SQLite: `immediate()`, serialised) |
| commerce.32 | `stock_count_adjust` | A | `.for_update().find` inside `transaction_with(..immediate())`, `change().update`, movement `create` |
| commerce.33 | `nowait_lock` | A | `.for_update().nowait()` returns `Error::LockTimeout` (SQLite: `busy_timeout = 0`) |
| commerce.34 | `bulk_price_increase` | A | `update_all().set(price, round(price * factor, 2)).set(lock_version, lock_version + 1).set(updated_at, now)` |
| commerce.35 | `upsert_variants` | A | `Variant::upsert_many(rows).on_conflict(sku).update((price, title)).returning` |
| commerce.36 | `merge_customers` | A | `transaction`: `update_all` x2, `set(orders_count, orders_count + n)`, `delete` |
| commerce.37 | `delete_variant_detach_lines` | A | `levels.any(on_hand.gt(0))` check, then `delete`; `dependent = nullify` on lines |
| commerce.38 | `savepoint_receive_shipment` | A | `tx.savepoint` per row; failing rows skipped |
| commerce.39 | `zero_total_order` | A | as commerce.18 |
| commerce.40 | `money_overflow` | A | second call: `Error::ValueOutOfRange` (decimal precision checked before send on SQLite, by the server on Postgres) |
| commerce.41 | `rounding_half_away` | A | rounding half away from zero in application (`Decimal::round_dp_with_strategy`) |
| commerce.42 | `ledger_running_balance` | A | `sum(case().when(reason.in_list(..), delta).otherwise(0)).over(Window::order_by((created_at, id)))` |
| commerce.43 | `abandoned_order_cleanup` | A | loop: `.filter(.. & payments.none(..)).order_by(id).limit(200).ids`, `transaction`: `delete_all` |
| commerce.44 | `customer_export_stream` | A | `Customer::all().batches(1000, db)` |
| commerce.45 | `counter_audit_recompute` | A | count with correlated `scalar` subqueries in `filter`; `update_all().set(orders_count, subquery).set(total_spent, coalesce(subquery, 0))` |

## jobs

44 steps: 44 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| J01 | `queue_overview` | A | `Queue` left join jobs, `count().filter(status.eq(..))` per status, `group_by(queue.id)` |
| J02 | `status_histogram` | A | `group_by(status)` + `count()` |
| J03 | `peek_next` | A | `Job::claimable(queue).order_by((priority, run_at, id)).limit(20)` (a scope) |
| J04 | `queue_latency` | A | `group_by(queue_id).select(min(run_at))`; seconds computed in application |
| J05 | `failed_page` | A | `filter(status.eq(Failed)).order_by((finished_at.desc(), id.desc())).paginate(3, 25)` |
| J06 | `job_detail` | A | `.with(queue).with(executions.order_by(attempt)).one(db)` |
| J07 | `batch_progress_literal_prefix` | A | `label.starts_with("nightly_")` (wildcards escaped) |
| J08 | `stale_workers` | A | `filter(last_heartbeat_at.lt(now - 5min))`, bound computed in application |
| J09 | `jobs_for_tenant` | A | `args.path("tenant_id").as_i64().eq(42)`; `as_i64` is NULL for a JSON string |
| J10 | `class_failure_counts` | A | `filter(status.eq(Failed) & job_class.starts_with("Billing::")).group_by(job_class)` |
| J11 | `ids_in_lists` | A | `id.in_list(ids)`; 70,000 ids bind once |
| J12 | `chain_walk` | A | `job.ancestors().include_self().all(db)`, reversed in application |
| J13 | `worker_load` | A | `Worker` left join `Job` on `locked_by.eq(worker.name)` (explicit `join_on`, no FK), `count_of(job.id)` |
| J14 | `execution_stats_24h` | A | `Execution` join `job`, `group_by(job.job_class)`, `count()`, `count().filter(error.is_not_null())`, `avg(duration_ms)` |
| J15 | `recurring_due_at_tick` | A | `filter(enabled.eq(true) & executions.none(tick_at.eq(t)))` |
| J16 | `orphan_locks` | A | `filter(status.eq(Claimed) & locked_by.not_in_query(Worker::all().select(name)))` |
| J17 | `enqueue` | A | `Job::new()..create(db)` |
| J18 | `enqueue_idempotent` | A | `first_or_create` on `(queue_id, idempotency_key)` |
| J19 | `enqueue_scheduled` | A | `create` with `run_at = now + 1h` (application) |
| J20 | `bulk_enqueue_batch` | A | `transaction`: `Batch::new()..create`, `Job::insert_many(rows).run(tx)` |
| J21 | `bulk_enqueue_skip_duplicates` | A | `insert_many(rows).on_conflict_ignore().returning_keys(tx)` |
| J22 | `promote_scheduled` | A | `filter(status.eq(Scheduled) & run_at.le(now)).update_all().set(status, Ready)` |
| J23 | `unblock_children` | A | `filter(status.eq(Blocked) & parent.exists(status.eq(Succeeded))).update_all()` |
| J24 | `claim_one` | A | `transaction_with(..immediate())`: `.for_update().skip_locked().limit(1).first`, limit check, `change().update`, execution `create` |
| J25 | `claim_ten` | A | same with `limit(10).all` then `filter(id.in_list(ids)).update_all()` |
| J26 | `complete_batch_member` | A | `transaction`: `change()..update`, batch counters `set(pending_jobs, pending_jobs - 1)` |
| J27 | `fail_with_retry` | A | `transaction`: execution `change().update` (JSON error), job `change()` with backoff computed in application |
| J28 | `fail_exhausted` | A | as J27, terminal status |
| J29 | `discard_old_failed` | A | `filter(..).update_all().set(status, Discarded)` |
| J30 | `retry_failed` | A | `change()..update`; `max_attempts` from the loaded value |
| J31 | `cancel_optimistic` | A | `change().update` under `#[lock_version]`; second returns `Error::Stale` |
| J32 | `reap_dead_workers` | A | per worker `transaction`: `update_all` on held jobs, worker `delete` |
| J33 | `prune_succeeded` | A | loop of `transaction`: `.order_by(id).limit(1000).delete_all` |
| J34 | `pause_blocks_claim` | A | `change().paused(true).update`; claim scope filters paused queues |
| J35 | `recurring_enqueue` | A | per key `transaction`: `RecurringExecution::new()..create`, `Job::new()..create` |
| J36 | `delete_queue_restrict` | A | `queue.destroy(db)`: `Error::ForeignKey`, then success |
| J37 | `savepoint_completion_batch` | A | `tx.savepoint` per job |
| J38 | `drain_8_workers` | A | J24 loop on eight tasks; SQLite serialises through `immediate()` |
| J39 | `drain_32_workers_batched` | A | J25 loop on 32 tasks |
| J40 | `concurrency_limit_race` | A | limit check under `.for_update()` on the queue row inside the claim transaction |
| J41 | `recurring_two_schedulers` | A | `create` then `Error::Unique` for the loser |
| J42 | `idempotency_race` | A | `create_or_find` |
| J43 | `crash_mid_claim` | A | dropped transaction rolls back; pool discards the connection (`Error::ConnectionLost { phase: InTransaction }`), next checkout is healthy |
| J44 | `lock_timeout_vs_skip` | A | `.for_update()` with `lock_timeout(200ms)`: `Error::LockTimeout`; `.skip_locked()` returns no row |

## ledger

43 steps: 42 A, 0 R, 1 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| G01 | `chart_of_accounts` | A | roots by `filter(parent_id.is_null())`, `descendants()` rows with depth; pre-order assembled in application |
| G02 | `trial_balance` | A | `Entry` join `journal`, `account`; `sum(amount).filter(amount.gt(0))`, `sum(amount).filter(amount.lt(0))`, `group_by((account.code, currency))` |
| G03 | `account_statement` | A | opening by `sum` before the range; lines with `sum(amount).over(Window::order_by((effective_date, id)))` |
| G04 | `balance_sheet` | A | `group_by(account.kind)` with `sum(case()..)` for sign per kind |
| G05 | `income_statement_2025` | A | `group_by((account.code, account.kind))`, `sum(amount)`; net in application |
| G06 | `journal_detail` | A | `Journal::all().with(entries.with(account)).one(db)` |
| G07 | `unbalanced_journals` | A | `Entry::all().group_by((journal_id, currency)).having(sum(amount).ne(0)).select(journal_id).distinct()` |
| G08 | `available_balance` | A | account read plus `sum(amount)` of active holds; arithmetic in application |
| G09 | `fx_revaluation` | A | balances by typed grouped read, latest rate per currency via `#[cte]` + `row_number()`; conversion and rounding in application |
| G10 | `largest_journals_2025` | A | `group_by(journal.id).select(sum(amount).filter(amount.gt(0))).order_by(..).limit(10)` |
| G11 | `periods_of_book` | A | `filter(starts_on.between(..)).order_by(starts_on)` |
| G12 | `monthly_activity_2025` | G | G1: month truncation of `effective_date`; today group by day and fold in application, or `Expr::raw` |
| G13 | `snapshot_drift` | A | `Snapshot` filter `balance.ne(correlated sum subquery)` |
| G14 | `keyset_vs_offset` | A | `.keyset(50)` seek with cursor vs `.offset(100).limit(50)` |
| G15 | `hold_list` | A | `account.related(holds).filter(status.eq(Active)).order_by((expires_at, reference))` |
| G16 | `post_simple` | A | `transaction`: `Journal::new()..create`, `Entry::insert_many`, `update_all().set(balance, balance + amt)` |
| G17 | `post_unbalanced` | A | model-level validator on the posting changeset: `ValidationErrors` |
| G18 | `post_into_closed_period` | A | period read + validator |
| G19 | `post_idempotent_existing_ref` | A | `first_or_create` on `external_ref` |
| G20 | `post_multi_currency` | A | as G16; per-currency balance check in the validator |
| G21 | `post_zero_decimal_currency` | A | scale check in the validator against the currency's exponent |
| G22 | `allocate_with_remainder` | A | allocation in application (`Decimal`), then G16 |
| G23 | `reverse_journal` | A | `transaction`: read with entries, mirrored `insert_many` |
| G24 | `reverse_twice` | A | `Error::Unique { constraint }` on `reverses_id` |
| G25 | `close_period` | A | `transaction`: `exists`, `Snapshot::insert_select(cols, grouped select)`, `change().status(Closed).update` |
| G26 | `place_hold` | A | `transaction`: `.for_update().find`, hold `create` |
| G27 | `place_hold_insufficient` | A | as G26; validator error |
| G28 | `capture_hold` | A | `transaction`: G16 + hold `change().update` |
| G29 | `expire_holds` | A | `transaction`: references read with `.for_update()`, then `update_all().set(status, Expired)` |
| G30 | `rename_account_optimistic` | A | `change().name(..).update` under `#[lock_version]`: second is `Error::Stale` |
| G31 | `savepoint_import` | A | `tx.savepoint` per journal |
| G32 | `nested_savepoints_depth5` | A | five nested `savepoint` calls |
| G33 | `rollback_whole` | A | block returns `Err`: everything rolls back |
| G34 | `bulk_backfill` | A | `transaction`: `Journal::insert_many(..).returning_keys`, `Entry::insert_many`, one balance `update_all` |
| G35 | `recompute_balances` | A | `Account::all().update_all().set(balance, coalesce(subquery sum, 0)).set(entries_count, subquery count)` |
| G36 | `decimal_extremes` | A | validator for scale; `Error::ValueOutOfRange` at `decimal(19,4)` limits |
| G37 | `serializable_transfers` | A | `transaction_with(TxOptions::new().isolation(Serializable).retry(Retry::times(n).backoff(..)))` |
| G38 | `write_skew_overdraft_group` | A | same; one task ends `rejected` after retry re-runs the whole block |
| G39 | `deadlock_opposite_transfers` | A | `Error::Deadlock` retried by `transaction_with(..retry..)` |
| G40 | `idempotent_post_race` | A | `create_or_find` inside the posting transaction (savepoint around the insert) |
| G41 | `hold_race` | A | `.for_update().find` serialises the eight holds |
| G42 | `connection_lost_on_commit` | A | `Error::ConnectionLost { phase: Commit }`, `outcome_unknown()` is true; state checked on a fresh connection |
| G43 | `statement_timeout_report` | A | `.timeout(1ms)` / `TxOptions::statement_timeout`: `Error::StatementTimeout { by }`; self-join via `alias!` |

## legacy

43 steps: 42 A, 0 R, 1 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| L01 | `find_customer_padded_key` | A | `Customer::find("ACME", db)` with `#[column(char = 8)]` (D1965): the key is padded on bind, trimmed on read; `tests/sr_char.rs` |
| L02 | `find_customer_missing` | A | `Error::NotFound` |
| L03 | `wide_row_read` | A | `Customer::find`; 120 `#[column(name = "..")]` fields |
| L04 | `customers_by_state` | A | `filter(status.eq("A")).group_by(state)` + `count()` |
| L05 | `city_trimmed_equality` | A | `filter(city.eq("SPRINGFIELD"))`; a `char = N` column pads the value it compares (D1965), or `rtrim(city)` explicitly |
| L06 | `order_with_lines` | A | `Order::all().with(lines.order_by(line_no)).find(db, 100001)`; `#[model(table_name = "order")]`, identifiers always quoted |
| L07 | `cash_sales_2025` | A | `filter(cust_no.is_null() & order_date.between(..)).select((count(), coalesce(sum(total), 0)))` |
| L08 | `recent_orders_with_customer` | A | `.left_join(customer).select((order_no, order_date, customer::custname))`; join on a `char = N` key compares padded (D1965) |
| L09 | `order_matrix_reserved` | A | `group_by((r#type, status))` + `count()`; reserved names are plain quoted columns |
| L10 | `desc_contains_literal_percent` | A | `desc.contains("50%")` |
| L11 | `stock_by_triple` | A | `Stock::find(db, (item, whse, bin))`: composite key |
| L12 | `stock_by_triple_list` | A | `filter((itemno, whse, bin).in_list(keys))` (row-value IN; OR-of-ANDs where the dialect lacks it) |
| L13 | `group_subtree_items` | A | `Query::<Group>::descendants_of(Group::code, Group::parent, root)` as `Item::group_code.in_query(..)` (D1964) |
| L14 | `group_path` | A | `Query::<Group>::ancestors_of(..)` (D1964), reversed |
| L15 | `rep_hierarchy` | A | `descendants_of(SalesRep::rep_code, SalesRep::manager, root)`, depth read off the parent links (D1964) |
| L16 | `customers_without_orders` | A | `filter(orders.none())` (NOT EXISTS) |
| L17 | `view_over_credit` | A | `#[model(view, table_name = "V_CUST_OPEN")]`; `filter(open_total.gt(credlim))`, column-to-column comparison |
| L18 | `view_single` | A | `CustOpen::all().filter(custno.eq("ACME")).one` |
| L19 | `notes_for_customer` | A | `filter(note_type.eq("C") & note_key.eq("ACME")).order_by(seq)` |
| L20 | `notes_for_customer_orders` | A | order ids read, `note_key.in_list(ids.map(to_string))`; no FK, so no declared relation |
| L21 | `audit_trail_no_pk` | A | `#[model(primary_key = none)]`: `filter(..).all`; keyless models have reads and `insert_many` only |
| L22 | `weight_buckets` | A | four `count().filter(..)` in one select; `-0.0 = 0` holds in SQL on both dialects |
| L23 | `customer_prices` | A | typed reads of list price and discount; rounding in application with `Decimal` |
| L24 | `distinct_states` | A | `select(state).distinct().order_by(state)` |
| L25 | `items_by_group_nulls_first` | A | `group_by(group).order_by(group.asc().nulls_first())` |
| L26 | `late_shipments_2025` | A | `days_between(Order::ship_date, Order::order_date).gt(14)` in the filter (D1963) |
| L27 | `rep_sales_ytd` | A | `Rep` left join customers, `sum(sls01 + sls02)`, `coalesce(.., 0)` |
| L28 | `create_order_with_counter` | A | `transaction`: `NextNum::all().for_update().find("ORDER")`, `change().value(v + 1).update`, `Order::new()..create` |
| L29 | `add_line_next_number` | A | `select(max(line_no)).scalar` in a transaction, `create`, order total `update` |
| L30 | `update_line_by_composite_key` | A | `OrderLine::find(db, (100001, 2))`, `change().qty(..).ext(..).update` |
| L31 | `delete_line_by_composite_key` | A | `line.destroy(tx)`; composite key in WHERE |
| L32 | `upsert_stock_triple` | A | `Stock::upsert_many(rows).on_conflict((itemno, whse, bin)).update((qty, lastcount))` |
| L33 | `transfer_stock` | A | `transaction`: guarded `update_all().set(qty, qty - n)`, destination upsert with `set(qty, qty + excluded(qty))` |
| L34 | `retire_rep` | A | `transaction`: two `update_all().set(rep, None)`, `delete` |
| L35 | `delete_customer_restricted` | A | `Error::ForeignKey` |
| L36 | `delete_customer_with_notes` | A | `transaction`: `Note` `delete_all`, customer `delete` |
| L37 | `rename_item_key` | A | `transaction`: copy `create`, `update_all` on referencing tables, old row `delete` |
| L38 | `audit_append_and_purge` | A | `AuditLog::insert_many(rows).run`, `filter(..).delete_all` |
| L39 | `hold_customer_orders` | A | `filter(status.eq("OP") & cust_no.in_query(Customer::all().filter(status.eq("H")).select(custno))).update_all()` |
| L40 | `user_login` | A | `#[model(table_name = "user")]`; `change().last_login(today).update`; `count` |
| L41 | `update_one_wide_column` | A | `change().bal03(..).udf17(..).update`: only the two changed columns are in the SET list |
| L42 | `counter_race` | A | L28 on eight tasks; the counter row lock serialises (SQLite: `immediate()`) |
| L43 | `stock_transfer_race` | A | `transaction_with(TxOptions::new().retry(..), ..)`; a real PostgreSQL deadlock (`tests/sr_deadlock.rs`, D789) aborts one transfer with `Error::Deadlock` and the retry lands it. SQLite has no row locks: dialect skip, the corpus step runs the two transfers back to back |

## messaging

43 steps: 43 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| M01 | `conversation_list` | A | `Membership` join `conversation`, `select((.., last_message_seq - last_read_seq, muted))` |
| M02 | `history_latest_page` | A | `conv.related(messages).order_by(seq.desc()).limit(50)` |
| M03 | `keyset_walk` | A | `.order_by((created_at, seq)).keyset(100)` (row-value comparison rendered per dialect) |
| M04 | `offset_vs_keyset` | A | `.offset(600).limit(100)` vs `.keyset(100).after(cursor)` |
| M05 | `thread_view` | A | `root.related(replies).with_deleted().order_by(seq)` |
| M06 | `deep_preload_tiny` | A | `.with(conversations.with(messages.filter(..).with(sender).with(replies.with(reactions.with(user.with(devices)))).with(reactions..)))`: one query per level |
| M07 | `mentions_inbox` | A | `Message::all().filter(mentions.any(user_id.eq(u)) & conversation.exists(workspace_id.eq(w)))` |
| M08 | `search_case_sensitive` | A | `body.contains("Café")`; `contains` is case-sensitive on both dialects (`instr`/`strpos`) |
| M09 | `search_literal_wildcards` | A | `body.contains(..)` with `%`, `_`, `\` escaped |
| M10 | `attachments_of_message` | A | `message.related(attachments).order_by(filename)`; `i64` size, `Json`, `Option<Vec<u8>>` |
| M11 | `in_list_lookup` | A | `id.in_list(uuids)`; empty list short-circuits without a query |
| M12 | `uuid_case_input` | A | UUID parsed in application (`Uuid::parse_str` accepts both forms); `find` |
| M13 | `json_metadata_filter` | A | `metadata.path("width").as_f64().ge(1000.0)`; non-numbers are NULL |
| M14 | `reaction_summary` | A | `group_by(emoji)` + `count()`; first users via `#[cte]` + `row_number().over(partition_by(emoji).order_by(handle))` |
| M15 | `active_senders_week` | A | `group_by(conversation_id).select(count_distinct(sender_id))` |
| M16 | `unread_total` | A | `select((coalesce(sum(greatest(last_message_seq - last_read_seq, 0)), 0), count().filter(..)))` |
| M17 | `send_message` | A | `transaction`: conversation `.for_update().find`, `Message::new().id(..)..create`, `Mention::insert_many`, counters |
| M18 | `send_idempotent` | A | `create_or_find` on `(conversation_id, client_msg_id)` |
| M19 | `send_reply` | A | as M17 plus `set(reply_count, reply_count + 1)` |
| M20 | `edit_twice` | A | `transaction`: `MessageEdit::new()..create`, `change().body(..).edited_at(..).update` |
| M21 | `soft_delete` | A | `message.destroy(tx)` on a `#[soft_delete]` model with body cleared in `before_destroy`; children `delete_all` |
| M22 | `reaction_toggle` | A | `upsert(..).on_conflict(..).ignore()`; `delete_all` returning the row count |
| M23 | `mark_read_monotonic` | A | `update_all().set(last_read_seq, least(greatest(last_read_seq, v), conversation max))` |
| M24 | `bulk_import` | A | `transaction` per chunk: `Message::insert_many(rows).run(tx)`, counters once |
| M25 | `bulk_upsert_devices` | A | `Device::upsert_many(rows).on_conflict(token).update((user_id, last_seen_at))` |
| M26 | `bulk_add_members` | A | `Membership::insert_select(cols, User::all()..order_by(id).limit(1000).select(..)).on_conflict_ignore()` |
| M27 | `mark_all_read` | A | `update_all().set(last_read_seq, Conversation scalar subquery correlated on conversation_id)` |
| M28 | `leave_last_owner` | A | `transaction`: `delete`, `order_by(joined_at).for_update().first`, `change().role(Owner).update` |
| M29 | `deactivate_user` | A | `transaction`: `change().update`, `delete_all` x2, owner rule as M28 |
| M30 | `purge_conversation` | A | loop of `transaction`: `.order_by(seq).limit(500).ids`, children `delete_all`, messages `force_delete_all` |
| M31 | `dm_get_or_create` | A | `first_or_create` on `dm_key`, memberships `insert_many` |
| M32 | `dm_key_conflict` | A | `Error::Unique { constraint }` |
| M33 | `recount_counters` | A | `update_all().set(message_count, subquery count).set(last_message_seq, coalesce(subquery max, 0)).set(last_message_at, subquery max)` |
| M34 | `hard_delete_root` | A | `message.force_destroy(db)`; the database does SET NULL / CASCADE |
| M35 | `duplicate_attachment` | A | `Error::Unique` |
| M36 | `long_body_roundtrip` | A | `create` and read back; text is bound, never interpolated |
| M37 | `blob_roundtrip` | A | `Attachment::insert_many(..)`; 1 MiB `Vec<u8>` bound as blob |
| M38 | `concurrent_send` | A | `transaction_with(..retry(Retry::times(n)))` around M17 |
| M39 | `dm_race` | A | `create_or_find` |
| M40 | `reaction_race` | A | `on_conflict(..).ignore()`; counter incremented only when a row was inserted |
| M41 | `mark_read_race` | A | `update_all().set(last_read_seq, greatest(last_read_seq, v))`: monotonic in one statement |
| M42 | `pool_size_one` | A | pool `max_connections(1)`, `acquire_timeout(5s)`; a statement holds a connection only while it runs |
| M43 | `cancel_mid_bulk` | A | dropping the future rolls the open chunk back and returns the connection clean (7.4) |

## saas

46 steps: 46 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| saas.01 | `resolve_tenant` | A | `filter(subdomain.eq(input.to_lowercase()))`; `#[soft_delete]` filter implicit |
| saas.02 | `member_accounts_for_user` | A | `Account::all().filter(memberships.any(user_id.eq(u) & accepted_at.is_not_null()))` with role selected through `join` |
| saas.03 | `project_list` | A | `account.related(projects).with(lead)`; `lead` is `Option<User>` |
| saas.04 | `cross_tenant_guard` | A | `filter(id.eq(p) & account_id.eq(1)).first` per id |
| saas.05 | `issue_index_page` | A | `.filter(status.in_list(..)).order_by(..).paginate(2, 25)` |
| saas.06 | `issue_search_like` | A | `lower(title).contains(q.to_lowercase())` |
| saas.07 | `issue_detail_preload` | A | `.with(project).with(reporter).with(assignee).with(labels).with(comments.with(author)).one` |
| saas.08 | `my_open_issues` | A | `.join(project).filter(assignee_id.eq(u) & status.not_in_list(..))`; joined soft-delete filter applied |
| saas.09 | `status_counts` | A | `group_by(status)` + `count()`; zero keys filled in application |
| saas.10 | `label_usage` | A | `Label` `left_join` issues through `issue_labels` (live filter in the ON clause), `count_of(issue::id)` |
| saas.11 | `overdue_by_assignee` | A | `filter(due_on.lt(today) & status.in_list(..)).group_by(assignee_id)` |
| saas.12 | `activity_feed_keyset` | A | `.order_by((created_at.desc(), id.desc())).keyset(50)` |
| saas.13 | `audit_for_issue_polymorphic` | A | `#[polymorphic(User, ApiKey)] actor`; `.with(actor)` loads one query per type into `ActorRecord` |
| saas.14 | `members_with_roles` | A | `.with(user)`; `accepted_at.is_some()` in application |
| saas.15 | `seat_usage` | A | `filter(account_id.in_list(ids) & role.ne(Guest) & accepted_at.is_not_null()).group_by(account_id)` |
| saas.16 | `in_list_bounds` | A | `id.in_list(list)` |
| saas.17 | `api_key_authenticate` | A | `filter(token_digest.eq(d)).first`; acceptance rule in application |
| saas.18 | `exists_checks` | A | `.exists(db)` twice per account |
| saas.19 | `distinct_people` | A | `select((count_distinct(reporter_id), count_distinct(assignee_id)))` |
| saas.20 | `points_closed_by_day` | A | `group_by(date(closed_at)).select(sum(estimate_points))` |
| saas.21 | `created_on_local_day` | A | UTC range in application, `created_at` range filter |
| saas.22 | `soft_delete_visibility` | A | `count()`, `.with_deleted().count()`, `.only_deleted().count()` |
| saas.23 | `create_issue` | A | `transaction`: `Project::all().for_update().find`, `Issue::new()..create`, `change().next_issue_number(n + 1).update` |
| saas.24 | `create_issue_number_overflow` | A | `Error::ValueOutOfRange` before send: `i32` field cannot hold the value (compile-time type, checked arithmetic in the app; on SQLite also the range CHECK, 9.6) |
| saas.25 | `close_issue` | A | `transaction`: `change()..update` (`lock_version`), `AuditEvent::new()..create` |
| saas.26 | `update_issue_noop` | A | `change()` with equal values sends no statement and returns the record |
| saas.27 | `optimistic_lock_conflict` | A | `Error::Stale` for B |
| saas.28 | `concurrent_issue_creation` | A | saas.23 on eight tasks (SQLite: `immediate()`) |
| saas.29 | `soft_delete_project_cascade` | A | `transaction`: `project.destroy(tx)` (soft), issues `update_all().set(deleted_at, now)` |
| saas.30 | `restore_project_key_conflict` | A | `project.restore(tx)`: `Error::Unique` from the partial index |
| saas.31 | `bulk_relabel` | A | `IssueLabel::insert_select(cols, Issue::all().filter(..).select((id, val(2), val(now)))).on_conflict_ignore()` |
| saas.32 | `remove_member_unassign` | A | `transaction`: `membership.delete`, `update_all().set(assignee_id, None)` |
| saas.33 | `remove_last_owner_rejected` | A | `count` inside the transaction, validator error |
| saas.34 | `accept_invitation` | A | `transaction`: `.for_update().first`, checks, `Membership::new()..create`, `change().update` |
| saas.35 | `accept_expired_invitation` | A | as saas.34; validation |
| saas.36 | `concurrent_accept_same_invitation` | A | `filter(id.eq(i) & accepted_at.is_null()).update_all().set(accepted_at, now)`; row count 0 means lost |
| saas.37 | `revoke_stale_api_keys` | A | `transaction`: `.ids`, `filter(id.in_list(ids)).update_all().set(revoked_at, now)` |
| saas.38 | `hard_delete_account` | A | `account.force_destroy(db)`; cascades in the database |
| saas.39 | `savepoint_partial_import` | A | `tx.savepoint` per row; `Error::NotNull` rows skipped |
| saas.40 | `nested_savepoints` | A | nested `savepoint` |
| saas.41 | `settings_json_merge` | A | typed `Json<Settings>` or `Json<Value>` edited in application; `change().settings(..).update` |
| saas.42 | `touch_last_sign_in` | A | `update_all().set(last_sign_in_at, now).set(sign_in_count, sign_in_count + 1)` (a bare UPDATE) |
| saas.43 | `concurrent_sign_in_counter` | A | same, 32 tasks; SQL increment is atomic |
| saas.44 | `estimate_rounding` | A | rounding in application (`Decimal`); third write is `Error::ValueOutOfRange` |
| saas.45 | `purge_old_audit_batches` | A | loop: `.order_by(id).limit(1000).ids`, `filter(id.in_list(ids)).delete_all` |
| saas.46 | `stream_export_issues` | A | `Issue::all().with_deleted().filter(account_id.eq(1)).batches(500, db)` |

## social

45 steps: 45 A, 0 R, 0 G.

| Step | Name | Class | Loco API |
|---|---|:-:|---|
| social.01 | `profile_lookup` | A | `filter(lower(username).eq(input.to_lowercase()))` |
| social.02 | `home_timeline` | A | `TimelineEntry` filtered with `author_id.not_in_query(mutes)` and the visibility condition, `.with(post.with(author).with(repost_of.with(author)).with(quote_of.with(author)))`; two `in_list` queries for viewer flags |
| social.03 | `timeline_keyset_walk` | A | same query with `.keyset(7)` |
| social.04 | `keyset_equals_offset` | A | `.keyset(7)` vs `.offset(n).limit(7)` |
| social.05 | `timeline_fanout_on_read` | A | `Post::all().filter(author_id.in_query(Follow::all().filter(..).select(followee_id)) & visibility cond)` |
| social.06 | `followers_page` | A | `select((.., exists(Follow::all().filter(correlated))))` + `paginate` |
| social.07 | `mutuals` | A | `alias!(Back: Follow)`; `join_on::<Back, _>(..)` both directions accepted |
| social.08 | `friends_of_friends` | A | `in_query` / `not_in_query` chain, `group_by(id)`, `count()` |
| social.09 | `thread_view` | A | `filter(root_id.eq(r) \| id.eq(r))`; tree in application |
| social.10 | `likers_preview` | A | `#[cte]` with `row_number().over(partition_by(post_id)..)`; or `likers.limit_per_parent(3)` on preload |
| social.11 | `hashtag_feed` | A | `Post::all().filter(hashtags.any(name.eq("rust")) & visibility cond).order_by(..).limit(20)` |
| social.12 | `trending_hashtags` | A | `Hashtag` join posts, `count_distinct(post::id)`, `group_by`, `limit(10)` |
| social.13 | `unread_counts` | A | `filter(recipient_id.in_list(ids) & read_at.is_null()).group_by(recipient_id)`; zeros in application |
| social.14 | `notifications_page` | A | `.with(actor).with(post).filter(actor_id.not_in_query(mutes))` |
| social.15 | `blocked_visibility` | A | typed read of posts + blocks; rule V in application |
| social.16 | `username_prefix_search` | A | `lower(username).starts_with(prefix.to_lowercase())` |
| social.17 | `posting_activity` | A | `group_by(date(created_at))` with `lag(count()).over(..)` and `sum(count()).over(..)` |
| social.18 | `most_liked_recent` | A | `#[cte]` with `dense_rank().over(Window::order_by(likes_count.desc()))` |
| social.19 | `who_to_follow_counts` | A | `select((id, followers_count, scalar subquery count))` |
| social.20 | `conversation_participants` | A | `join(author).group_by(author.id)` + `count()` |
| social.21 | `bulk_profile_fetch` | A | `id.in_list(ids)` |
| social.22 | `follow_public` | A | `transaction`: `Follow::new()..create`, two `update_all().set(c, c + 1)` (or `counter_cache`) |
| social.23 | `follow_private_then_accept` | A | two transactions: `create` + notification; `change().accepted_at(now).update` + counters |
| social.24 | `follow_blocked_rejected` | A | `exists` check; `forbidden` raised by the app |
| social.25 | `follow_self_rejected` | A | `Error::Check { constraint }` |
| social.26 | `block_cascade` | A | `transaction`: `create`, `delete_all` with row counts driving counter updates |
| social.27 | `create_post` | A | `transaction`: `create`, `Hashtag::upsert_many(..).on_conflict(name).set(posts_count, posts_count + 1).returning`, join rows `insert_many` |
| social.28 | `create_post_too_long` | A | `#[validate(length(maximum = 500))]` counts scalar values, not bytes |
| social.29 | `reply` | A | as social.27 |
| social.30 | `repost_and_undo` | A | `create` with `Error::Unique` handled; `delete`; counters by SQL increments |
| social.31 | `like_idempotent` | A | `on_conflict(..).ignore()`; counter only when inserted |
| social.32 | `concurrent_likes` | A | same, 32 tasks |
| social.33 | `concurrent_double_like` | A | same, eight tasks |
| social.34 | `concurrent_mutual_follow` | A | ordered `update_all` inside `transaction` |
| social.35 | `concurrent_follow_deadlock_naive` | A | `Error::Deadlock` surfaced (no retry requested) or retried with `transaction_with` |
| social.36 | `delete_post_tombstone` | A | `transaction`: `post.destroy(tx)` (soft) with body cleared, join rows `delete_all`, counters |
| social.37 | `hard_delete_user` | A | `transaction`: counter fixes by `update_all` with `in_query`, `user.force_destroy` |
| social.38 | `mark_notifications_read` | A | `filter(recipient_id.eq(1) & id.le(max) & read_at.is_null()).update_all().set(read_at, now)` |
| social.39 | `expire_mutes` | A | `filter(expires_at.le(now)).delete_all` |
| social.40 | `counter_rebuild` | A | two `update_all()` with three correlated scalar-subquery `set`s each |
| social.41 | `trim_timelines` | A | `filter((user_id, post_id).in_query(ranked cte filter rn.gt(800))).delete_all` |
| social.42 | `timeline_backfill_insert_select` | A | `TimelineEntry::insert_select(cols, Post join follows select).on_conflict_ignore()` |
| social.43 | `edit_post_window` | A | age check in application against the `Clock`; `change().update` |
| social.44 | `suspend_user` | A | `change().update`, `filter(author_id.eq(4)).delete_all` |
| social.45 | `timeline_pool_size_1` | A | as social.02 on a pool of one: preloads run sequentially on one checkout at a time |
