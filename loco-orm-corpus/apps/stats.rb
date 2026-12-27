# CORPUS_STATS=1: statements and wall time per step on stderr, `STAT <step> <statements> <tx> <ms>`
# (D1858). Schema reads (name SCHEMA) are not counted; BEGIN, SAVEPOINT, COMMIT carry the name TRANSACTION.
require "active_support/notifications"

def with_stats(id)
  return yield unless ENV["CORPUS_STATS"]
  total = tx = 0
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    next if payload[:name] == "SCHEMA"
    warn "SQL #{payload[:sql].gsub("\n", " ")}" if ENV["CORPUS_STATS"] == "2"
    total += 1
    tx += 1 if payload[:name] == "TRANSACTION"
  end
  t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC)
  value = yield
  ms = (Process.clock_gettime(Process::CLOCK_MONOTONIC) - t0) * 1000
  warn format("STAT %s %d %d %.3f", id, total, tx, ms)
  value
ensure
  ActiveSupport::Notifications.unsubscribe(sub) if sub
end
