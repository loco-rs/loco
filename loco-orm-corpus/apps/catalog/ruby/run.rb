# Catalog, ActiveRecord side (D1836). `ruby run.rb <db> [R01 ..]` prints one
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

class Department < ActiveRecord::Base
  has_many :products, dependent: :destroy
  has_many :media, class_name: "Media"
  has_many :books
  has_many :phones
  has_many :reviews, as: :reviewable, dependent: :destroy
  has_many :taggings, as: :taggable, dependent: :destroy
  has_many :tags, through: :taggings
end
class Product < ActiveRecord::Base
  self.inheritance_column = "kind"
  belongs_to :department, counter_cache: true, touch: true
  has_many :reviews, as: :reviewable, dependent: :destroy
  has_many :taggings, as: :taggable, dependent: :destroy
  has_many :tags, through: :taggings
end
class Media < Product; end
class Book < Media; end
class Film < Media; end
class Gadget < Product; end
class Phone < Gadget; end
class Review < ActiveRecord::Base
  belongs_to :reviewable, polymorphic: true, counter_cache: :reviews_count, touch: true
end
class Tag < ActiveRecord::Base
  has_many :taggings, dependent: :destroy
  has_many :products, through: :taggings, source: :taggable, source_type: "Product"
  has_many :departments, through: :taggings, source: :taggable, source_type: "Department"
end
class Tagging < ActiveRecord::Base
  belongs_to :tag
  belongs_to :taggable, polymorphic: true, counter_cache: :taggings_count
end

def hm(t) = t.utc.strftime("%H:%M")
def cls(r) = r.class.name
def counts
  { departments: Department.count, products: Product.count, reviews: Review.count, tags: Tag.count, taggings: Tagging.count }
end
def dept_state(id)
  d = Department.find(id)
  [d.products_count, d.reviews_count, d.taggings_count, hm(d.updated_at)]
end
def prod_state(id)
  p = Product.find(id)
  [p.reviews_count, p.taggings_count, hm(p.updated_at), p.department_id]
end

STEPS = {}

STEPS["C01"] = lambda do
  { product: Product.count, media: Media.count, book: Book.count, film: Film.count, gadget: Gadget.count, phone: Phone.count,
    kinds: Product.where.not(kind: nil).group(:kind).order(:kind).count.to_a, base: Product.where(kind: nil).order(:id).pluck(:name),
    media_names: Media.order(:id).pluck(:name), gadget_names: Gadget.order(:id).pluck(:name) }
end

STEPS["C02"] = lambda do
  { family: Product.order(:id).map { |p| cls(p) }, media: Media.order(:id).map { |p| cls(p) },
    find: [cls(Product.find(3)), cls(Media.find(3)), cls(Book.find(3)), cls(Phone.find(11)), cls(Gadget.find(11))],
    film_3: Film.find_by(id: 3)&.name, missing: (begin; Film.find(3); "found"; rescue ActiveRecord::RecordNotFound; "not_found"; end),
    gadget_media: (begin; Media.find(9); "found"; rescue ActiveRecord::RecordNotFound; "not_found"; end),
    first: [cls(Media.first), cls(Gadget.last), cls(Phone.first)], by_name: cls(Product.find_by(name: "Alien")),
    kinds: Product.order(:id).map(&:kind) }
end

STEPS["C03"] = lambda do
  { products: Department.find(1).products.count, media: Department.find(1).media.order(:id).pluck(:name),
    books: Department.find(1).books.order(:id).pluck(:name), phones1: Department.find(1).phones.pluck(:name),
    phones2: Department.find(2).phones.order(:id).pluck(:name),
    preload: Department.preload(:books).order(:id).map { |d| [d.name, d.books.map(&:name)] },
    joined: Department.joins(:books).distinct.order(:id).pluck(:id), counts: Department.left_joins(:phones).group("departments.id").order("departments.id").count("products.id").values,
    eager: Department.eager_load(:media).where(products: { stock: ..5 }).order(:id).map { |d| [d.name, d.media.map(&:name).sort] },
    classes: Department.preload(:media).find(1).media.sort_by(&:id).map { |m| cls(m) } }
end

