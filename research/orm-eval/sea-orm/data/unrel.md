## Unreleased

### New Features

- Support joins in `Entity::load()` queries via a new trait `QueryJoin` https://github.com/SeaQL/sea-orm/pull/3213

- Support invoking `sea-orm-cli` as a Cargo subcommand (`cargo sea generate entity`, `cargo sea migrate`) https://github.com/SeaQL/sea-orm/pull/3187

- Add the opt-in `feat-sqlite-transactional-migrations` feature to `sea-orm-migration` to run SQLite migrations in transactions by default

- Add `MigratorTrait::ignore_missing_migrations` to let an older build migrate a database that a newer one has already migrated, instead of failing on the migrations it does not know

### Enhancements

- Use streaming collection by default for `.all()`, pagination, and cursor queries on SQLx backends https://github.com/SeaQL/sea-orm/pull/3215

    In Diesel's benchmarks, this brings SeaORM's performance closer to SQLx.

- Add `TryGetable::try_get_by_optional` to avoid allocating NULL error strings when decoding optional values https://github.com/SeaQL/sea-orm/pull/3215

    The default implementation still calls `try_get_by` for compatibility. So you have to implement `try_get_by_optional` manually to avoid the extra allocation of error strings.

- Add `ConnectionTrait::build` as a shorthand for `conn.get_database_backend().build(&query)` https://github.com/SeaQL/sea-orm/pull/3226

