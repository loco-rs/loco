// migrator_test.rb:58 `test_migrator_with_duplicate_versions`: Rails raises
// `DuplicateMigrationVersionError` when two migration files share version 1.
// `migrations!` derives the versions from the module names and rejects a repeat
// at compile time (SPEC §10.1).

mod migrations {
    loco_orm::migrations![m00000000_000001_valid_people_have_last_names, m00000000_000001_we_need_reminders];
}

fn main() {}
