# dbcascade, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Parent < ActiveRecord::Base
  has_many :kids_both, class_name: "KidBoth", foreign_key: :parent_id, dependent: :delete_all
end
class KidCascade < ActiveRecord::Base; self.table_name = "kids_cascade"; end
class KidNullify < ActiveRecord::Base; self.table_name = "kids_nullify"; end
class KidRestrict < ActiveRecord::Base; self.table_name = "kids_restrict"; end
class KidNoAction < ActiveRecord::Base; self.table_name = "kids_noaction"; end
class KidBoth < ActiveRecord::Base; self.table_name = "kids_both"; end
class KidDeferred < ActiveRecord::Base; self.table_name = "kids_deferred"; end

def klass_label(err)
  case err
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::StatementInvalid then "foreign_key_violation:#{err.class}" if err.message =~ /foreign key/i
  else "#{err.class}"
  end || "#{err.class}"
end

def attempt
  yield
  "ok"
rescue StandardError => e
  klass_label(e)
end

def parents
  Parent.order(:id).pluck(:id)
end

def rows(klass)
  klass.order(:id).pluck(:id, :parent_id)
end

STEPS = {}

STEPS["D01"] = lambda do
  Parent.where(id: 1).delete_all
  { parents: parents, kids: rows(KidCascade) }
end

STEPS["D02"] = lambda do
  Parent.where(id: 2).update_all("id = id + 18")
  { parents: parents, kids: rows(KidCascade) }
end

STEPS["D03"] = lambda do
  Parent.where(id: 3).delete_all
  { parents: parents, kids: rows(KidNullify) }
end

STEPS["D04"] = lambda do
  out = attempt { Parent.where(id: 4).delete_all }
  { delete: out, parents: parents, kids: rows(KidRestrict) }
end

STEPS["D05"] = lambda do
  out = attempt { KidNoAction.where(id: 1).delete_all }
  out2 = attempt { Parent.where(id: 5).delete_all }
  { kid_delete: out, parent_delete: out2, parents: parents, kids: rows(KidNoAction) }
end

STEPS["D06"] = lambda do
  out = attempt { Parent.find(5).destroy }
  { delete: out, parents: parents, kids: rows(KidBoth) }
end

STEPS["D07"] = lambda do
  bad = attempt { KidDeferred.transaction { KidDeferred.create!(parent_id: 999) } }
  fixed = attempt do
    KidDeferred.transaction do
      KidDeferred.create!(parent_id: 77)
      Parent.create!(id: 77, name: "p77")
    end
  end
  { bad: bad, fixed: fixed, kids: rows(KidDeferred) }
end

STEPS["D08"] = lambda do
  inside = attempt { ActiveRecord::Base.connection.disable_referential_integrity { KidRestrict.create!(parent_id: 555) } }
  check = attempt { ActiveRecord::Base.connection.check_all_foreign_keys_valid! }
  after = attempt { KidRestrict.create!(parent_id: 556) }
  { inside: inside, check: check, after: after }
end

STEPS["D09"] = lambda do
  orphan = attempt { KidCascade.create!(parent_id: 888) }
  key_change = attempt { Parent.where(id: 4).update_all("id = id + 100") }
  { orphan: orphan, restrict_key_change: key_change }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
