//! The paths an app can really write for each item, and the cargo features
//! each path needs.
//!
//! rustdoc's `paths` map gives an item's *defining* path. That is often a path
//! nobody can use: `ast` is a private module, and `pg_value::PgMultirange` is
//! importable only as `pg::PgMultirange`. So the names here come from walking
//! the crate the way a `use` does: from the root, through public modules and
//! public re-exports (named, renamed and glob).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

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
        needs
            .0
            .retain(|group| !group.iter().any(|f| always.contains(&f.as_str())));
        needs.simplify();
        needs
    }

    /// Both sets of requirements together.
    pub fn and(&self, other: &Self) -> Self {
        let mut all = self.clone();
        all.0.extend(other.0.iter().cloned());
        all.simplify();
        all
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

/// The best importable name of every item that has one, by rustdoc id.
pub struct Names {
    names: HashMap<String, Name>,
    /// Every public module: path, rustdoc id.
    pub modules: BTreeMap<String, String>,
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
            walk.modules.insert(path.clone(), id.clone());
            walk.members(&id, &path, &needs, &mut HashSet::new());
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

struct Walk<'a> {
    index: &'a Map<String, Value>,
    always: &'a [&'a str],
    found: HashMap<String, Vec<Name>>,
    modules: BTreeMap<String, String>,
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