- Reduce the size of futures

    | Type                                                                                     | Methods                                              | Shallow Before | Shallow After | Change | Total Before | Total After | Change |
    | ---------------------------------------------------------------------------------------- | ---------------------------------------------------- | -------------: | ------------: | -----: | -----------: | ----------: | -----: |
    | `Select`                                                                                 | `one`                                                |          1,688 |           576 | -65.9% |        2,024 |         768 | -62.1% |
    | `Select`                                                                                 | `stream`, `stream_partial_model`                     |          1,688 |            16 | -99.1% |        2,064 |         272 | -86.8% |
    | `Select`                                                                                 | `require_one`                                        |          2,248 |           584 | -74.0% |        2,584 |         776 | -70.0% |
    | `Select`                                                                                 | `all`                                                |          1,744 |            88 | -95.0% |        2,168 |         280 | -87.1% |
    | `Selector`                                                                               | `one`                                                |          1,120 |           576 | -48.6% |        1,456 |         768 | -47.3% |
    | `Selector`                                                                               | `stream`                                             |          1,120 |            16 | -98.6% |        1,496 |         272 | -81.8% |
    | `Selector`                                                                               | `require_one`                                        |          1,680 |           584 | -65.2% |        2,016 |         776 | -61.5% |
    | `Selector`                                                                               | `all`                                                |          1,176 |            88 | -92.5% |        1,600 |         280 | -82.5% |
    | `SelectorRaw`                                                                            | `one`                                                |             88 |            16 | -81.8% |          384 |         208 | -45.8% |
    | `SelectorRaw`                                                                            | `stream`                                             |             88 |            16 | -81.8% |          464 |         272 | -41.4% |
    | `SelectorRaw`                                                                            | `require_one`                                        |            160 |            24 | -85.0% |          456 |         216 | -52.6% |
    | `SelectorRaw`                                                                            | `all`                                                |            144 |            88 | -38.9% |          528 |         280 | -47.0% |
    | `SelectTwo`, `SelectTwoRequired`, `SelectThree`, `SelectFour`                            | `one`                                                |          1,680 |           576 | -65.7% |        2,016 |         768 | -61.9% |
    | `SelectTwo`, `SelectTwoRequired`, `SelectThree`, `SelectFour`                            | `stream`, `stream_partial_model`                     |          1,680 |            16 | -99.0% |        2,056 |         272 | -86.8% |
    | `SelectFive`, `SelectSix`                                                                | `one`                                                |          1,680 |           576 | -65.7% |        2,016 |         768 | -61.9% |
    | `SelectFive`                                                                             | `stream`                                             |          1,680 |            16 | -99.0% |        2,088 |         272 | -87.0% |
    | `SelectSix`                                                                              | `stream`                                             |          1,680 |            16 | -99.0% |        2,120 |         272 | -87.2% |
    | `SelectTwo`, `SelectTwoRequired`                                                         | `require_one`                                        |          2,240 |           584 | -73.9% |        2,576 |         776 | -69.9% |
    | `SelectTwo`, `SelectThree`, `SelectFour`, `SelectFive`, `SelectSix`, `SelectTwoRequired` | `all`                                                |          1,736 |            88 | -94.9% |        2,160 |         280 | -87.0% |
    | `SelectTwoMany`, `SelectThreeMany`, `SelectFourMany`                                     | `all`                                                |          1,736 |            88 | -94.9% |        2,160 |         280 | -87.0% |
    | `DynSelector`                                                                            | `one`, `all`                                         |          1,168 |           600 | -48.6% |        1,504 |         792 | -47.3% |
    | `LoaderTrait`                                                                            | `load_one(E)`                                        |             16 |            16 |    N/A |        5,504 |         832 | -84.9% |
    | `LoaderTrait`                                                                            | `load_one(Select<E>)`                                |             16 |            16 |    N/A |        6,608 |         832 | -87.4% |
    | `LoaderTrait`                                                                            | `load_self(E)`, `load_self_many(E)`                  |             16 |            16 |    N/A |        4,920 |         392 | -92.0% |
    | `LoaderTrait`                                                                            | `load_self(Select<E>)`, `load_self_many(Select<E>)`  |             16 |            16 |    N/A |        6,024 |         784 | -87.0% |
    | `LoaderTraitEx`                                                                          | `load_one_ex_with_rel(E)`                            |             16 |            16 |    N/A |        5,376 |         392 | -92.7% |
    | `LoaderTraitEx`                                                                          | `load_one_ex_with_rel(Select<E>)`                    |             16 |            16 |    N/A |        5,928 |         856 | -85.6% |
    | `LoaderTraitEx`                                                                          | `load_many_ex_with_rel(E)`                           |             16 |            16 |    N/A |        4,864 |         392 | -91.9% |
    | `LoaderTraitEx`                                                                          | `load_many_ex_with_rel(Select<E>)`                   |             16 |            16 |    N/A |        5,416 |         848 | -84.3% |
    | `EntityLoader`                                                                           | `one`                                                |          4,048 |           240 | -94.1% |        4,472 |         432 | -90.3% |
    | `EntityLoader`                                                                           | `all`                                                |          3,472 |           240 | -93.1% |        3,896 |         432 | -88.9% |
    | `EntityLoader`                                                                           | `EntityLoaderTrait::fetch`                           |             16 |            16 |    N/A |        3,928 |         448 | -88.6% |
    | `EntityLoaderPaginator`                                                                  | `fetch_page`                                         |             40 |            40 |    N/A |        3,952 |         472 | -88.1% |
    | `EntityLoaderPaginator`                                                                  | `fetch`                                              |             56 |            40 | -28.6% |        3,968 |         472 | -88.1% |
    | `EntityLoaderPaginator`                                                                  | `fetch_and_next`                                     |             80 |            32 | -60.0% |        3,992 |         464 | -88.4% |
    | `Paginator`                                                                              | `fetch_page`                                         |            640 |            88 | -86.2% |        1,064 |         280 | -73.7% |
    | `Paginator`                                                                              | `fetch`                                              |            656 |            88 | -86.6% |        1,080 |         280 | -74.1% |
    | `Paginator`                                                                              | `num_items`                                          |            576 |           576 |    N/A |          912 |         768 | -15.8% |
    | `Paginator`                                                                              | `num_pages`, `num_items_and_pages`                   |            600 |           584 |  -2.7% |          936 |         776 | -17.1% |
    | `Paginator`                                                                              | `fetch_and_next`                                     |            680 |           104 | -84.7% |        1,104 |         296 | -73.2% |
    | `Paginator`                                                                              | `into_stream`                                        |             16 |            16 |    N/A |        1,704 |         880 | -48.4% |
    | `Cursor`                                                                                 | `all`                                                |            104 |           112 |  +7.7% |          528 |         304 | -42.4% |
    | `Insert`                                                                                 | `exec`                                               |          4,392 |           816 | -81.4% |        4,728 |       1,008 | -78.7% |
    | `Insert`                                                                                 | `exec_without_returning`                             |          3,472 |           720 | -79.3% |        3,808 |         912 | -76.1% |
    | `Insert`                                                                                 | `exec_with_returning`                                |          4,216 |           728 | -82.7% |        4,552 |         920 | -79.8% |
    | `Insert`                                                                                 | `exec_with_returning_keys`                           |          3,472 |           728 | -79.0% |        3,808 |         920 | -75.8% |
    | `Insert`                                                                                 | `exec_with_returning_many`                           |          4,736 |           728 | -84.6% |        5,072 |         920 | -81.9% |
    | `TryInsert`, `InsertMany`                                                                | `exec`                                               |          5,136 |           824 | -84.0% |        5,472 |       1,016 | -81.4% |
    | `TryInsert`, `InsertMany`                                                                | `exec_without_returning`, `exec_with_returning_keys` |          4,216 |           728 | -82.7% |        4,552 |         920 | -79.8% |
    | `TryInsert`                                                                              | `exec_with_returning`                                |          4,960 |           728 | -85.3% |        5,296 |         920 | -82.6% |
    | `TryInsert`                                                                              | `exec_with_returning_many`                           |          5,480 |           728 | -86.7% |        5,816 |         920 | -84.2% |
    | `InsertMany`                                                                             | `exec_with_returning`, `exec_with_returning_many`    |          5,480 |           728 | -86.7% |        5,816 |         920 | -84.2% |
    | `Inserter`                                                                               | `exec`                                               |          2,312 |           816 | -64.7% |        2,648 |       1,008 | -61.9% |
    | `Inserter`                                                                               | `exec_without_returning`                             |          2,736 |           720 | -73.7% |        3,072 |         912 | -70.3% |
    | `Inserter`                                                                               | `exec_with_returning`                                |          3,480 |           728 | -79.1% |        3,816 |         920 | -75.9% |
    | `Inserter`                                                                               | `exec_with_returning_keys`                           |          2,736 |           728 | -73.4% |        3,072 |         920 | -70.1% |
    | `Inserter`                                                                               | `exec_with_returning_many`                           |          4,000 |           728 | -81.8% |        4,336 |         920 | -78.8% |
    | `UpdateOne`                                                                              | `exec`                                               |          4,896 |           720 | -85.3% |        5,232 |         912 | -82.6% |
    | `UpdateOne`                                                                              | `exec_without_returning`                             |          3,040 |           672 | -77.9% |        3,376 |         864 | -74.4% |
    | `ValidatedUpdateOne`                                                                     | `exec`                                               |          4,272 |           720 | -83.1% |        4,608 |         912 | -80.2% |
    | `ValidatedUpdateOne`                                                                     | `exec_without_returning`                             |          2,416 |           672 | -72.2% |        2,752 |         864 | -68.6% |
    | `UpdateMany`                                                                             | `exec`                                               |          1,768 |           672 | -62.0% |        2,104 |         864 | -58.9% |
    | `UpdateMany`                                                                             | `exec_with_returning`                                |          2,920 |           664 | -77.3% |        3,256 |         856 | -73.7% |
    | `DeleteOne`                                                                              | `exec`                                               |          3,216 |           624 | -80.6% |        3,552 |         816 | -77.0% |
    | `DeleteOne`                                                                              | `exec_with_returning`                                |          3,200 |           624 | -80.5% |        3,536 |         816 | -76.9% |
    | `ValidatedDeleteOne`, `DeleteMany`                                                       | `exec`                                               |          2,680 |           616 | -77.0% |        3,016 |         808 | -73.2% |
    | `ValidatedDeleteOne`, `DeleteMany`, `Deleter`                                            | `exec_with_returning`                                |          2,664 |           624 | -76.6% |        3,000 |         816 | -72.8% |
    | `Deleter`                                                                                | `exec`                                               |          1,608 |           616 | -61.7% |        1,944 |         808 | -58.4% |
    | `ActiveModelEx`                                                                          | `delete`                                             |          1,984 |           784 | -60.5% |        6,136 |       1,760 | -71.3% |
    | `ModelEx`                                                                                | `delete`                                             |          2,072 |           784 | -62.2% |        6,224 |       1,760 | -71.7% |
    | `Model`                                                                                  | `cascade_delete`                                     |          2,120 |           784 | -63.0% |        6,272 |       1,760 | -71.9% |
    | `DatabaseConnection`                                                                     | `execute`, `query_one`, `query_all`                  |             16 |            16 |    N/A |          352 |         208 | -40.9% |
    | `DatabaseConnection`                                                                     | `transaction`, `transaction_with_config`             |             16 |            16 |    N/A |          624 |         464 | -25.6% |
    | `DatabaseConnection`                                                                     | `execute_raw` (PostgreSQL)                           |             16 |            16 |    N/A |        6,568 |       5,144 | -21.7% |
    | `DatabaseConnection`                                                                     | `execute_raw` (MySQL, warm)                          |             16 |            16 |    N/A |        6,752 |       6,248 |  -7.5% |
    | `DatabaseConnection`                                                                     | `execute_raw` (MySQL, cold)                          |             16 |            16 |    N/A |        6,752 |       6,360 |  -5.8% |
    | `DatabaseConnection`                                                                     | `execute_raw` (SQLite)                               |             16 |            16 |    N/A |        4,824 |       1,728 | -64.2% |
    | `DatabaseConnection`                                                                     | `execute_raw` (Mock)                                 |             16 |            16 |    N/A |        4,488 |         272 | -93.9% |
    | `RestrictedConnection`                                                                   | `execute`, `query_one`, `query_all`                  |             16 |            16 |    N/A |          392 |         296 | -24.5% |
    | `DatabaseExecutor`                                                                       | `execute_raw`, `query_one_raw`, `query_all_raw`      |             16 |            16 |    N/A |          400 |         208 | -48.0% |
    | `DatabaseExecutor`                                                                       | `execute_unprepared`                                 |             16 |            16 |    N/A |          232 |         128 | -44.8% |

