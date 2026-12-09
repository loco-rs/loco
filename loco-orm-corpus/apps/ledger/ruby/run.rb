# Ledger, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [G01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

class Book < ActiveRecord::Base; end
class Account < ActiveRecord::Base
  self.locking_column = nil
end
class Period < ActiveRecord::Base; end
class Journal < ActiveRecord::Base; end
class Entry < ActiveRecord::Base; end
class Hold < ActiveRecord::Base; end
class BalanceSnapshot < ActiveRecord::Base
  self.primary_key = %i[account_id as_of]
end
class ExchangeRate < ActiveRecord::Base
  self.primary_key = %i[base quote as_of]
end

# Exact decimal string at `scale`, half away from zero (CONVENTIONS section 2).
def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def display(kind, v)
  %w[asset expense].include?(kind) ? v : -v
end

def book_id(slug)
  Book.find_by!(slug: slug).id
end

def accounts(book)
  Account.where(book_id: book).index_by(&:id)
end

# Posted entries of `book` with journal date in [from, to], in total order (date, journal, line).
def lines(book, from = nil, to = nil)
  accts = accounts(book)
  js = Journal.where(book_id: book, status: "posted")
  js = js.where("effective_date >= ?", from) if from
  js = js.where("effective_date <= ?", to) if to
  dates = js.pluck(:id, :effective_date).to_h
  Entry.where(journal_id: dates.keys).map do |e|
    { id: e.id, journal_id: e.journal_id, line_no: e.line_no, date: dates[e.journal_id],
      amount: e.amount, currency: e.currency, account: accts[e.account_id] }
  end.sort_by { |l| [l[:date], l[:journal_id], l[:line_no]] }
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

STEPS["G02"] = lambda do
  ls = lines(book_id("acme-us"), nil, "2026-02-28")
  accts = Hash.new { |h, k| h[k] = [0.to_d, 0.to_d] }
  totals = Hash.new { |h, k| h[k] = [0.to_d, 0.to_d] }
  ls.each do |l|
    dr, cr = l[:amount].positive? ? [l[:amount], 0.to_d] : [0.to_d, -l[:amount]]
    a = accts[[l[:account].code, l[:currency]]]
    a[0] += dr; a[1] += cr
    t = totals[l[:currency]]
    t[0] += dr; t[1] += cr
  end
  { accounts: accts.sort.map { |(code, cur), (d, c)| { code: code, currency: cur, debits: dec(d, 4), credits: dec(c, 4), net: dec(d - c, 4) } },
    totals: totals.sort.map { |cur, (d, c)| { currency: cur, debits: dec(d, 4), credits: dec(c, 4) } } }
end

STEPS["G03"] = lambda do
  ls = lines(book_id("acme-us"), nil, "2026-02-28").select { |l| l[:account].code == "1000" }
  feb = Date.new(2026, 2, 1)
  opening = ls.select { |l| l[:date] < feb }.sum(0.to_d) { |l| l[:amount] }
  running = opening
  rows = ls.select { |l| l[:date] >= feb }.map do |l|
    running += l[:amount]
    { effective_date: l[:date].to_s, journal_id: l[:journal_id], line_no: l[:line_no], amount: dec(l[:amount], 4), running: dec(running, 4) }
  end
  { opening: dec(opening, 4), lines: rows, closing: dec(running, 4) }
end

STEPS["G04"] = lambda do
  by = %w[asset equity liability].to_h { |k| [k, 0.to_d] }
  lines(book_id("acme-us"), nil, "2025-12-31").each do |l|
    k = l[:account].kind
    by[k] += display(k, l[:amount]) if by.key?(k)
  end
  by.map { |k, t| { kind: k, total: dec(t, 4) } }
end

STEPS["G05"] = lambda do
  by = {}
  lines(book_id("acme-us"), "2025-01-01", "2025-12-31").each do |l|
    k = l[:account].kind
    next unless %w[revenue expense].include?(k)
    e = (by[l[:account].code] ||= [k, 0.to_d])
    e[1] += display(k, l[:amount])
  end
  net = by.values.sum(0.to_d) { |k, v| k == "revenue" ? v : -v }
  { lines: by.sort.map { |c, (k, v)| { code: c, kind: k, amount: dec(v, 4) } }, net_income: dec(net, 4) }
end

STEPS["G06"] = lambda do
  book = book_id("acme-us")
  j = Journal.find_by!(book_id: book, external_ref: "anchor-j-fx")
  accts = accounts(book)
  { external_ref: j.external_ref, effective_date: j.effective_date.to_s, status: j.status, posted_at: ts(j.posted_at),
    entries: Entry.where(journal_id: j.id).order(:line_no).map { |e| { line_no: e.line_no, code: accts[e.account_id].code, currency: e.currency, amount: dec(e.amount, 4) } } }
