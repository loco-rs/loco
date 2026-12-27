// `Nth<I>` for tuples of arity 1..=32, one `impl` per arity and index.
macro_rules! nth_one {
    ([$($all:ident),+] $i:tt $sel:ident) => {
        impl<$($all),+> Nth<$i> for ($($all,)+) {
            type At = $sel;
        }
    };
}

macro_rules! nth_tuple {
    ($all:tt; $($i:tt $sel:ident),+) => {
        $( nth_one!($all $i $sel); )+
    };
}

// Grows the tuple one type at a time: each step emits the impls of the next arity.
macro_rules! nth_tuples {
    ([$($d:ident $di:tt)*];) => {};
    ([$($d:ident $di:tt)*]; $h:ident $hi:tt $(, $r:ident $ri:tt)*) => {
        nth_tuple!([$($d,)* $h]; $($di $d,)* $hi $h);
        nth_tuples!([$($d $di)* $h $hi]; $($r $ri),*);
    };
}

nth_tuples!([]; T0 0, T1 1, T2 2, T3 3, T4 4, T5 5, T6 6, T7 7, T8 8, T9 9, T10 10, T11 11, T12 12, T13 13, T14 14, T15 15, T16 16, T17 17, T18 18, T19 19, T20 20, T21 21, T22 22, T23 23, T24 24, T25 25, T26 26, T27 27, T28 28, T29 29, T30 30, T31 31);
