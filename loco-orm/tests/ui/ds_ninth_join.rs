use loco_orm::prelude::*;

macro_rules! table {
    ($($name:ident = $t:literal),+) => {$(
        #[model(table_name = $t)]
        pub struct $name {
            pub id: Id<$name>,
            pub k: i32,
        }
    )+};
}

table!(T1 = "t1", T2 = "t2", T3 = "t3", T4 = "t4", T5 = "t5", T6 = "t6", T7 = "t7", T8 = "t8", T9 = "t9");

#[allow(dead_code)]
fn nine_tables() {
    // A query reads at most eight tables (SPEC §3.4): the ninth join does not compile.
    let _ = T1::query()
        .join_on::<T2, _, _>(T2::k.eq(T1::k))
        .join_on::<T3, _, _>(T3::k.eq(T2::k))
        .join_on::<T4, _, _>(T4::k.eq(T3::k))
        .join_on::<T5, _, _>(T5::k.eq(T4::k))
        .join_on::<T6, _, _>(T6::k.eq(T5::k))
        .join_on::<T7, _, _>(T7::k.eq(T6::k))
        .join_on::<T8, _, _>(T8::k.eq(T7::k))
        .join_on::<T9, _, _>(T9::k.eq(T8::k));
}

fn main() {}
