# Franchise, ActiveRecord side (D1836). `ruby run.rb <db> [R01 ..]` prints one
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

class Franchise < ActiveRecord::Base
  has_many :stores, dependent: :destroy
end
class Store < ActiveRecord::Base
  self.primary_key = [:franchise_id, :number]
  has_many :employees, foreign_key: [:franchise_id, :store_number], dependent: :destroy
  has_many :sales, foreign_key: [:franchise_id, :store_number], dependent: :destroy
  has_many :sale_items, through: :sales, source: :items
end
class Employee < ActiveRecord::Base
  belongs_to :store, foreign_key: [:franchise_id, :store_number], touch: true
end
class Sale < ActiveRecord::Base
  self.primary_key = [:franchise_id, :id]
  belongs_to :store, foreign_key: [:franchise_id, :store_number]
  has_many :items, class_name: "SaleItem", foreign_key: [:franchise_id, :sale_id], dependent: :destroy
end
class SaleItem < ActiveRecord::Base
  belongs_to :sale, foreign_key: [:franchise_id, :sale_id]
end
class Shift < ActiveRecord::Base
  query_constraints :franchise_id, :id
end

STEPS = {}

# insert_all / upsert_all stamp created_at/updated_at with the DATABASE clock (insert_all.rb:221 high_precision_current_timestamp),
# which cannot be reproduced; the rows below carry explicit stamps instead.

STEPS["F01"] = lambda do
  { find: Store.find([1, 2]).name, many: Store.find([[2, 1], [1, 1]]).map(&:name),
    exists: [Store.exists?(Store.primary_key => [[1, 2]]), Store.exists?(Store.primary_key => [[9, 9]])],
    missing: (begin; Store.find([9, 9]); "found"; rescue ActiveRecord::RecordNotFound; "not_found"; end),
    ids: Store.order(:franchise_id, :number).ids, id_of: Store.find([2, 2]).id,
    same_number: Store.where(number: 1).order(:franchise_id).pluck(:name),
    by_find_by: Store.find_by(franchise_id: 2, number: 2)&.city, sale: Sale.find([1, 4]).amount }
end

STEPS["F02"] = lambda do
  s = Store.find([1, 1])
  { emps: s.employees.order(:id).pluck(:name), sales: s.sales.order(:id).pluck(:amount),
    other: Store.find([2, 1]).employees.order(:id).pluck(:name), none: Store.find([1, 3]).employees.to_a.size,
    count: s.employees.count, sum: s.sales.sum(:amount), items: Sale.find([2, 5]).items.order(:id).pluck(:sku) }
end

STEPS["F03"] = lambda do
  { emp: Employee.find(4).store.name, sale: Sale.find([2, 3]).store.city,
    preload: Employee.preload(:store).order(:id).map { |e| e.store.name },
    item_sale: SaleItem.find(5).sale.amount, item_store: SaleItem.preload(sale: :store).order(:id).map { |i| i.sale.store.name },
    same_number_other_franchise: Employee.find(6).store.city }
end

STEPS["F04"] = lambda do
  { stores: Store.preload(:employees).order(:franchise_id, :number).map { |s| [s.name, s.employees.map(&:name).sort] },
    sales: Store.preload(:sales).order(:franchise_id, :number).map { |s| [s.name, s.sales.map(&:amount).sort] },
    owner: Sale.preload(:store).order(:franchise_id, :id).map { |s| s.store.name } }
end

STEPS["F05"] = lambda do
  { cut: Store.eager_load(:sales).where(sales: { amount: 1000.. }).order(:franchise_id, :number).map { |s| [s.name, s.sales.map(&:amount).sort] },
    whole: Store.preload(:sales).where(franchise_id: 1, number: [1, 2]).order(:number).map { |s| [s.name, s.sales.map(&:amount).sort] },
    nested: Store.eager_load(sales: :items).where(items: { sku: "taco" }).order(:franchise_id, :number).map { |s| [s.name, s.sales.map { |x| x.items.map(&:qty).sum }.sort] } }
end