STEPS["C04"] = lambda do
  { rows: Review.order(:id).map { |r| [r.reviewable_type, r.reviewable_id, cls(r.reviewable), r.reviewable.name] },
    preloaded: Review.preload(:reviewable).order(:id).map { |r| cls(r.reviewable) },
    of_products: Review.where(reviewable_type: "Product").count, of_departments: Review.where(reviewable_type: "Department").count,
    of_eleven: Review.where(reviewable: Product.find(11)).order(:id).pluck(:body),
    of_dept: Review.where(reviewable: Department.find(1)).pluck(:body),
    types: Review.order(:id).pluck(:reviewable_type).uniq }
end

STEPS["C05"] = lambda do
  { dune: Product.find(3).reviews.order(:id).pluck(:body), dune_as_book: Book.find(3).reviews.order(:id).pluck(:body),
    dept: Department.find(1).reviews.order(:id).pluck(:body),
    preload: Product.preload(:reviews).order(:id).map { |p| [p.name, p.reviews.size] },
    rating: Product.joins(:reviews).group("products.id", "products.name").order("products.id").sum("reviews.rating").map { |(i, n), v| [i, n, v] },
    missing: Product.where.missing(:reviews).order(:id).pluck(:name), associated: Product.where.associated(:reviews).distinct.count,
    media_reviews: Media.joins(:reviews).group("products.name").order("products.name").count.to_a,
    phones: Phone.preload(:reviews).order(:id).map { |p| [p.name, p.reviews.map(&:rating)] } }
end

STEPS["C06"] = lambda do
  { gadget_products: Tag.find(3).products.order(:id).pluck(:name), gadget_depts: Tag.find(3).departments.pluck(:name),
    classes: Tag.find(3).products.order(:id).map { |p| cls(p) },
    dune_tags: Product.find(3).tags.order(:name).pluck(:name),
    scifi: Product.joins(:tags).where(tags: { name: "scifi" }).order(:id).pluck(:name),
    preload: Product.preload(:tags).order(:id).map { |p| [p.name, p.tags.map(&:name).sort] },
    tag_preload: Tag.preload(:products, :departments).order(:id).map { |t| [t.name, t.products.size, t.departments.size] },
    per_tag: Tag.joins(:products).group("tags.name").order("tags.name").count.to_a,
    dept_tags: Department.find(1).tags.order(:name).pluck(:name),
    book_tags: Book.find(3).tags.order(:name).pluck(:name) }
end

STEPS["C07"] = lambda do
  { low_stock: Media.where(stock: ..5).order(:id).pluck(:name), cheapest: Book.minimum(:price), media_stock: Media.sum(:stock),
    gadget_avg: Gadget.average(:price).to_i, exists: [Phone.exists?(name: "Nokia"), Book.exists?(name: "Mixtape"), Media.exists?(name: "Mixtape")],
    ids: Media.order(:id).ids, kinds: Product.where.not(kind: nil).distinct.order(:kind).pluck(:kind),
    first: Book.order(:id).first.name, last: Media.order(:id).last.name, alien: Film.find_by(name: "Alien").price,
    not_book: Media.where.not(kind: "Book").order(:id).pluck(:name),
    either: Product.where(kind: "Book").or(Product.where(kind: "Phone")).order(:id).pluck(:name),
    in_dept: Phone.where(department_id: 2).where(stock: 1..).pluck(:name) }
end

STEPS["C08"] = lambda do
  before = [dept_state(3), counts]
  b = Book.create!(department_id: 3, name: "Fresh", price: 5, stock: 1)
  m = Media.create!(department_id: 3, name: "Zine", price: 2, stock: 9)
  base = Product.create!(department_id: 3, name: "Misc", price: 1, stock: 1)
  ph = Phone.create!(department_id: 3, name: "Flip", price: 99, stock: 2)
  { before: before, kinds: [b.kind, m.kind, base.kind, ph.kind], classes: Product.where(department_id: 3).order(:id).map { |p| cls(p) },
    dept3: dept_state(3), dept1: dept_state(1), ids: [b.id, m.id, base.id, ph.id] }
end

STEPS["C09"] = lambda do
  b = Book.find(3)
  as_film = b.becomes(Film)
  bang = Book.find(3).becomes!(Film)
  bang.save!
  { as_film: [cls(as_film), as_film.kind], bang: [cls(bang), bang.kind], now: [cls(Product.find(3)), Product.find(3).kind],
    film_count: Film.count, book_count: Book.count, film_has_it: Film.exists?(3),
    back: (Film.find(3).becomes!(Book).save!; [cls(Product.find(3)), Book.count]) }
