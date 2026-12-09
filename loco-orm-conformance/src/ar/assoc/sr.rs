//! Unit SR (D393 addendum): the `modules_test.rb` models that carry a module `table_name_prefix` /
//! `table_name_suffix`. Rails sets these on the module and reads the global
//! `ActiveRecord::Base.table_name_prefix` at run time; here each model is declared with the
//! setting that wins for it (D395 `#[model(table_prefix, table_suffix)]`), and `Model::TABLE`
//! is the table name. An explicit `table = ".."` is used as written.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `MyApplication::Business::Company` under `ActiveRecord::Base.table_name_prefix = "global_"`.
#[model(table_prefix = "global_")]
pub struct Company {
    pub id: Id<Company>,
}

/// `MyApplication::Business::Company` under `ActiveRecord::Base.table_name_suffix = "_global"`.
pub mod global_suffix {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_global")]
    pub struct Company {
        pub id: Id<Company>,
    }
}

/// `Prefixed::Company` and `Prefixed::Nested::Company`: the module's `table_name_prefix =
/// "prefixed_"`, which the global prefix does not replace.
pub mod prefixed {
    use loco_orm::prelude::*;

    #[model(table_prefix = "prefixed_")]
    pub struct Company {
        pub id: Id<Company>,
    }

    pub mod nested {
        use loco_orm::prelude::*;

        #[model(table_prefix = "prefixed_")]
        pub struct Company {
            pub id: Id<Company>,
        }
    }

    /// `Prefixed::Firm`: `self.table_name = "companies"`.
    #[model(table = "companies")]
    pub struct Firm {
        pub id: Id<Firm>,
    }
}

/// `Suffixed::Company` and `Suffixed::Nested::Company`: the module's `table_name_suffix =
/// "_suffixed"`.
pub mod suffixed {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_suffixed")]
    pub struct Company {
        pub id: Id<Company>,
    }

    pub mod nested {
        use loco_orm::prelude::*;

        #[model(table_suffix = "_suffixed")]
        pub struct Company {
            pub id: Id<Company>,
        }
    }

    /// `Suffixed::Firm`: `self.table_name = "companies"`.
    #[model(table = "companies")]
    pub struct Firm {
        pub id: Id<Firm>,
    }
}
