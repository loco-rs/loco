use loco_orm::prelude::*;

macro_rules! table {
    ($($name:ident = $t:literal),+) => {$(
        #[model(table = $t)]
        pub struct $name {
            pub id: Id<$name>,
        }
    )+};
}

table!(T1 = "t1", T2 = "t2", T3 = "t3", T4 = "t4", T5 = "t5", T6 = "t6", T7 = "t7", T8 = "t8", T9 = "t9");

#[allow(dead_code)]
fn nine_tables() {
    // A query reads at most eight tables (SPEC §3.4): the ninth join does not compile.
    let _ = T1::query()
        .join_on::<T2, _, _>(T2::id.eq(T1::id))
        .join_on::<T3, _, _>(T3::id.eq(T2::id))
        .join_on::<T4, _, _>(T4::id.eq(T3::id))
        .join_on::<T5, _, _>(T5::id.eq(T4::id))
        .join_on::<T6, _, _>(T6::id.eq(T5::id))
        .join_on::<T7, _, _>(T7::id.eq(T6::id))
        .join_on::<T8, _, _>(T8::id.eq(T7::id))
        .join_on::<T9, _, _>(T9::id.eq(T8::id));
}

fn main() {}