end

STEPS["C10"] = lambda do
  before = [prod_state(6), dept_state(1)]
  r = Review.create!(reviewable: Product.find(6), rating: 4, body: "Rewatched")
  mid = [prod_state(6), dept_state(1), dept_state(2)]
  d = Review.create!(reviewable: Department.find(2), rating: 5, body: "Love it")
  after = [dept_state(2), dept_state(1)]
  r.destroy
  d.destroy
  { before: before, mid: mid, after: after, destroyed: [prod_state(6), dept_state(2)], types: [r.reviewable_type, d.reviewable_type], count: Review.count }
end

STEPS["C11"] = lambda do
  r = Review.find(5)
  r.update!(reviewable: Department.find(3))
  mid = [prod_state(11), dept_state(3)]
  r.update!(reviewable: Product.find(12))
  p = Product.find(8)
  p.update!(department_id: 3)
  { mid: mid, back: [prod_state(11), prod_state(12), dept_state(3)], moved: [dept_state(2), dept_state(3), prod_state(8)],
    review: [r.reload.reviewable_type, r.reviewable_id], count: Review.count }
end

STEPS["C12"] = lambda do
  tag = Tag.find(4)
  tag.products << Product.find(12)
  mid = [Tagging.where(tag_id: 4).order(:id).pluck(:taggable_type, :taggable_id), prod_state(12)]
  tag.products.delete(Product.find(8))
  tag.departments << Department.find(2)
  { mid: mid, products: tag.products.order(:id).pluck(:name), departments: tag.departments.order(:id).pluck(:name),
    p8: prod_state(8), d2: dept_state(2), taggings: Tagging.where(tag_id: 4).order(:id).pluck(:taggable_type, :taggable_id), total: Tagging.count }
end

STEPS["C13"] = lambda do
  p = Product.find(9)
  before = [prod_state(9), dept_state(2)]
  p.update!(price: 45)
  same = [prod_state(9), dept_state(2)]
  p.update!(price: 46)
  after = [prod_state(9), dept_state(2)]
  Department.find(1).touch
  Product.find(2).touch
  { before: before, same: same, after: after, dept1: dept_state(1), p2: prod_state(2), d1: dept_state(1) }
end

STEPS["C14"] = lambda do
  n = Media.where(stock: 0).update_all(stock: 1)
  m = Phone.where(stock: ..1).update_all("price = price + 1")
  d = Film.where(name: "Heat").delete_all
  { n: n, m: m, d: d, films: Film.count, stocks: Media.order(:id).pluck(:stock), prices: Phone.order(:id).pluck(:price), dept1: dept_state(1), counts: counts }
end

STEPS["C15"] = lambda do
  before = [dept_state(1), counts]
  Product.find(3).destroy
  { before: before, after: [dept_state(1), counts], reviews: Review.where(reviewable_type: "Product", reviewable_id: 3).count,
    taggings: Tagging.where(taggable_type: "Product", taggable_id: 3).count, tag1: Tag.find(1).products.order(:id).pluck(:name) }
end

STEPS["C16"] = lambda do
  e = Book.find(4)
  e.destroy
  gone = Media.exists?(4)
  ph = Phone.find(11)
  ph.destroy
  { gone: gone, dept: [dept_state(1), dept_state(2)], gadgets: Gadget.order(:id).pluck(:name), counts: counts,
    film_find: (begin; Film.find(5); "found"; rescue ActiveRecord::RecordNotFound; "not_found"; end) }
end

STEPS["C17"] = lambda do
  before = counts
  Department.find(2).destroy
  { before: before, after: counts, departments: Department.order(:id).pluck(:name), tag3: Tag.find(3).products.pluck(:name),
    products: Product.order(:id).pluck(:name) }
end

STEPS["C18"] = lambda do
  d = Department.find(1)
  Department.where(id: 1).update_all(products_count: 99)
  Department.reset_counters(1, :products)
  { d1: dept_state(1), products: Product.where(department_id: 1).count, cached: Department.order(:id).pluck(:products_count),
    reviews: Product.order(:id).pluck(:reviews_count), real: Product.order(:id).map { |p| p.reviews.count } }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
