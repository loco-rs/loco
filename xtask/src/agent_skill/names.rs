//! The paths an app can really write for each item, and the cargo features
//! each path needs.
//!
//! rustdoc's `paths` map gives an item's *defining* path. That is often a path
//! nobody can use: `ast` is a private module, and `pg_value::PgMultirange` is
//! importable only as `pg::PgMultirange`. So the names here come from walking
//! the crate the way a `use` does: from the root, through public modules and
//! public re-exports (named, renamed and glob).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

/// Deeper than any real module path.
const MAX_DEPTH: usize = 8;

/// The cargo features something needs: every group must be met, and a group is
/// met by any one of its features.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Needs(BTreeSet<BTreeSet<String>>);

impl Needs {
    /// What `entry` needs for itself, read from the `#[cfg]`s rustdoc records.
    /// `always` names features the crate is never built without.
    pub fn of(entry: &Value, always: &[&str]) -> Self {
        let mut needs = Self::default();
        for attr in entry
            .get("attrs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|a| a.get("other")?.as_str())
        {
            if let Some(cfgs) = attr
                .split_once("CfgTrace(")
                .and_then(|(_, rest)| rest.trim_end().strip_suffix(")]"))
            {
                needs.0.extend(cfg_groups(cfgs));
            }
        }
        needs.without(always)
    }

    /// What the `#[cfg]`s among the source attributes `attrs` need.
    fn of_source(attrs: &[syn::Attribute], always: &[&str]) -> Self {
        Self(
            attrs
                .iter()
                .filter(|attr| attr.path().is_ident("cfg"))
                .filter_map(|attr| attr.parse_args::<syn::Meta>().ok())
                .flat_map(|predicate| cfg_groups(&printed(&predicate)))
                .collect(),
        )
        .without(always)
    }

    /// Leave out the groups the features in `always` meet.
    fn without(mut self, always: &[&str]) -> Self {
        self.0
            .retain(|group| !group.iter().any(|f| always.contains(&f.as_str())));
        self.simplify();
        self
    }

    /// Both sets of requirements together.
    pub fn and(&self, other: &Self) -> Self {
        let mut all = self.clone();
        all.0.extend(other.0.iter().cloned());
        all.simplify();
        all
    }

    /// What something needs that can be had either way: every group of one
    /// side joined with every group of the other.
    pub fn or(&self, other: &Self) -> Self {
        let mut any = Self(
            self.0
                .iter()
                .flat_map(|a| other.0.iter().map(move |b| a | b))
                .collect(),
        );
        any.simplify();
        any
    }

    /// The requirements both have.
    pub fn shared(&self, other: &Self) -> Self {
        Self(self.0.intersection(&other.0).cloned().collect())
    }

    /// The requirements `said` does not already cover.
    pub fn beyond(&self, said: &Self) -> Self {
        Self(self.0.difference(&said.0).cloned().collect())
    }

    /// Drop a group that a narrower one already implies.
    fn simplify(&mut self) {
        let groups = self.0.clone();
        self.0
            .retain(|g| !groups.iter().any(|other| other != g && other.is_subset(g)));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `true` when building with exactly `features` meets every group.
    pub fn met_by(&self, features: &[&str]) -> bool {
        self.0
            .iter()
            .all(|group| group.iter().any(|f| features.contains(&f.as_str())))
    }

    /// The words after a name that needs features, such as "needs feature" and the
    /// feature in backticks; alternatives are joined with "or".
    pub fn text(&self) -> String {
        let groups = self
            .0
            .iter()
            .map(|g| {
                g.iter()
                    .map(|f| format!("`{f}`"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            })
            .collect::<Vec<_>>();
        format!("needs feature {}", groups.join(", and "))
    }

    /// The inverse of [`Self::text`].
    pub fn parse(text: &str) -> Self {
        Self(
            text.trim_start_matches("needs feature ")
                .split(", and ")
                .map(|g| {
                    g.split(" or ")
                        .map(|f| f.trim_matches('`').to_string())
                        .collect()
                })
                .collect(),
        )
    }
}

/// The feature groups of a printed cfg list, such as
/// `[NameValue { name: "feature", value: Some("redis"), span: .. }]`.
///
/// `not(..)` and other cfgs (`trybuild`, `test`) ask for no feature. `loco_db`
/// and `loco_opendal` are the cfgs `build.rs` sets when a database driver or a
/// cloud storage backend is on.
fn cfg_groups(text: &str) -> Vec<BTreeSet<String>> {
    let text = text.trim();
    let inner = |prefix: &str| {
        text.strip_prefix(prefix)
            .and_then(|t| t.rfind(']').map(|end| &t[..end]))
    };
    if let Some(list) = inner("[").or_else(|| inner("All([")) {
        return split_list(list).into_iter().flat_map(cfg_groups).collect();
    }
    if let Some(list) = inner("Any([") {
        // An alternative that asks for nothing makes the whole `any` free.
        let mut union = BTreeSet::new();
        for part in split_list(list) {
            let groups = cfg_groups(part);
            if groups.is_empty() {
                return Vec::new();
            }
            union.extend(groups.into_iter().flatten());
        }
        return vec![union];
    }
    if let Some(rest) = text.strip_prefix("NameValue {") {
        if rest.contains("name: \"loco_db\"") {
            return vec![["postgres", "sqlite"].map(String::from).into()];
        }
        if rest.contains("name: \"loco_opendal\"") {
            return vec![["storage-s3", "storage-azure", "storage-gcs"]
                .map(String::from)
                .into()];
        }
        if rest.contains("name: \"feature\"")
            && let Some(name) = rest
                .split_once("Some(\"")
                .and_then(|(_, r)| r.split_once('"'))
        {
            return vec![[name.0.to_string()].into()];
        }
    }
    Vec::new()
}

/// Split on the commas that are not inside brackets or a string.
fn split_list(text: &str) -> Vec<&str> {
    let (mut depth, mut quoted, mut start) = (0_i32, false, 0);
    let mut parts = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts.retain(|p| !p.is_empty());
    parts
}

/// One importable name.
#[derive(Clone, Debug)]
pub struct Name {
    /// The module it is imported from, relative to the crate root.
    pub module: String,
    #[allow(clippy::struct_field_names)]
    pub name: String,
    pub needs: Needs,
}

impl Name {
    pub fn path(&self) -> String {
        if self.module.is_empty() {
            self.name.clone()
        } else {
            format!("{}::{}", self.module, self.name)
        }
    }
}

/// A public module.
pub struct PublicModule {
    /// Its rustdoc id.
    pub id: String,
    pub needs: Needs,
}

/// The best importable name of every item that has one, by rustdoc id.
pub struct Names {
    names: HashMap<String, Name>,
    /// Every public module, by path.
    pub modules: BTreeMap<String, PublicModule>,
}

impl Names {
    pub fn get(&self, id: &str) -> Option<&Name> {
        self.names.get(id)
    }

    /// Walk `doc` from its root module.
    pub fn resolve(doc: &Value, always: &[&str]) -> eyre::Result<Self> {
        let object = |key: &str| {
            doc.get(key)
                .and_then(Value::as_object)
                .ok_or_else(|| eyre::eyre!("rustdoc JSON has no `{key}` map"))
        };
        let root = doc
            .get("root")
            .and_then(Value::as_u64)
            .ok_or_else(|| eyre::eyre!("rustdoc JSON has no root module"))?;
        let mut walk = Walk {
            index: object("index")?,
            always,
            found: HashMap::new(),
            modules: BTreeMap::new(),
            queue: VecDeque::new(),
        };
        walk.queue
            .push_back((root.to_string(), String::new(), Needs::default()));
        while let Some((id, path, needs)) = walk.queue.pop_front() {
            // A module that re-exports its own parent would never end.
            if walk.modules.contains_key(&path) || path.matches("::").count() > MAX_DEPTH {
                continue;
            }
            walk.members(&id, &path, &needs, &mut HashSet::new());
            walk.modules.insert(path, PublicModule { id, needs });
        }

        let paths = object("paths")?;
        let names = walk
            .found
            .into_iter()
            .filter_map(|(id, all)| {
                let defined = paths.get(&id).map(super::join_path).unwrap_or_default();
                let best = all.into_iter().min_by_key(|n| {
                    let path = n.path();
                    (
                        n.module.ends_with("prelude"),
                        path != defined,
                        path.matches("::").count(),
                        path,
                    )
                })?;
                Some((id, best))
            })
            .collect();
        Ok(Self {
            names,
            modules: walk.modules,
        })
    }
}

/// What the modules of a crate need, by the lines they take in its source.
///
/// rustdoc lists an `impl` under its type and leaves private modules out, so
/// its JSON does not show that a block stands in a `#[cfg(..)] mod client`.
/// The source does.
#[derive(Default)]
pub struct Modules(Vec<Module>);

struct Module {
    file: PathBuf,
    first_line: usize,
    last_line: usize,
    depth: usize,
    /// Its own needs and those of the modules around it.
    needs: Needs,
}

/// Reads a source file by the path rustdoc gives it.
pub type Load<'a> = &'a dyn Fn(&Path) -> std::io::Result<String>;

impl Modules {
    /// Read the modules of the crate whose rustdoc JSON is `doc`.
    ///
    /// # Errors
    ///
    /// When a file of the crate is missing or does not parse.
    pub fn of(doc: &Value, load: Load<'_>, always: &[&str]) -> eyre::Result<Self> {
        let root = doc
            .get("root")
            .and_then(Value::as_u64)
            .and_then(|root| doc.get("index")?.get(root.to_string()))
            .and_then(|root| root.pointer("/span/filename")?.as_str())
            .ok_or_else(|| eyre::eyre!("rustdoc JSON does not say where the crate root is"))?;
        let mut modules = Self::default();
        let file = Path::new(root);
        modules.file(file, &folder(file), 0, &Needs::default(), load, always)?;
        Ok(modules)
    }

    /// Read `file`, whose own file modules are in `dir`.
    fn file(
        &mut self,
        file: &Path,
        dir: &Path,
        depth: usize,
        needs: &Needs,
        load: Load<'_>,
        always: &[&str],
    ) -> eyre::Result<()> {
        let text = load(file).map_err(|e| eyre::eyre!("{}: {e}", file.display()))?;
        let source = syn::parse_file(&text).map_err(|e| eyre::eyre!("{}: {e}", file.display()))?;
        self.0.push(Module {
            file: file.to_path_buf(),
            first_line: 1,
            last_line: usize::MAX,
            depth,
            needs: needs.clone(),
        });
        self.items(&source.items, file, dir, depth, needs, load, always)
    }

    #[allow(clippy::too_many_arguments)]
    fn items(
        &mut self,
        items: &[syn::Item],
        file: &Path,
        dir: &Path,
        depth: usize,
        around: &Needs,
        load: Load<'_>,
        always: &[&str],
    ) -> eyre::Result<()> {
        for item in items {
            let syn::Item::Mod(module) = item else {
                continue;
            };
            let depth = depth + 1;
            let needs = around.and(&Needs::of_source(&module.attrs, always));
            let name = module.ident.to_string();
            if let Some((brace, items)) = &module.content {
                self.0.push(Module {
                    file: file.to_path_buf(),
                    first_line: module.mod_token.span.start().line,
                    last_line: brace.span.close().end().line,
                    depth,
                    needs: needs.clone(),
                });
                self.items(items, file, &dir.join(name), depth, &needs, load, always)?;
            } else if let Some(path) = path_attribute(&module.attrs) {
                let path = folder(file).join(path);
                self.file(&path, &folder(&path), depth, &needs, load, always)?;
            } else {
                let dir = dir.join(&name);
                let flat = dir.with_extension("rs");
                let path = if load(&flat).is_ok() {
                    flat
                } else {
                    dir.join("mod.rs")
                };
                self.file(&path, &dir, depth, &needs, load, always)?;
            }
        }
        Ok(())
    }

    /// What the module that the rustdoc item `entry` is written in needs.
    pub fn around(&self, entry: &Value) -> Needs {
        let line = |at: &str| usize::try_from(entry.pointer(at)?.as_u64()?).ok();
        let (Some(file), Some(first), Some(last)) = (
            entry.pointer("/span/filename").and_then(Value::as_str),
            line("/span/begin/0"),
            line("/span/end/0"),
        ) else {
            return Needs::default();
        };
        self.0
            .iter()
            .filter(|m| m.file == Path::new(file) && m.first_line <= first && last <= m.last_line)
            .max_by_key(|m| m.depth)
            .map(|m| m.needs.clone())
            .unwrap_or_default()
    }
}

/// The directory `file` is in.
fn folder(file: &Path) -> PathBuf {
    file.parent().unwrap_or(file).to_path_buf()
}

/// The value of a `#[path = ".."]`.
fn path_attribute(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        syn::Meta::NameValue(pair) if pair.path.is_ident("path") => literal(&pair.value),
        _ => None,
    })
}

fn literal(value: &syn::Expr) -> Option<String> {
    match value {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

/// A `#[cfg]` predicate from source, printed the way rustdoc prints it, so
/// [`cfg_groups`] reads both.
fn printed(predicate: &syn::Meta) -> String {
    let name = |path: &syn::Path| {
        path.get_ident()
            .map(ToString::to_string)
            .unwrap_or_default()
    };
    match predicate {
        syn::Meta::Path(path) => format!("NameValue {{ name: \"{}\", value: None }}", name(path)),
        syn::Meta::NameValue(pair) => format!(
            "NameValue {{ name: \"{}\", value: {:?} }}",
            name(&pair.path),
            literal(&pair.value)
        ),
        syn::Meta::List(list) => {
            let parts = list
                .parse_args_with(
                    syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
                )
                .map(|parts| parts.iter().map(printed).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            match name(&list.path).as_str() {
                "all" => format!("All([{parts}])"),
                "any" => format!("Any([{parts}])"),
                _ => format!("Not({parts})"),
            }
        }
    }
}

struct Walk<'a> {
    index: &'a Map<String, Value>,
    always: &'a [&'a str],
    found: HashMap<String, Vec<Name>>,
    modules: BTreeMap<String, PublicModule>,
    queue: VecDeque<(String, String, Needs)>,
}

impl Walk<'_> {
    /// Name every public member of the module or enum `id` as living in `path`.
    fn members(&mut self, id: &str, path: &str, needs: &Needs, globs: &mut HashSet<String>) {
        if !globs.insert(id.to_string()) {
            return;
        }
        let Some(container) = self.index.get(id) else {
            return;
        };
        let members = container
            .pointer("/inner/module/items")
            .or_else(|| container.pointer("/inner/enum/variants"))
            .and_then(Value::as_array);
        for member in members.into_iter().flatten().filter_map(Value::as_u64) {
            let member = member.to_string();
            let Some(entry) = self.index.get(&member) else {
                continue;
            };
            // Enum variants carry the visibility `default`.
            let visibility = entry.get("visibility").and_then(Value::as_str);
            if !matches!(visibility, Some("public" | "default")) {
                continue;
            }
            let needs = needs.and(&Needs::of(entry, self.always));
            let Some(import) = entry.pointer("/inner/use") else {
                if let Some(name) = entry.get("name").and_then(Value::as_str) {
                    self.name(&member, path, name, needs);
                }
                continue;
            };
            let Some(target) = import.get("id").and_then(Value::as_u64) else {
                continue;
            };
            let target = target.to_string();
            let Some(item) = self.index.get(&target) else {
                continue;
            };
            let needs = needs.and(&Needs::of(item, self.always));
            if import.get("is_glob").and_then(Value::as_bool) == Some(true) {
                self.members(&target, path, &needs, globs);
            } else if let Some(name) = import.get("name").and_then(Value::as_str) {
                self.name(&target, path, name, needs);
            }
        }
        globs.remove(id);
    }

    fn name(&mut self, id: &str, module: &str, name: &str, needs: Needs) {
        let found = Name {
            module: module.to_string(),
            name: name.to_string(),
            needs,
        };
        if self
            .index
            .get(id)
            .is_some_and(|e| e.pointer("/inner/module").is_some())
        {
            self.queue
                .push_back((id.to_string(), found.path(), found.needs));
        } else {
            self.found.entry(id.to_string()).or_default().push(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const REDIS: &str = "NameValue { name: \"feature\", value: Some(\"redis\"), span: a.rs:1:1 }";
    const DB: &str = "NameValue { name: \"loco_db\", value: None, span: a.rs:1:1 }";

    #[test]
    fn a_cfg_names_the_features_it_asks_for() {
        let text = |cfg: &str| {
            Needs::of(
                &json!({"attrs": [{"other": format!("#[attr = CfgTrace([{cfg}])]")}]}),
                &["yaml"],
            )
        };
        assert_eq!(text(REDIS).text(), "needs feature `redis`");
        assert_eq!(text(DB).text(), "needs feature `postgres` or `sqlite`");
        assert_eq!(
            text(&format!("All([{REDIS}, {DB}], a.rs:1:1)")).text(),
            "needs feature `postgres` or `sqlite`, and `redis`"
        );
        assert_eq!(
            text(&DB.replace("loco_db", "loco_opendal")).text(),
            "needs feature `storage-azure` or `storage-gcs` or `storage-s3`"
        );
        assert!(text(&format!("Any([{REDIS}, Not({DB}, a.rs:1:1)], a.rs:1:1)")).is_empty());
        assert!(text(&format!("Not({REDIS}, a.rs:1:1)")).is_empty());
        assert!(text(&REDIS.replace("redis", "yaml")).is_empty());
        let both = text(&format!("All([{REDIS}, {DB}], a.rs:1:1)"));
        assert_eq!(Needs::parse(&both.text()), both);
        assert!(both.met_by(&["redis", "sqlite"]) && !both.met_by(&["redis"]));
        assert_eq!(both.or(&text(DB)), text(DB));
        assert!(both.or(&Needs::default()).is_empty());
        assert_eq!(
            text(REDIS).or(&text(&REDIS.replace("redis", "s3"))).text(),
            "needs feature `redis` or `s3`"
        );
    }

    #[test]
    fn an_impl_needs_what_the_modules_around_it_need() {
        let load = |path: &Path| {
            let text = match path.to_str().unwrap_or_default() {
                "src/lib.rs" => {
                    "#[cfg(feature = \"redis\")]\nmod cache;\n\
                     #[path = \"../extra/other.rs\"]\n#[cfg(loco_db)]\nmod renamed;\n"
                }
                "src/cache/mod.rs" => {
                    "impl A {}\n\
                     #[cfg(any(feature = \"s3\", feature = \"gcs\"))]\nmod client {\n\
                     impl A {}\n}\nimpl A {}\n#[cfg(not(feature = \"s3\"))]\nmod off { impl A {} }\n"
                }
                "src/../extra/other.rs" => "impl A {}\n",
                _ => return Err(std::io::ErrorKind::NotFound.into()),
            };
            Ok(text.to_string())
        };
        let doc = json!({"root": 0, "index": {"0": {"span": {"filename": "src/lib.rs"}}}});
        let modules = Modules::of(&doc, &load, &[]).unwrap();
        let needs = |file: &str, line: u64| {
            modules
                .around(&json!({"span": {"filename": file, "begin": [line, 1], "end": [line, 9]}}))
                .text()
        };
        for (file, line, expected) in [
            ("src/cache/mod.rs", 1, "`redis`"),
            ("src/cache/mod.rs", 4, "`gcs` or `s3`, and `redis`"),
            ("src/cache/mod.rs", 6, "`redis`"),
            ("src/cache/mod.rs", 8, "`redis`"),
            ("src/../extra/other.rs", 1, "`postgres` or `sqlite`"),
        ] {
            assert_eq!(needs(file, line), format!("needs feature {expected}"));
        }
        assert!(modules.around(&json!({"span": null})).is_empty());
    }

    #[test]
    fn a_name_is_a_path_that_can_be_imported() {
        let public = |inner: Value, name: Option<&str>| json!({"visibility": "public", "name": name, "attrs": [], "inner": inner});
        let import = |id: u64, name: &str, glob: bool| {
            public(
                json!({"use": {"id": id, "name": name, "is_glob": glob}}),
                None,
            )
        };
        let mut private = public(json!({"module": {"items": [4, 5]}}), Some("hidden"));
        private["visibility"] = json!("crate");
        let doc = json!({
            "root": 0,
            "index": {
                "0": public(json!({"module": {"items": [1, 2, 3]}}), Some("krate")),
                "1": private,
                "2": public(json!({"module": {"items": [6]}}), Some("shown")),
                "3": import(4, "Renamed", false),
                "4": public(json!({"struct": {}}), Some("Named")),
                "5": public(json!({"struct": {}}), Some("Globbed")),
                "6": import(1, "hidden", true),
                "7": public(json!({"struct": {}}), Some("Unreachable")),
            },
            "paths": {
                "4": {"path": ["krate", "hidden", "Named"]},
                "5": {"path": ["krate", "hidden", "Globbed"]},
            },
        });
        let names = Names::resolve(&doc, &[]).unwrap();
        assert_eq!(names.get("4").unwrap().path(), "Renamed");
        assert_eq!(names.get("5").unwrap().path(), "shown::Globbed");
        assert!(names.get("7").is_none());
        assert_eq!(names.modules.keys().collect::<Vec<_>>(), ["", "shown"]);
    }
}