### Bug Fixes

- Fix compilation failures with the `proxy` feature https://github.com/SeaQL/sea-orm/pull/3220

- Fix Clippy warnings in generated `EntityLoader` code https://github.com/SeaQL/sea-orm/pull/3229

- Fix generated `ActiveModel::from_json` for partial JSON https://github.com/SeaQL/sea-orm/pull/3217

- Fix `sea-orm-cli` overwriting MySQL enums for columns with the same name in different tables https://github.com/SeaQL/sea-orm/pull/3237

- Redact database URL passwords and SQLCipher keys from `ConnectOptions` debug output and connection trace spans https://github.com/SeaQL/sea-orm/pull/3251

- Fix duplicate `TimeDateTime` imports in `sea-orm-cli` frontend models https://github.com/SeaQL/sea-orm/pull/3018

- Fix streaming queries within rusqlite transactions

- Return a connection error when executing raw queries or unprepared statements on a disconnected connection with `tracing-spans` enabled

- Fix concurrent `Migrator::up` / `Migrator::down` on PostgreSQL failing or applying a migration twice when several processes migrate the same database at once

### Compatibility Notes

- Update the declared MSRV of `sea-orm-cli` to Rust 1.94, matching its existing SQLx 0.9 dependency requirement https://github.com/SeaQL/sea-orm/pull/3187

