-- Arel's FakeRecord tables (activerecord/test/cases/arel/support/fake_record.rb),
-- portable between SQLite and PostgreSQL. Arel tests compile SQL against these
-- names; the harness creates them so the same query can run and be captured.
CREATE TABLE "users" ("id" BIGINT PRIMARY KEY NOT NULL, "name" VARCHAR(255), "bool" BOOLEAN, "created_at" DATE, "karma" BIGINT, "income" DECIMAL(10, 2), "first_name" VARCHAR(255), "last_name" VARCHAR(255));
CREATE TABLE "products" ("id" BIGINT PRIMARY KEY NOT NULL, "price" DECIMAL(10, 2));
