# Jobs, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [J01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

def ts(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

class JobQueue < ActiveRecord::Base
  self.table_name = "queues"
end
class Batch < ActiveRecord::Base; end
class Job < ActiveRecord::Base
  self.locking_column = nil
end
class JobExecution < ActiveRecord::Base; end
class Worker < ActiveRecord::Base; end
class RecurringTask < ActiveRecord::Base; end
class RecurringExecution < ActiveRecord::Base; end

STEPS = {}

# J08 stale_workers
STEPS["J08"] = lambda do
  Worker.where("last_heartbeat_at < ?", NOW - 300).order(:name).map do |w|
    { name: w.name, last_heartbeat_at: ts(w.last_heartbeat_at) }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
