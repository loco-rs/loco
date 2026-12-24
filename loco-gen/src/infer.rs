//! Migration-name inference.
//!
//! A name is split into words by `heck`, as every other name a generator takes,
//! so digits stay with their word: `Item01s` is the table `item01s`.
use crate::inflect::Inflect;
use heck::ToSnakeCase;

#[derive(Debug, PartialEq, Eq)]
pub enum MigrationType {
    CreateTable {
        table: String,
    },
    AddColumns {
        table: String,
    },
    RemoveColumns {
        table: String,
    },
    AddReference {
        table: String,
    },
    RenameColumn {
        table: String,
        from: String,
        to: String,
    },
    CreateJoinTable {
        table_a: String,
        table_b: String,
    },
    Empty,
}

/// `rename_<from>_to_<to>_on_<table>`.
///
/// Column and table names may themselves contain underscores
/// (`RenameFirstNameToGivenNameOnUserProfiles`), so the parts cannot be matched
/// positionally. Anchor on the *last* `on` — the table is always last — and the
/// first `to` before it.
fn infer_rename(parts: &[&str]) -> MigrationType {
    let Some(on_index) = parts.iter().rposition(|&part| part == "on") else {
        return MigrationType::Empty;
    };
    let Some(to_index) = parts[..on_index].iter().position(|&part| part == "to") else {
        return MigrationType::Empty;
    };

    let from = &parts[..to_index];
    let to = &parts[to_index + 1..on_index];
    let table = &parts[on_index + 1..];

    if from.is_empty() || to.is_empty() || table.is_empty() {
        return MigrationType::Empty;
    }

    MigrationType::RenameColumn {
        table: table.join("_").to_plural(),
        from: from.join("_"),
        to: to.join("_"),
    }
}

/// `create_join_table_<a>_and_<b>`.
fn infer_join_table(names: &[&str]) -> MigrationType {
    let Some(and) = names.iter().position(|&part| part == "and") else {
        return MigrationType::Empty;
    };
    let (first, second) = (&names[..and], &names[and + 1..]);
    if first.is_empty() || second.is_empty() {
        return MigrationType::Empty;
    }
    MigrationType::CreateJoinTable {
        table_a: first.join("_").to_singular(),
        table_b: second.join("_").to_singular(),
    }
}

/// A join table migration that names its two tables in the arguments, as in
/// Rails: `CreateJoinTablePostTag post tag`. Returns them and the fields left,
/// or `None` when the first two arguments are not the tables of the name.
pub fn join_table_from_fields<'a>(
    migration_name: &str,
    fields: &'a [(String, String)],
) -> Option<(MigrationType, &'a [(String, String)])> {
    let name = migration_name.to_snake_case().replace("_and_", "_");
    let named = name.strip_prefix("create_join_table_")?.to_singular();
    let ([a, b], rest) = fields.split_first_chunk::<2>()?;
    // A table has no type; Rails lets an index option follow it.
    let table = |(name, spec): &(String, String)| {
        ["", "index", "uniq"]
            .contains(&spec.as_str())
            .then(|| name.to_snake_case().to_singular())
    };
    let (table_a, table_b) = (table(a)?, table(b)?);
    // `PostTag` and `PostsTags`, in either order.
    let is_named =
        |x: &str, y: &str| named == format!("{x}_{y}") || named == format!("{}_{y}", x.to_plural());
    (is_named(&table_a, &table_b) || is_named(&table_b, &table_a))
        .then_some((MigrationType::CreateJoinTable { table_a, table_b }, rest))
}

