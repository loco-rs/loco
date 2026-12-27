# synthetic crate: 300 marker structs deriving std traits + 3000 fns using them; rename one struct, time -Z time-passes
for i in range(300): print(f"#[derive(Clone,Copy,Debug,PartialEq)] pub struct M{i:03};")
for i in range(3000): print(f'pub fn f{i}(v: &Vec<String>, o: Option<String>) -> usize {{ let a = v.clone(); let b = o.clone(); let s = format!("{{:?}} {{:?}}", a, b); let c: Vec<usize> = a.iter().map(|x| x.len()).collect(); if a == *v {{ s.len() + c.len() }} else {{ 0 }} }}')
