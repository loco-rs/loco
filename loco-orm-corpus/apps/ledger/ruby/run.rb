# Ledger, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [G01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

class Book < ActiveRecord::Base; end
class Account < ActiveRecord::Base
  self.locking_column = nil
end

STEPS = {}

# G01 chart_of_accounts: depth-first pre-order, siblings by code, roots depth 0.
STEPS["G01"] = lambda do
  book = Book.find_by!(slug: "acme-us")
  rows = Account.where(book_id: book.id).order(:code).to_a
  out = []
  walk = lambda do |parent, depth|
    rows.select { |a| a.parent_id == parent }.each do |a|
      out << { code: a.code, name: a.name, kind: a.kind, depth: depth }
      walk.call(a.id, depth + 1)
    end
  end
  walk.call(nil, 0)
  out
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