pub fn guess_migration_type(migration_name: &str) -> MigrationType {
    let normalized_name = migration_name.to_snake_case();
    let parts: Vec<&str> = normalized_name.split('_').collect();

    let table = |words: &[&str]| words.join("_").to_plural();
    match parts.as_slice() {
        ["create", "join", "table", names @ ..] => infer_join_table(names),
        ["create", names @ ..] if !names.is_empty() => MigrationType::CreateTable {
            table: table(names),
        },
        // The table is what follows the last `to`, as in Rails.
        ["add", rest @ ..] => match rest.iter().rposition(|&part| part == "to") {
            Some(to) if to > 0 && to + 1 < rest.len() => {
                let table = table(&rest[to + 1..]);
                if to > 1 && rest[to - 1] == "ref" {
                    MigrationType::AddReference { table }
                } else {
                    MigrationType::AddColumns { table }
                }
            }
            _ => MigrationType::Empty,
        },
        ["remove", rest @ ..] => match rest.iter().position(|&part| part == "from") {
            Some(from) if from > 0 && from + 1 < rest.len() => MigrationType::RemoveColumns {
                table: table(&rest[from + 1..]),
            },
            _ => MigrationType::Empty,
        },
        ["rename", rest @ ..] => infer_rename(rest),
        _ => MigrationType::Empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_infer_create_table() {
        assert_eq!(
            guess_migration_type("CreateUsers"),
            MigrationType::CreateTable {
                table: "users".to_string(),
            }
        );
    }

    #[test]
    fn a_table_of_several_words_or_with_digits_is_read_as_rails_reads_it() {
        let table = |name: &str| match guess_migration_type(name) {
            MigrationType::CreateTable { table } => format!("create {table}"),
            MigrationType::AddColumns { table } => format!("add {table}"),
            MigrationType::RemoveColumns { table } => format!("remove {table}"),
            MigrationType::AddReference { table } => format!("ref {table}"),
            other => format!("{other:?}"),
        };
        assert_eq!(table("CreateItem01s"), "create item01s");
        assert_eq!(table("CreateUserProfiles"), "create user_profiles");
        assert_eq!(table("AddLine2ToItem01s"), "add item01s");
        assert_eq!(table("AddHowToToUserProfiles"), "add user_profiles");
        assert_eq!(table("RemoveAgeFromUserProfiles"), "remove user_profiles");
        assert_eq!(table("AddUserProfileRefToBlogPosts"), "ref blog_posts");
        for name in [
            "Create",
            "AddToPosts",
            "AddTitleTo",
            "RemoveFromPosts",
            "RemoveTitleFrom",
        ] {
            assert_eq!(table(name), "Empty", "{name}");
        }
    }

    #[test]
    fn test_infer_add_columns() {
        assert_eq!(
            guess_migration_type("AddNameAndAgeToUsers"),
            MigrationType::AddColumns {
                table: "users".to_string(),
            }
        );
    }

    #[test]
    fn test_infer_remove_columns() {
        assert_eq!(
            guess_migration_type("RemoveNameAndAgeFromUsers"),
            MigrationType::RemoveColumns {
                table: "users".to_string(),
            }
        );
    }

    #[test]
    fn test_infer_add_reference() {
        assert_eq!(
            guess_migration_type("AddUserRefToPosts"),
            MigrationType::AddReference {
                table: "posts".to_string(),
            }
        );
    }

    #[test]
    fn test_infer_create_join_table() {
        assert_eq!(
            guess_migration_type("CreateJoinTableUsersAndGroups"),
            MigrationType::CreateJoinTable {
                table_a: "user".to_string(),
                table_b: "group".to_string()
            }
        );
    }

    #[test]
    fn test_infer_create_join_table_with_underscores() {
        // Test the specific case that was failing
        assert_eq!(
            guess_migration_type("CreateJoinTableGlobal_recipesAndGlobal_materials"),
            MigrationType::CreateJoinTable {
                table_a: "global_recipe".to_string(),
                table_b: "global_material".to_string()
            }
        );
    }

    #[test]
    fn test_infer_create_join_table_complex_names() {
        // Test more complex table names with multiple underscores
        assert_eq!(
            guess_migration_type("CreateJoinTableUser_profilesAndGroup_members"),
            MigrationType::CreateJoinTable {
                table_a: "user_profile".to_string(),
                table_b: "group_member".to_string()
            }
        );
    }

    #[test]
    fn test_infer_create_join_table_mixed_names() {
        // Test one simple name and one complex name
        assert_eq!(
            guess_migration_type("CreateJoinTableUsersAndGroup_members"),
            MigrationType::CreateJoinTable {
                table_a: "user".to_string(),
                table_b: "group_member".to_string()
            }
        );
    }

    #[test]
    fn test_infer_rename_column() {
        assert_eq!(
            guess_migration_type("RenameTitleToNameOnMovies"),
            MigrationType::RenameColumn {
                table: "movies".to_string(),
                from: "title".to_string(),
                to: "name".to_string(),
            }
        );
    }

    #[test]
    fn test_infer_rename_column_with_multi_word_names() {
        // The parts cannot be matched positionally: every one of the three
        // names here is more than one word long.
        assert_eq!(
            guess_migration_type("RenameFirstNameToGivenNameOnUserProfiles"),
            MigrationType::RenameColumn {
                table: "user_profiles".to_string(),
                from: "first_name".to_string(),
                to: "given_name".to_string(),
            }
        );
    }

    #[test]
    fn test_infer_rename_column_singularizes_nothing_but_pluralizes_the_table() {
        assert_eq!(
            guess_migration_type("RenameNameToTitleOnMovie"),
            MigrationType::RenameColumn {
                table: "movies".to_string(),
                from: "name".to_string(),
                to: "title".to_string(),
            }
        );
    }

    #[rstest::rstest]
    // no `on <table>`
    #[case("RenameTitleToName")]
    // no `to <new name>`
    #[case("RenameTitleOnMovies")]
    // nothing between the keywords
    #[case("RenameToNameOnMovies")]
    #[case("RenameTitleToOnMovies")]
    #[case("RenameTitleToNameOn")]
    fn test_incomplete_rename_falls_back_to_empty(#[case] name: &str) {
        assert_eq!(guess_migration_type(name), MigrationType::Empty);
    }

    #[test]
    fn test_empty_migration() {
        assert_eq!(
            guess_migration_type("UnknownMigrationType"),
            MigrationType::Empty
        );
    }

    #[test]
    fn test_infer_create_join_table_no_and_separator() {
        // Test case where there's no "and" separator
        assert_eq!(
            guess_migration_type("CreateJoinTableUsersGroups"),
            MigrationType::Empty
        );
    }

    #[test]
    fn a_join_table_takes_its_tables_from_the_arguments() {
        let fields = |args: &[(&str, &str)]| -> Vec<(String, String)> {
            args.iter()
                .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
                .collect()
        };
        let join = |a: &str, b: &str| MigrationType::CreateJoinTable {
            table_a: a.to_string(),
            table_b: b.to_string(),
        };

        let args = fields(&[("post", ""), ("tag", ""), ("position", "int")]);
        for name in [
            "CreateJoinTablePostTag",
            "CreateJoinTablePostsTags",
            "CreateJoinTablePostsAndTags",
            "create_join_table_tag_post",
        ] {
            let (kind, rest) = join_table_from_fields(name, &args).expect(name);
            assert_eq!(kind, join("post", "tag"), "{name}");
            assert_eq!(rest, &args[2..], "{name}");
        }
        let args = fields(&[("user_profiles", ""), ("badge", "uniq")]);
        assert_eq!(
            join_table_from_fields("CreateJoinTableUserProfilesBadges", &args).map(|(k, _)| k),
            Some(join("user_profile", "badge"))
        );

        // Columns of the join table, not its tables.
        let args = fields(&[("role", ""), ("note", "")]);
        assert_eq!(
            join_table_from_fields("CreateJoinTableUsersAndGroups", &args),
            None
        );
        let args = fields(&[("post", "string"), ("tag", "")]);
        assert_eq!(
            join_table_from_fields("CreateJoinTablePostTag", &args),
            None
        );
    }

    #[test]
    fn test_infer_create_join_table_empty_after_and() {
        // Test case where there are no parts after "and"
        assert_eq!(
            guess_migration_type("CreateJoinTableUsersAnd"),
            MigrationType::Empty
        );
    }

    #[test]
    fn test_infer_create_join_table_empty_before_and() {
        // Test case where there are no parts before "and"
        assert_eq!(
            guess_migration_type("CreateJoinTableAndGroups"),
            MigrationType::Empty
        );
    }

    #[test]
    fn test_infer_create_join_table_multiple_ands() {
        // Test case with multiple "and" separators (should use first one)
        assert_eq!(
            guess_migration_type("CreateJoinTableUsersAndGroupsAndMore"),
            MigrationType::CreateJoinTable {
                table_a: "user".to_string(),
                table_b: "groups_and_more".to_string()
            }
        );
    }
}