STEPS["F06"] = lambda do
  { managers: Store.joins(:employees).where(employees: { role: "manager" }).order(:franchise_id, :number).pluck(:name),
    nyc: Employee.joins(:store).where(stores: { city: "NYC" }).order(:id).pluck(:name),
    totals: Store.joins(:sales).group("stores.franchise_id", "stores.name").order("stores.franchise_id", "stores.name").sum("sales.amount").map { |(f, n), v| [f, n, v] },
    deep: Store.joins(sales: :items).where(items: { sku: "soda" }).distinct.order(:franchise_id, :number).pluck(:franchise_id, :number, :name).map(&:last),
    items_store: SaleItem.joins(sale: :store).where(stores: { city: "Denver" }).group("stores.name").order("stores.name").count.to_a,
    pay: Employee.joins(:store).where(stores: { franchise_id: 1 }).group("stores.name").order("stores.name").average(:salary).transform_values(&:to_i).to_a }
end

STEPS["F07"] = lambda do
  { no_employees: Store.where.missing(:employees).order(:franchise_id, :number).pluck(:name),
    with_sales: Store.where.associated(:sales).distinct.order(:franchise_id, :number).pluck(:franchise_id, :number, :name).map(&:last),
    no_sales: Store.where.missing(:sales).pluck(:name),
    left: Store.left_joins(:employees).group("stores.franchise_id", "stores.number").order("stores.franchise_id", "stores.number").count("employees.id").values,
    sale_without_items: Sale.where.missing(:items).count }
end

STEPS["F08"] = lambda do
  s = Store.find([1, 1])
  { skus: s.sale_items.order(:id).pluck(:sku), qty: s.sale_items.sum(:qty), count: s.sale_items.count,
    joined: Store.joins(:sale_items).distinct.order(:franchise_id, :number).pluck(:franchise_id, :number, :name).map(&:last),
    preload: Store.preload(:sale_items).order(:franchise_id, :number).map { |x| [x.name, x.sale_items.size] },
    taco: Store.joins(:sale_items).where(sale_items: { sku: "taco" }).group("stores.name").order("stores.name").sum("sale_items.qty").to_a,
    other: Store.find([2, 2]).sale_items.order(:id).pluck(:sku) }
end

STEPS["F09"] = lambda do
  Franchise.preload(stores: [:employees, { sales: :items }]).order(:id).map do |f|
    [f.name, f.stores.sort_by(&:number).map { |s| [s.name, s.employees.size, s.sales.sum { |x| x.items.size }] }]
  end.then { |r| { tree: r } }
end

def counts
  { stores: Store.count, employees: Employee.count, sales: Sale.count, sale_items: SaleItem.count, franchises: Franchise.count }
end

STEPS["F10"] = lambda do
  s = Store.create!(franchise_id: 2, number: 3, name: "Pier", city: "Miami")
  e = s.employees.create!(name: "Jo", role: "clerk", salary: 40)
  e2 = Employee.create!(franchise_id: 2, store_number: 3, name: "Kit", role: "cook", salary: 45)
  dup = begin; Store.create!(franchise_id: 1, number: 1, name: "Dup", city: "X"); "created"; rescue ActiveRecord::RecordNotUnique; "unique"; end
  t = s.reload
  { id: t.id, persisted: t.persisted?, count: t.employees_count, emps: t.employees.order(:id).pluck(:id, :name),
    e2_store: [e2.franchise_id, e2.store_number], stamps: t.created_at == t.updated_at, dup: dup, stores: Store.count }
end

STEPS["F11"] = lambda do
  Store.find([1, 2]).update!(city: "Cambridge")
  n = Store.where(franchise_id: 2).update_all(city: "Aurora")
  Store.find([2, 2]).update_columns(name: "Bazaar")
  k = Store.find([1, 3])
  k.update!(number: 7)
  { city: Store.find([1, 2]).city, n: n, denver: Store.where(franchise_id: 2).order(:number).pluck(:number, :city, :name),
    moved: Store.exists?(Store.primary_key => [[1, 7]]), old: Store.exists?(Store.primary_key => [[1, 3]]),
    k_id: k.reload.id }
end

STEPS["F17"] = lambda do
  before = counts
  Store.find([1, 1]).destroy
  mid = counts
  Employee.find(4).destroy
  { before: before, after_store: mid, harbor_count: Store.find([1, 2]).employees_count, after_employee: counts,
    left: Employee.order(:id).pluck(:name), orphans: SaleItem.where.missing(:sale).count }
end

