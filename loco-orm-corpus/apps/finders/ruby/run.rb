# Finders corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Book < ActiveRecord::Base; end
class Shelf < ActiveRecord::Base; end

def label(e)
  case e
  when ActiveRecord::SoleRecordExceeded then "sole_record_exceeded"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}"
  end
end

def attempt
  v = yield
  { ok: v }
rescue ActiveRecord::ActiveRecordError => e
  { error: label(e), message: e.message }
end

def ids(rel) = rel.map(&:id)

STEPS = {}

STEPS["F01"] = lambda do
  { reordered: attempt { ids(Book.find([3, 1, 2])) }, duplicates: attempt { ids(Book.find([1, 1, 2])) },
    empty: attempt { ids(Book.find([])) }, single_array: attempt { ids(Book.find([4])) },
    missing_some: attempt { ids(Book.find([1, 99, 2])) }, missing_all: attempt { ids(Book.find([98, 99])) },
    splat: attempt { ids(Book.find(5, 4)) } }
end

STEPS["F02"] = lambda do
  { one: attempt { Book.find(2).id }, missing: attempt { Book.find(99) }, relation: attempt { Book.where(pages: 10..30).find(4).id },
    relation_miss: attempt { Book.where(pages: 10..30).find(1) } }
end

STEPS["F03"] = lambda do
  { find_by: attempt { Book.find_by!(title: "alpha").id }, find_by_miss: attempt { Book.find_by!(title: "none") },
    take: attempt { Book.where(title: "none").take! }, first: attempt { Shelf.first! }, last: attempt { Shelf.last! },
    first_where: attempt { Book.where(pages: 999).first! }, last_where: attempt { Book.where(pages: 999).last! },
    take_ok: attempt { Book.order(:id).take!.id }, first_ok: attempt { Book.first!.id }, last_ok: attempt { Book.last!.id } }
end

STEPS["F04"] = lambda do
  { sole: attempt { Book.where(title: "charlie").sole.id }, none: attempt { Book.where(title: "none").sole },
    many: attempt { Book.where(title: "alpha").sole }, find_sole_by: attempt { Book.find_sole_by(title: "delta").id },
    find_sole_by_none: attempt { Book.find_sole_by(title: "none") }, find_sole_by_many: attempt { Book.find_sole_by(title: "alpha") } }
end

STEPS["F05"] = lambda do
  { first2: ids(Book.first(2)), last2: ids(Book.last(2)), first_ordered: ids(Book.order(:title).first(2)),
    last_ordered: ids(Book.order(:pages).last(2)), last_title_pages: ids(Book.order(:title, :pages).last(3)),
    first0: ids(Book.first(0)), first_many: ids(Book.first(99)), last_many: ids(Book.last(99)),
    limited_first: ids(Book.limit(3).first(2)), limited_last: ids(Book.limit(3).last(2)),
    where_first: ids(Book.where("pages > 15").first(2)), where_last: ids(Book.where("pages > 15").last(2)) }
end

STEPS["F06"] = lambda do
  { limit_find: attempt { Book.limit(2).find(4).id }, limit_find_array: attempt { ids(Book.limit(2).find([1, 2, 3])) },
    limit_find_some: attempt { ids(Book.limit(5).find([1, 2])) }, offset_find: attempt { Book.offset(1).find(1).id },
    order_find: attempt { Book.order(pages: :desc).find(3).id } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
