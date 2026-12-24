//! Conformance tests, area `activemodel` (`activemodel/test/cases`), group `am_types`: one module per
//! Rails test file, one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! Every file of the group is declared here already.
#![allow(
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::float_cmp,
    reason = "test code"
)]
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity,
    reason = "a test is named after its Rails test, and a port keeps the statements of that test"
)]

/// `secure_password_test.rb`: 44 manifest rows.
mod am__secure_password;
/// `serialization_test.rb`: 20 manifest rows.
mod am__serialization;
/// `serializers/json_serialization_test.rb`: 27 manifest rows.
mod am__serializers__json_serialization;
/// `type_test.rb`: 1 manifest rows.
mod am__type;
/// `type/big_integer_test.rb`: 5 manifest rows.
mod am__type__big_integer;
/// `type/binary_test.rb`: 2 manifest rows.
mod am__type__binary;
/// `type/boolean_test.rb`: 1 manifest rows.
mod am__type__boolean;
/// `type/date_test.rb`: 2 manifest rows.
mod am__type__date;
/// `type/date_time_test.rb`: 5 manifest rows.
mod am__type__date_time;
/// `type/decimal_test.rb`: 10 manifest rows.
mod am__type__decimal;
/// `type/float_test.rb`: 3 manifest rows.
mod am__type__float;
/// `type/immutable_string_test.rb`: 2 manifest rows.
mod am__type__immutable_string;
/// `type/integer_test.rb`: 22 manifest rows.
mod am__type__integer;
/// `type/registry_test.rb`: 3 manifest rows.
mod am__type__registry;
/// `type/serialize_cast_value_test.rb`: 11 manifest rows.
mod am__type__serialize_cast_value;
/// `type/string_test.rb`: 4 manifest rows.
mod am__type__string;
/// `type/time_test.rb`: 3 manifest rows.
mod am__type__time;
/// `type/value_test.rb`: 2 manifest rows.
mod am__type__value;
