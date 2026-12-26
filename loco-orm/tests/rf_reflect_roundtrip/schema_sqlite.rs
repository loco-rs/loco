// This file is auto-generated from the current state of the database. Instead
// of editing this file, please use the migrations feature to incrementally
// modify your database, and then regenerate this schema definition.

use loco_orm::migrate::prelude::*;

pub fn schema(s: &mut Schema) {
    s.compat(Compat::V8_1);
    s.create_table("rf_all_types", |t| {
        t.id();
        t.boolean("c_bool").default(true);
        t.small_integer("c_small").null();
        t.integer("c_int").default(7);
        t.bigint("c_big").null();
        t.float("c_float").null();
        t.double("c_double").null();
        t.string("c_string").limit(40).default("anon");
        t.string("c_string_free").null();
        t.text("c_text").null();
        t.binary("c_binary").null();
        t.date("c_date").null();
        t.time("c_time").null();
        t.datetime("c_datetime").null();
        t.datetime("c_timestamp").null();
        t.decimal("c_decimal", 10, 2).null();
        t.decimal_unbounded("c_decimal_free").null();
        t.char("c_uuid", 36).null();
        t.json("c_json").null();
        t.string("c_indexed").null();
        t.index("c_indexed").name("index_rf_all_types_on_c_indexed");
    });
}
