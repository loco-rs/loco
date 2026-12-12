# tenancy, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [T01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "active_support/current_attributes"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Current < ActiveSupport::CurrentAttributes
  attribute :tenant_id
end

class Tenant < ActiveRecord::Base
end

class Member < ActiveRecord::Base
  default_scope { where(tenant_id: Current.tenant_id) }
  validates :email, uniqueness: { scope: :tenant_id }
end

class Widget < ActiveRecord::Base
  self.abstract_class = false
end

def widgets_for(prefix)
  Class.new(ActiveRecord::Base) do
    self.table_name_prefix = prefix
    self.table_name = "#{prefix}widgets"
    def self.name = "Widget"
  end
end

class Doc < ActiveRecord::Base
  self.table_name = "docs"
end

def na(why) = { "n_a" => why }
def label(e) = e.is_a?(ActiveRecord::RecordNotFound) ? "not_found" : "#{e.class}:#{e.message[0, 60]}"
def emails = Member.order(:id).pluck(:email)

STEPS = {}

# T01 the default scope follows the current tenant.
STEPS["T01"] = lambda do
  out = {}
  Current.tenant_id = 1
  out["acme"] = emails
  out["acme_count"] = Member.count
  Current.tenant_id = 2
  out["beta"] = emails
  out["unscoped"] = Member.unscoped.order(:id).pluck(:tenant_id, :email)
  Current.tenant_id = nil
  out["none"] = emails
  out
end

# T02 writes are stamped with the tenant; update_all and delete stay inside it.
STEPS["T02"] = lambda do
  Current.tenant_id = 1
  fresh = Member.new
  m = Member.create!(email: "cat@x.io", name: "Cat")
  Current.tenant_id = 2
  Member.create!(email: "dee@x.io", name: "Dee")
  moved = Member.update_all(name: "renamed")
  Current.tenant_id = 1
  out = { "new_tenant" => fresh.tenant_id, "created" => [m.tenant_id, Member.find(m.id).tenant_id],
          "acme_names" => Member.order(:id).pluck(:name), "renamed" => moved }
  Current.tenant_id = 2
  out["beta_names"] = Member.order(:id).pluck(:name)
  out["deleted"] = Member.where(email: "dee@x.io").delete_all
  out["raw"] = Member.unscoped.order(:id).pluck(:tenant_id, :email, :name)
  out
end

# T03 uniqueness is scoped to the tenant.
STEPS["T03"] = lambda do
  out = {}
  Current.tenant_id = 1
  out["same_tenant"] = begin
    m = Member.new(email: "cat@x.io", name: "Dup")
    [m.valid?, m.errors.details.flat_map { |a, ds| ds.map { |d| [a.to_s, d[:error].to_s] } }]
  end
  Current.tenant_id = 2
  out["other_tenant"] = begin
    m = Member.new(email: "cat@x.io", name: "Other")
    [m.valid?, m.save]
  end
  Current.tenant_id = 1
  out["update_to_taken"] = begin
    m = Member.find_by!(email: "bob@x.io")
    m.email = "ann@x.io"
    [m.valid?, m.errors.details.flat_map { |a, ds| ds.map { |d| [a.to_s, d[:error].to_s] } }]
  end
  out["counts"] = Member.unscoped.group(:tenant_id).order(:tenant_id).count.to_a
  out
end

# T04 a block sets the tenant and puts it back, also when it raises.
STEPS["T04"] = lambda do
  out = {}
  Current.tenant_id = 1
  inner = Current.set(tenant_id: 2) { [Current.tenant_id, emails] }
  out["inner"] = inner
  out["after"] = [Current.tenant_id, emails.size]
  begin
    Current.set(tenant_id: 2) { raise "boom" }
  rescue RuntimeError
    out["after_raise"] = Current.tenant_id
  end
  out["nested"] = Current.set(tenant_id: 2) { Current.set(tenant_id: 1) { Current.tenant_id } }
  out
end

# T05 other tenants' rows are not found; unscoped finds them.
STEPS["T05"] = lambda do
  Current.tenant_id = 1
  other = Member.unscoped.where(tenant_id: 2).first
  found = begin
    Member.find(other.id)
  rescue => e
    label(e)
  end
  { "find_other" => found, "unscoped_find" => Member.unscoped.find(other.id).email,
    "exists" => Member.exists?(other.id), "where" => Member.where(id: other.id).count,
    "find_by" => Member.find_by(id: other.id)&.email }
end

# T06 a table name prefix per tenant.
STEPS["T06"] = lambda do
  out = {}
  %w[acme_ beta_].each do |prefix|
    w = widgets_for(prefix)
    out[prefix] = { "table" => w.table_name, "before" => w.order(:id).pluck(:name) }
    w.create!(name: "new-#{prefix}")
    out[prefix]["after"] = w.order(:id).pluck(:name)
    out[prefix]["count"] = w.count
  end
  out
end

# T07 PostgreSQL: one table name in two schemas, search_path switched per tenant.
STEPS["T07"] = lambda do
  next na("sqlite has no schemas") unless DIALECT == :postgres
  conn = ActiveRecord::Base.connection
  out = {}
  %w[t_acme t_beta].each do |schema|
    conn.schema_search_path = schema
    Doc.reset_column_information
    out[schema] = { "path" => conn.schema_search_path, "schema" => conn.select_value("select current_schema()"), "before" => Doc.order(:id).pluck(:title) }
    Doc.create!(title: "doc-#{schema}")
    out[schema]["after"] = Doc.order(:id).pluck(:title)
  end
  conn.schema_search_path = "t_acme"
  Doc.reset_column_information
  out["back"] = Doc.order(:id).pluck(:title)
  out["schemas"] = conn.schema_names.select { |s| s.start_with?("t_") }.sort
  out["qualified"] = conn.select_value("select count(*) from t_beta.docs").to_i
  conn.schema_search_path = "public"
  out
end

# T08 PostgreSQL: a block restores the previous path, also on error.
STEPS["T08"] = lambda do
  next na("sqlite has no schemas") unless DIALECT == :postgres
  conn = ActiveRecord::Base.connection
  conn.schema_search_path = "public"
  within = lambda do |schema, &blk|
    was = conn.schema_search_path
    conn.schema_search_path = schema
    Doc.reset_column_information
    blk.call
  ensure
    conn.schema_search_path = was
    Doc.reset_column_information
  end
  out = {}
  out["a"] = within.call("t_acme") { Doc.count }
  out["b"] = within.call("t_beta") { Doc.count }
  out["nested"] = within.call("t_acme") { [Doc.count, within.call("t_beta") { Doc.count }, Doc.count] }
  path_before = conn.schema_search_path
  out["raised"] = begin
    within.call("t_beta") { raise "boom" }
  rescue RuntimeError
    conn.schema_search_path == path_before
  end
  out["table_missing_in_public"] = conn.table_exists?("docs")
  out
end

# T09 each thread keeps its own tenant.
STEPS["T09"] = lambda do
  results = [1, 2].map do |t|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        Current.tenant_id = t
        sleep 0.05
        [t, Current.tenant_id, Member.count]
      end
    end
  end.map(&:value)
  { "threads" => results.sort, "main" => Current.tenant_id }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  Current.reset
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
