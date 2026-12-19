// migrator_test.rb:50 `test_migrator_with_duplicate_names`: Rails raises
// `DuplicateMigrationNameError` for two files with the same name. `migrations!` lists
// modules, and the same module twice is the same version twice, which it rejects at
// compile time (SPEC §10.1).

mod migrations {
    loco_orm::migrations![m00000000_000001_chunky, m00000000_000001_chunky];
}

fn main() {}
