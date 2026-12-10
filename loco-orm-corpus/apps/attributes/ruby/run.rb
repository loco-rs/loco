# Attributes, ActiveRecord side (D1851). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class MoneyType < ActiveRecord::Type::Integer
  def cast(value) = value.is_a?(String) ? (BigDecimal(value.strip) * 100).round.to_i : super
end
ActiveRecord::Type.register(:cents, MoneyType)

ActiveRecord.raise_on_assign_to_attr_readonly = true # the Rails 7.1+ app default

class Product < ActiveRecord::Base
  normalizes :name, with: ->(n) { n.squish }
  normalizes :sku, with: ->(s) { s.strip.upcase }
  attribute :price, :cents
  serialize :tags, type: Array, coder: JSON
  store_accessor :settings, :color, :size
  enum :status, { draft: "draft", live: "live", retired: "retired" }, prefix: true, validate: true
  enum :kind, { physical: 0, digital: 1 }, suffix: true
  attr_readonly :code
end

def raw(id, col) = ActiveRecord::Base.connection.select_value("SELECT #{col} FROM products WHERE id = #{id}")
def json(v) = v.is_a?(String) ? JSON.parse(v) : v
def prod(p) = { name: p.name, sku: p.sku, price: p.price }
def create(**attrs)
  Product.create!({ name: "Item", sku: "it-0", price: 100, tags: [], settings: {}, status: "draft", kind: "physical",
                    code: "C-100" }.merge(attrs))
end

STEPS = {}

# A01 normalizers run on assignment.
STEPS["A01"] = lambda do
  p = create(name: "  Widget   Pro ", sku: " wp-9 ", price: "12.34", tags: ["x"])
  prod(Product.find(p.id))
end

# A02 a normalizer also applies to a lookup value.
STEPS["A02"] = lambda { { by_sku: Product.find_by(sku: " an-1 ")&.name, normalized: Product.normalize_value_for(:sku, " an-1 ") } }

# A03 a custom type: a string casts to cents, the column holds cents.
STEPS["A03"] = lambda do
  p = Product.find(1)
  before = p.price
  p.price = "5.5"
  changed = p.price_changed?
  p.save!
  { before: before, after: p.price, changed: changed, stored: raw(1, "price").to_i }
end

# A04 the default of a custom-typed column.
STEPS["A04"] = lambda { { default: Product.new.price, cast_int: Product.new(price: 7).price, cast_text: Product.new(price: "0.075").price } }

# A05 a serialized array.
STEPS["A05"] = lambda do
  p = Product.find(3)
  before = p.tags
  p.tags = p.tags + ["hd"]
  p.save!
  { before: before, stored: raw(3, "tags"), now: Product.find(3).tags }
end

# A06 the default of a serialized array.
STEPS["A06"] = lambda { { default: Product.new.tags, nil_cast: Product.new(tags: nil).tags } }

# A07 store accessors.
STEPS["A07"] = lambda do
  p = Product.find(1)
  before = { color: p.color, size: p.size }
  p.color = "red"
  { before: before, changed: p.color_changed?, size_changed: p.size_changed? }.tap do |h|
    p.save!
    h[:stored] = json(raw(1, "settings"))
    h[:now] = { color: Product.find(1).color, size: Product.find(1).size }
  end
end

# A08 a store with nothing in it.
STEPS["A08"] = lambda do
  p = Product.find(2)
  before = { color: p.color, size: p.size, settings: json(p.settings).dup }
  p.size = "s"
  p.save!
  { before: before, stored: json(raw(2, "settings")) }
end

# A09 enum with prefix: predicates and scopes.
STEPS["A09"] = lambda do
  a = Product.find(1)
  { live: Product.status_live.count, draft: Product.status_draft.count, retired: Product.status_retired.count,
    one_live: a.status_live?, one_draft: a.status_draft?, status: a.status }
end

# A10 enum with suffix: predicates, scopes and bang setters.
STEPS["A10"] = lambda do
  c = Product.find(3)
  out = { digital: c.digital_kind?, physical: c.physical_kind?, digital_count: Product.digital_kind.count }
  a = Product.find(1)
  a.digital_kind!
  out[:after_bang] = [a.kind, raw(1, "kind").to_i]
  a.physical_kind!
  out[:reverted] = [a.kind, raw(1, "kind").to_i]
  out
end

# A11 `validate: true`: an unknown value is a validation error, not an exception.
STEPS["A11"] = lambda do
  p = Product.new(status: "bogus")
  { valid: p.valid?, errors: p.errors[:status] }
end

# A12 attr_readonly: assigning a readonly attribute raises.
STEPS["A12"] = lambda do
  p = Product.find(1)
  err = begin
    p.update!(code: "NEW")
    nil
  rescue ActiveRecord::ReadonlyAttributeError
    "readonly_attribute"
  end
  { error: err, stored: raw(1, "code") }
end

# A13 other columns still update.
STEPS["A13"] = lambda do
  p = Product.find(1)
  p.update!(stock: 6)
  { stock: Product.find(1).stock, code: Product.find(1).code }
end

# A14 dirty tracking before a save.
STEPS["A14"] = lambda do
  p = Product.find(2)
  p.name = "Balloon Pro"
  p.stock = 3
  { will_name: p.will_save_change_to_name?, will_price: p.will_save_change_to_price?, in_db: p.name_in_database,
    changes: p.changes.transform_values { |v| v }.sort.to_h }
end

# A15 dirty tracking after a save.
STEPS["A15"] = lambda do
  p = Product.find(2)
  p.name = "Balloon Pro"
  p.stock = 3
  p.save!
  { saved: p.saved_changes.keys.sort - %w[updated_at], name: p.saved_change_to_name, before: p.attribute_before_last_save(:name),
    previous: p.previous_changes.except("updated_at").sort.to_h, will_after: p.will_save_change_to_name? }
end

# A16 restore_attributes.
STEPS["A16"] = lambda do
  p = Product.find(2)
  p.name = "Other"
  p.stock = 99
  p.restore_stock!
  mid = { name: p.name, stock: p.stock }
  p.restore_attributes
  { mid: mid, after: { name: p.name, stock: p.stock }, changed: p.changed? }
end

# A17 a normalized assignment equal to the stored value is not a change.
STEPS["A17"] = lambda do
  p = Product.find(1)
  p.name = "  Anvil  "
  { changed: p.changed?, will: p.will_save_change_to_name? }
end

# A18 saved changes of an enum and a custom-typed column.
STEPS["A18"] = lambda do
  p = Product.find(2)
  p.update!(status: "live", price: "3.00")
  { status: p.saved_change_to_status, price: p.saved_change_to_price }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
