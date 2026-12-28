//! `connection_adapters/connection_swapping_nested_test.rb` (D2709), the four rows about swapping roles and shards per
//! base. Rails' `db_config.name` of the pool a base uses is the name `connects_to` gave: `primary`, then `_shard_one` for
//! a shard and `_replica` for the reading role. A `Registry` keeps one `Db` per (base, shard); `route` folds the scope's
//! overlays for one base, and the name is read back from the routed role and shard, so what is checked is which
//! database and role each nested `Scope` picked.
use loco_orm::{Base, Registry, Role, Routed, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_err, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

const PRIMARY: Base = Base("PrimaryBase");
const SECONDARY: Base = Base("SecondaryBase");
const TERTIARY: Base = Base("TertiaryBase");
const ONE: ShardKey = ShardKey("shard_one");
const TWO: ShardKey = ShardKey("shard_two");

fn registry(cx: &Cx, primary: &[ShardKey], secondary: &[ShardKey]) -> Registry {
    let mut r = Registry::new();
    for s in primary {
        r = r.connect(PRIMARY, *s, cx.db().clone());
    }
    for s in secondary {
        r = r.connect(SECONDARY, *s, cx.db().clone());
    }
    r
}

/// `Base.connection_pool.db_config.name`.
fn name(reg: &Registry, base: Base, scope: &Scope) -> String {
    let routed: Routed = reg.route(base, scope).expect("the scope routes");
    let stem = base.0.trim_end_matches("Base").to_lowercase();
    let shard = if routed.shard() == ShardKey::DEFAULT {
        String::new()
    } else {
        format!("_{}", routed.shard().0)
    };
    let replica = if routed.role() == Role::Reading {
        "_replica"
    } else {
        ""
    };
    format!("{stem}{shard}{replica}")
}

/// `ModelInheritingFromNonConnectionAbstractClass < NonConnectionAbstractClass < SecondaryBase`: a model of the secondary
/// database.
#[model(table_name = "people", database = "SecondaryBase")]
pub struct SecondaryModel {
    pub id: Id<SecondaryModel>,
}

/// `ModelInheritingFromNonConnectionAbstractClass.current_role`
fn model_role(reg: &Registry, scope: &Scope) -> Sym {
    let routed = SecondaryModel::routed(reg, scope).expect("the scope routes");
    Sym::new(if routed.role() == Role::Reading {
        "reading"
    } else {
        "writing"
    })
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_roles_can_be_swapped_granularly() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT], &[ShardKey::DEFAULT]);
    let (p, s) = (PRIMARY, SECONDARY);
    // Switch everything to writing
    let writing = Scope::new().role(Role::Writing);
    check("L65", &name(&reg, p, &writing));
    check("L66", &name(&reg, s, &writing));
    // Switch only primary to reading
    let primary_reading = writing.on(&[p]).role(Role::Reading);
    check("L70", &name(&reg, p, &primary_reading));
    check("L71", &name(&reg, s, &primary_reading));
    // Switch global to reading
    let reading = primary_reading.role(Role::Reading);
    check("L75", &name(&reg, p, &reading));
    check("L76", &name(&reg, s, &reading));
    // Switch only secondary to writing
    let secondary_writing = reading.on(&[s]).role(Role::Writing);
    check("L80", &model_role(&reg, &secondary_writing));
    check("L81", &name(&reg, p, &secondary_writing));
    check("L82", &name(&reg, s, &secondary_writing));
    // Switch only secondary to reading
    let secondary_reading = reading.on(&[s]).role(Role::Reading);
    check("L87", &model_role(&reg, &secondary_reading));
    check("L88", &name(&reg, p, &secondary_reading));
    check("L89", &name(&reg, s, &secondary_reading));
    // Ensure restored to global reading
    check("L93", &name(&reg, p, &reading));
    check("L94", &name(&reg, s, &reading));
    // Switch everything to writing (inside the primary reading block)
    let everything_writing = primary_reading.role(Role::Writing);
    check("L99", &name(&reg, p, &everything_writing));
    check("L100", &name(&reg, s, &everything_writing));
    // Ensure restored to primary reading
    check("L104", &name(&reg, p, &primary_reading));
    check("L105", &name(&reg, s, &primary_reading));
    // Ensure restored to global writing
    check("L109", &name(&reg, p, &writing));
    check("L110", &name(&reg, s, &writing));
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_shards_can_be_swapped_granularly() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(
        &cx,
        &[ShardKey::DEFAULT, ONE],
        &[ShardKey::DEFAULT, ONE, TWO],
    );
    let (p, s) = (PRIMARY, SECONDARY);
    let default = Scope::new()
        .on(&[p, s])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    check("L155", &name(&reg, p, &default));
    check("L156", &name(&reg, s, &default));
    // Switch only primary to shard_one
    let primary_one = default.on(&[p]).shard(ONE);
    check("L160", &name(&reg, p, &primary_one));
    check("L161", &name(&reg, s, &primary_one));
    // Switch global to shard_one
    let global_one = primary_one.shard(ONE);
    check("L165", &name(&reg, p, &global_one));
    check("L166", &name(&reg, s, &global_one));
    // Switch only secondary to shard_two
    let secondary_two = global_one.on(&[s]).shard(TWO);
    check("L170", &name(&reg, p, &secondary_two));
    check("L171", &name(&reg, s, &secondary_two));
    // Ensure restored to global shard_one
    check("L175", &name(&reg, p, &global_one));
    check("L176", &name(&reg, s, &global_one));
    // When shard not specified, leave things as-is
    let role_only = global_one.role(Role::Writing);
    check("L180", &name(&reg, p, &role_only));
    check("L181", &name(&reg, s, &role_only));
    // Switch everything to default
    let back_default = primary_one.shard(ShardKey::DEFAULT);
    check("L187", &name(&reg, p, &back_default));
    check("L188", &name(&reg, s, &back_default));
    // Ensure restored to primary shard_one
    check("L192", &name(&reg, p, &primary_one));
    check("L193", &name(&reg, s, &primary_one));
    // Ensure restored to global default
    check("L197", &name(&reg, p, &default));
    check("L198", &name(&reg, s, &default));
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_roles_and_shards_can_be_swapped_granularly(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(
        &cx,
        &[ShardKey::DEFAULT, ONE],
        &[ShardKey::DEFAULT, ONE, TWO],
    );
    let (p, s) = (PRIMARY, SECONDARY);
    let writing_default = Scope::new()
        .on(&[p, s])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    check("L293", &name(&reg, p, &writing_default));
    check("L294", &name(&reg, s, &writing_default));
    // Switch only primary to reading, shard_one
    let primary_reading_one = writing_default.on(&[p]).connected_to(Role::Reading, ONE);
    check("L298", &name(&reg, p, &primary_reading_one));
    check("L299", &name(&reg, s, &primary_reading_one));
    // Switch global to reading, shard_one
    let global_reading_one = primary_reading_one
        .on(&[p, s])
        .connected_to(Role::Reading, ONE);
    check("L303", &name(&reg, p, &global_reading_one));
    check("L304", &name(&reg, s, &global_reading_one));
    // Switch only secondary to writing shard_two
    let secondary_writing_two = global_reading_one.on(&[s]).connected_to(Role::Writing, TWO);
    check("L308", &name(&reg, p, &secondary_writing_two));
    check("L309", &name(&reg, s, &secondary_writing_two));
    // Ensure restored to global reading, shard_one
    check("L313", &name(&reg, p, &global_reading_one));
    check("L314", &name(&reg, s, &global_reading_one));
    // When shard not specified, leave shard alone
    let writing_only = global_reading_one.role(Role::Writing);
    check("L318", &name(&reg, p, &writing_only));
    check("L319", &name(&reg, s, &writing_only));
    // Switch everything to writing, shard default
    let writing_default_again = primary_reading_one
        .on(&[p, s])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    check("L325", &name(&reg, p, &writing_default_again));
    check("L326", &name(&reg, s, &writing_default_again));
    // Ensure restored to primary reading shard_one, secondary writing default
    check("L330", &name(&reg, p, &primary_reading_one));
    check("L331", &name(&reg, s, &primary_reading_one));
    // Ensure restored to global writing, default shard
    check("L335", &name(&reg, p, &writing_default));
    check("L336", &name(&reg, s, &writing_default));
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_shard_swapping_prohibition_exception_recovery(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT, ONE, TWO], &[]);
    let p = PRIMARY;
    let default = Scope::new()
        .on(&[p])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    check("L228", &name(&reg, p, &default));
    let one = default.on(&[p]).shard(ONE);
    check("L232", &name(&reg, p, &one));
    // PrimaryBase.prohibit_shard_swapping { PrimaryBase.connected_to(shard: :shard_two) }
    let prohibited = one.on(&[p]).prohibit_shard_swapping().on(&[p]).shard(TWO);
    let refused = reg.route(p, &prohibited).map(|_| ());
    check_err("L235", &refused);
    check_match("L238", &refused.unwrap_err().to_string(), "cannot swap");
    check("L241", &name(&reg, p, &one));
    // ActiveRecord::Base.connected_to_many([PrimaryBase], shard: :shard_two, role: :writing)
    let prohibited = one
        .on(&[p])
        .prohibit_shard_swapping()
        .on(&[p])
        .connected_to(Role::Writing, TWO);
    let refused = reg.route(p, &prohibited).map(|_| ());
    check_err("L244", &refused);
    check_match("L247", &refused.unwrap_err().to_string(), "cannot swap");
    check("L250", &name(&reg, p, &one));
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_connected_to_many() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let mut reg = registry(
        &cx,
        &[ShardKey::DEFAULT, ONE],
        &[ShardKey::DEFAULT, ONE, TWO],
    );
    for shard in [ShardKey::DEFAULT, ONE, TWO] {
        reg = reg.connect(TERTIARY, shard, cx.db().clone());
    }
    let (p, s, t) = (PRIMARY, SECONDARY, TERTIARY);
    let writing = Scope::new()
        .on(&[p, s, t])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    check("L391", &name(&reg, p, &writing));
    check("L392", &name(&reg, s, &writing));
    check("L393", &name(&reg, t, &writing));
    // Switch two to reading: connected_to_many([SecondaryBase, TertiaryBase], role: :reading)
    let two_reading = writing.on(&[s, t]).role(Role::Reading);
    check("L397", &name(&reg, p, &two_reading));
    check("L398", &name(&reg, s, &two_reading));
    check("L399", &name(&reg, t, &two_reading));
    // Switch one back
    let one_back = two_reading.on(&[t]).role(Role::Writing);
    check("L403", &name(&reg, p, &one_back));
    check("L404", &name(&reg, s, &one_back));
    check("L405", &name(&reg, t, &one_back));
    // Switched back
    check("L410", &name(&reg, p, &writing));
    check("L411", &name(&reg, s, &writing));
    check("L412", &name(&reg, t, &writing));
}
