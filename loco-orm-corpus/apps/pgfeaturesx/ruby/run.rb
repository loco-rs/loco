# pgfeaturesx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ON_PG = DIALECT == :postgres

class Account < ActiveRecord::Base; end
class Person < ActiveRecord::Base; end
class Parent < ActiveRecord::Base; end
class Child < ActiveRecord::Base; end
class Label < ActiveRecord::Base; end
class Node < ActiveRecord::Base; end

def label
  yield
  nil
rescue ActiveRecord::RecordNotUnique
  "unique_violation"
rescue ActiveRecord::InvalidForeignKey
  "foreign_key_violation"
end

def squash(text) = text.to_s.gsub("::text", "").gsub(/[^A-Za-z0-9=_]/, "").downcase

STEPS = {}

STEPS["F01"] = lambda do
  dup_active = label { Account.create!(email: "a@x") }
  dup_deleted = label { Account.create!(email: "b@x", deleted: true) }
  revive = label { Account.find(3).update!(deleted: false) }
  { dup_active: dup_active, dup_deleted: dup_deleted, revive: revive,
    rows: Account.order(:id).pluck(:email, :deleted).map { |e, d| [e, d == true || d == 1] } }
end

STEPS["F02"] = lambda do
  { lower: label { Person.create!(email: "ann@x") }, other: label { Person.create!(email: "Bob@x") } }
end

STEPS["F03"] = lambda do
  %w[accounts people].map do |t|
    idx = ActiveRecord::Base.connection.indexes(t).select { |i| i.name.start_with?("uniq_") }.map do |i|
      key = Array(i.columns).map { |c| squash(c) }
      [i.name, i.unique, key, i.where && squash(i.where)]
    end
    { t => idx.sort_by(&:to_s) }
  end
end

STEPS["F04"] = lambda do
  next({ n_a: "sqlite" }) unless ON_PG

  ordered = label do
    ActiveRecord::Base.transaction do
      Child.create!(parent_id: 7)
      Parent.create!(id: 7, name: "late")
    end
  end
  broken = label { ActiveRecord::Base.transaction { Child.create!(parent_id: 99) } }
  { child_first: ordered, missing_parent: broken, children: Child.count }
end

STEPS["F05"] = lambda do
  next({ n_a: "sqlite" }) unless ON_PG

  Label.create!(name: "abc")
  dup = label { Label.create!(name: "ABC") }
  { dup: dup, found: Label.where(name: "ABC").pluck(:name) }
end

STEPS["F06"] = lambda do
  next({ n_a: "sqlite" }) unless ON_PG

  %w[top top.science top.science.astronomy top.hobbies].each { |p| Node.create!(path: p) }
  { descendants: Node.where("path <@ ?", "top.science").order(:id).pluck(:path),
    ancestors: Node.where("path @> ?", "top.science.astronomy").order(:id).pluck(:path) }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
