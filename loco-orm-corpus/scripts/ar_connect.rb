# Shared ActiveRecord connection for corpus run.rb files (D646): the first CLI argument is a SQLite
# file path or a postgres:// URL. Returns :sqlite or :postgres.
require "active_record"

def ar_connect(target, pool: 40, timeout_ms: 60_000)
  if target.start_with?("postgres://", "postgresql://")
    ActiveRecord::Base.establish_connection(url: target, pool: pool)
    ActiveRecord::Base.connection.execute("SET TIME ZONE 'UTC'")
    :postgres
  else
    ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: target, pool: pool,
                                            timeout: timeout_ms, default_transaction_mode: :immediate)
    ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")
    :sqlite
  end
end
