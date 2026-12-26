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
        t.float("c_double").null();
        t.string("c_string").limit(40).default("anon");
        t.string("c_string_free").null();
        t.text("c_text").null();
        t.binary("c_binary").null();
        t.date("c_date").null();
        t.time("c_time").precision(6).null();
        t.datetime("c_datetime").null();
        t.timestamp("c_timestamp").null();
        t.decimal("c_decimal", 10, 2).null();
        t.decimal_unbounded("c_decimal_free").null();
        t.uuid("c_uuid").null();
        t.jsonb("c_json").null();
        t.string("c_indexed").null();
        t.xml("p_xml").null();
        t.int4range("p_int4range").null();
        t.int8range("p_int8range").null();
        t.numrange("p_numrange").null();
        t.daterange("p_daterange").null();
        t.tsrange("p_tsrange").null();
        t.tstzrange("p_tstzrange").null();
        t.tsvector("p_tsvector").null();
        t.bit("p_bit", 1).null();
        t.bit_varying_unsized("p_varbit").null();
        t.point("p_point").null();
        t.line("p_line").null();
        t.lseg("p_lseg").null();
        t.box_("p_box").null();
        t.path("p_path").null();
        t.polygon("p_polygon").null();
        t.circle("p_circle").null();
        t.money("p_money").null();
        t.interval("p_interval").null();
        t.oid("p_oid").null();
        t.inet("p_inet").null();
        t.cidr("p_cidr").null();
        t.macaddr("p_macaddr").null();
        t.index("c_indexed").name("index_rf_all_types_on_c_indexed");
    });
}