STEPS["F18"] = lambda do
  before = counts
  Franchise.find(2).destroy
  { before: before, after: counts, stores: Store.order(:franchise_id, :number).pluck(:name), shifts: Shift.count }
end

STEPS["F12"] = lambda do
  seen = []
  Store.find_each(batch_size: 2) { |s| seen << s.name }
  sales = []
  Sale.find_each(batch_size: 3) { |s| sales << s.id }
  { first: Store.first.name, last: Store.last.name, first2: Store.first(2).map(&:name), last2: Store.last(2).map(&:name),
    sale_first: Sale.first.id, sale_last: Sale.last.id, each: seen, sales: sales,
    ordered_first: Store.order(:number).first.name }
end

STEPS["F13"] = lambda do
  pk = Store.primary_key
  { in: Store.where(pk => [[1, 1], [2, 2]]).order(:franchise_id, :number).pluck(:name),
    not_in: Store.where.not(pk => [[1, 1], [2, 2]]).order(:franchise_id, :number).pluck(:name),
    one: Store.where(pk => [[1, 7]]).pluck(:city),
    ids_f1: Store.where(franchise_id: 1).order(:number).ids, pluck: Store.order(:franchise_id, :number).pluck(:franchise_id, :number),
    sale_ids: Sale.where(franchise_id: 2).order(:id).ids,
    mixed: Store.where(city: "Denver").where(pk => [[2, 1], [1, 1]]).pluck(:name) }
end

STEPS["F14"] = lambda do
  { by_franchise: Sale.group(:franchise_id).order(:franchise_id).sum(:amount).to_a,
    items_by_store: Sale.joins(:items).group("sales.franchise_id", "sales.store_number").order("sales.franchise_id", "sales.store_number").sum("sale_items.qty").map { |(f, n), v| [f, n, v] },
    count: Sale.count, stores: Sale.distinct.count(:store_number), min_day: Sale.where(amount: 1000..).minimum(:day),
    max: Sale.maximum(:amount), cached: Store.sum(:employees_count), avg: Sale.where(franchise_id: 1).average(:amount).to_i,
    per_store_items: SaleItem.joins(:sale).group("sales.franchise_id", "sales.store_number").order("sales.franchise_id", "sales.store_number").count.map { |(f, n), v| [f, n, v] } }
end

STEPS["F15"] = lambda do
  e = Employee.find(1)
  e.update!(store: Store.find([1, 2]))
  sale = Sale.find([1, 5])
  sale.update!(store: Store.find([1, 2]))
  s2 = Store.find([1, 2])
  s2.sales << Sale.find([1, 1])
  s2.employees.destroy(Employee.find(5))
  mid = { a: Store.find([1, 1]).employees_count, b: Store.find([1, 2]).employees_count }
  { mid: mid, cols: [e.reload.franchise_id, e.store_number], sale: [sale.reload.franchise_id, sale.store_number],
    s2_sales: s2.sales.order(:id).pluck(:id), s2_emps: s2.employees.order(:id).pluck(:name),
    s1_sales: Store.find([1, 1]).sales.order(:id).pluck(:id), s1_emps: Store.find([1, 1]).employees.order(:id).pluck(:name),
    counts: Store.order(:franchise_id, :number).pluck(:employees_count) }
end

STEPS["F16"] = lambda do
  a = Store.insert_all([{ franchise_id: 3, number: 1, name: "X", city: "Y", created_at: NOW, updated_at: NOW }, { franchise_id: 3, number: 2, name: "X2", city: "Y2", created_at: NOW, updated_at: NOW }])
  b = Store.upsert_all([{ franchise_id: 3, number: 1, name: "Xnew", city: "Z", created_at: NOW, updated_at: NOW }, { franchise_id: 3, number: 3, name: "X3", city: "Q", created_at: NOW, updated_at: NOW }])
  c = Shift.insert_all([{ id: 50, franchise_id: 1, label: "split", hours: 3 }])
  sh = Shift.find(50)
  sh.update!(hours: 9)
  moved = Shift.where(franchise_id: 1).sum(:hours)
  sh.destroy
  { inserted: a.length, upserted: b.length, shifts: c.length,
    stores: Store.where(franchise_id: 3).order(:number).pluck(:number, :name, :city, :employees_count),
    hours: moved, left: Shift.where(franchise_id: 1).count, query_constraints: Shift.query_constraints_list }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
