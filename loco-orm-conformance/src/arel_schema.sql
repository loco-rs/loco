-- Arel's FakeRecord tables (activerecord/test/cases/arel/support/fake_record.rb),
-- portable between SQLite and PostgreSQL. Arel tests compile SQL against these
-- names; the harness creates them so the same query can run and be captured.
-- Beyond FakeRecord (D74.2): `users.age` (select_manager_test.rb set operations),
-- `products.tags` (attribute_test.rb `contains`/`overlaps`; `TEXT ARRAY` is
-- PostgreSQL's `text[]` and a plain declared type on SQLite), `products.metadata`
-- (postgres_test.rb `Contains`; `JSONB` is a plain declared type on SQLite; D83), `comments`
-- (select_manager_test.rb WITH rows: `id`, `parent_id`, `author_id`) and `bar`
-- (to_sql_test.rb CTE rows: `score`, read through the CTE). D79: `currency_rates` (to_sql_test.rb multiplication:
-- `rate`; `product_id` is the harness join key, since a query needs the join
-- to read both tables).
CREATE TABLE "users" ("id" BIGINT PRIMARY KEY NOT NULL, "name" VARCHAR(255), "bool" BOOLEAN, "created_at" DATE, "karma" BIGINT, "income" DECIMAL(10, 2), "first_name" VARCHAR(255), "last_name" VARCHAR(255), "age" BIGINT, "nickname" VARCHAR(255), "active" BOOLEAN);
CREATE TABLE "products" ("id" BIGINT PRIMARY KEY NOT NULL, "price" DECIMAL(10, 2), "tags" TEXT ARRAY, "metadata" JSONB, "bitmap" BIGINT);
CREATE TABLE "comments" ("id" BIGINT PRIMARY KEY NOT NULL, "parent_id" BIGINT, "author_id" BIGINT, "user_id" BIGINT);
CREATE TABLE "bar" ("id" BIGINT PRIMARY KEY NOT NULL, "score" BIGINT);
CREATE TABLE "currency_rates" ("id" BIGINT PRIMARY KEY NOT NULL, "product_id" BIGINT, "rate" DECIMAL(10, 2));
-- D247: `zomg` (select_manager_test.rb "can make a subselect": `SELECT * FROM zomg` under the alias foo).
CREATE TABLE "zomg" ("name" VARCHAR(255));