end

STEPS["G07"] = lambda do
  sums = Hash.new { |h, k| h[k] = 0.to_d }
  Entry.all.each { |e| sums[[e.journal_id, e.currency]] += e.amount }
  sums.reject { |_, v| v.zero? }.keys.map(&:first).uniq.sort
end

def active_holds(account_id)
  Hold.where(account_id: account_id, status: "active").to_a
end

STEPS["G08"] = lambda do
  accts = accounts(book_id("acme-us")).values
  %w[W-ALICE W-BOB].map do |code|
    a = accts.find { |x| x.code == code }
    disp = display(a.kind, a.balance)
    holds = active_holds(a.id).sum(0.to_d, &:amount)
    { code: code, display: dec(disp, 4), holds: dec(holds, 4), available: dec(disp - holds, 4) }
  end
end

STEPS["G09"] = lambda do
  book = book_id("acme-us")
  asof = Date.new(2026, 2, 28)
  ls = lines(book, nil, "2026-02-28")
  accounts(book).values.select { |a| !a.is_header && a.currency != "USD" }.sort_by(&:code).map do |a|
    bal = ls.select { |l| l[:account].id == a.id }.sum(0.to_d) { |l| l[:amount] }
    disp = display(a.kind, bal)
    r = ExchangeRate.where(base: a.currency, quote: "USD").where("as_of <= ?", asof).order(as_of: :desc).first
    { code: a.code, currency: a.currency, display: dec(disp, 4), rate: dec(r.rate, 8), rate_as_of: r.as_of.to_s, usd: dec(disp * r.rate, 2) }
  end
end

STEPS["G10"] = lambda do
  by = Hash.new { |h, k| h[k] = 0.to_d }
  lines(book_id("acme-us"), "2025-01-01", "2025-12-31").each { |l| by[l[:journal_id]] += l[:amount] if l[:amount].positive? }
  by.sort_by { |id, t| [-t, id] }.first(10).map { |id, t| { id: id, total_debit: dec(t, 4) } }
end

STEPS["G11"] = lambda do
  Period.where(book_id: book_id("acme-us")).where("starts_on >= ? AND starts_on <= ?", "2026-01-01", "2026-12-31").order(:starts_on)
        .map { |p| { starts_on: p.starts_on.to_s, ends_on: p.ends_on.to_s, status: p.status } }
end

STEPS["G12"] = lambda do
  m = (1..12).to_h { |i| [format("2025-%02d", i), [[], 0.to_d]] }
  lines(book_id("acme-us"), "2025-01-01", "2025-12-31").each do |l|
    e = m[l[:date].strftime("%Y-%m")]
    e[0] << l[:journal_id]
    e[1] += l[:amount] if l[:amount].positive?
  end
  m.sort.map { |k, (j, d)| { month: k, journals: j.uniq.size, debits: dec(d, 4) } }
end

STEPS["G13"] = lambda do
  book = book_id("acme-us")
  accts = accounts(book)
  ls = lines(book)
  BalanceSnapshot.all.to_a.select { |s| accts[s.account_id] }.sort_by { |s| [accts[s.account_id].code, s.as_of] }.filter_map do |s|
    live = ls.select { |l| l[:account].id == s.account_id && l[:date] <= s.as_of }.sum(0.to_d) { |l| l[:amount] }
    { code: accts[s.account_id].code, as_of: s.as_of.to_s } if live != s.balance
  end
end

STEPS["G14"] = lambda do
  ls = lines(book_id("acme-us")).select { |l| l[:account].code == "W-ALICE" }.sort_by { |l| [l[:date], l[:id]] }.reverse
  p2 = ls.drop(50).first(50)
  keyset = p2.empty? ? [] : ls.select { |l| ([l[:date], l[:id]] <=> [p2.last[:date], p2.last[:id]]) < 0 }.first(50)
  offset = ls.drop(100).first(50)
  { rows: keyset.map { |l| { id: l[:id], effective_date: l[:date].to_s, amount: dec(l[:amount], 4) } },
    equal: keyset.map { |l| l[:id] } == offset.map { |l| l[:id] } }
end

STEPS["G15"] = lambda do
  a = accounts(book_id("acme-us")).values.find { |x| x.code == "W-ALICE" }
  active_holds(a.id).sort_by { |h| [h.expires_at, h.reference] }
                    .map { |h| { reference: h.reference, amount: dec(h.amount, 4), expires_at: ts(h.expires_at) } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
