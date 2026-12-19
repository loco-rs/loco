// connection_pool_test.rb:1020 `pool.lease_connection.visitor.is_a?(Arel::Visitors::ToSql)`.
// A connection renders through the dialect's renderer; there is no visitor object to read from it.

fn probe(conn: loco_orm::connection_pool::LeasedConnection) {
    let _ = conn.visitor();
}

fn main() {}
// probe-expects: E0599
