# Ledger, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [G01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require_relative "../../stats"
require "json"
require "bigdecimal"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Book < ActiveRecord::Base; end
class Account < ActiveRecord::Base
end
class Period < ActiveRecord::Base; end
class Journal < ActiveRecord::Base; end
class Entry < ActiveRecord::Base; end
class Hold < ActiveRecord::Base; end
class Currency < ActiveRecord::Base
  self.primary_key = :code
end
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

class ValidationError < StandardError; end

# Posting rule (SPEC section 6), the caller's transaction. legs = [[code, BigDecimal]].
# Returns [journal_id, created].
def post(book, ext_ref, date, desc, legs, reverses: nil)
  if ext_ref && (j = Journal.find_by(book_id: book, external_ref: ext_ref))
    return [j.id, false]
  end
  accts = accounts(book).values.index_by(&:code)
  acc = legs.map { |code, _| accts.fetch(code) }.uniq
  per = Hash.new(BigDecimal("0"))
  legs.each { |code, amt| per[accts[code].currency] += amt }
  raise ValidationError, "unbalanced" if per.values.any? { |v| !v.zero? }
  period = Period.where(book_id: book).where("starts_on <= ? AND ends_on >= ?", date, date).first
  raise ValidationError, "period_closed" if period.nil? || period.status == "closed"
  acc.each do |a|
    raise ValidationError, "account_closed" if a.closed_at
    raise ValidationError, "header_account" if a.is_header
  end
  legs.each do |code, amt|
    minor = Currency.find_by(code: accts[code].currency)&.minor_units || 2
    frac = (amt.to_s("F").split(".")[1] || "").sub(/0+\z/, "").length
    raise ValidationError, "precision" if frac > minor
  end
  delta = Hash.new(BigDecimal("0"))
  count = Hash.new(0)
  legs.each { |code, amt| delta[accts[code].id] += amt; count[accts[code].id] += 1 }
  acc.sort_by(&:id).each do |a|
    next if a.allow_negative && a.overdraft_group.nil?
    new_display = display(a.kind, a.balance + delta[a.id])
    if !a.allow_negative && new_display - active_holds(a.id).sum(&:amount) < 0
      raise ValidationError, "insufficient_funds"
    end
    if a.overdraft_group
      total = Account.where(book_id: book, overdraft_group: a.overdraft_group)
                     .sum { |m| display(m.kind, m.balance + delta[m.id]) }
      raise ValidationError, "insufficient_funds" if total < 0
    end
  end
  j = Journal.create!(book_id: book, period_id: period.id, external_ref: ext_ref, description: desc,
                      effective_date: date, status: "posted", posted_at: NOW, reverses_id: reverses)
  legs.each_with_index do |(code, amt), i|
    Entry.create!(journal_id: j.id, line_no: i + 1, account_id: accts[code].id, amount: amt,
                  currency: accts[code].currency)
  end
  acc.each do |a|
    a.update!(balance: a.balance + delta[a.id], entries_count: a.entries_count + count[a.id])
  end
  [j.id, true]
end

def post_tx(book, ext_ref, date, legs)
  ActiveRecord::Base.transaction { post(book, ext_ref, date, "step", legs) }
rescue ValidationError => e
  { error: "validation:#{e.message}" }
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

def balances(book, codes, counts)
  by = accounts(book).values.index_by(&:code)
  codes.map do |c|
    h = { code: c, balance: dec(by[c].balance, 4) }
    h[:entries_count] = by[c].entries_count if counts
    h
  end
end

def d(s) = BigDecimal(s)

STEPS["G16"] = lambda do
  book = book_id("acme-us")
  r = post_tx(book, "step-g16", "2026-03-01", [["1000", d("125.5000")], ["4000", d("-125.5000")]])
  return r if r.is_a?(Hash)
  j = Journal.find(r[0])
  { status: j.status, posted_at: ts(j.posted_at), balances: balances(book, %w[1000 4000], true) }
end

STEPS["G17"] = lambda do
  post_tx(book_id("acme-us"), "step-g17", "2026-03-01", [["1000", d("100.00")], ["4000", d("-99.99")]]).then { |r| r.is_a?(Hash) ? r : "posted" }
end

STEPS["G18"] = lambda do
  post_tx(book_id("acme-us"), "step-g18", "2025-12-15", [["1000", d("10.00")], ["4000", d("-10.00")]]).then { |r| r.is_a?(Hash) ? r : "posted" }
end

STEPS["G19"] = lambda do
  r = post_tx(book_id("acme-us"), "anchor-j-1", "2026-03-01", [["1000", d("7.00")], ["4000", d("-7.00")]])
  r.is_a?(Hash) ? r : { created: r[1], journal_id: r[0] }
end

STEPS["G20"] = lambda do
  book = book_id("acme-us")
  r = post_tx(book, "step-g20", "2026-03-01",
              [["1200", d("50.0000")], ["2901", d("-50.0000")], ["2900", d("54.1200")], ["1000", d("-54.1200")]])
  return r if r.is_a?(Hash)
  { entries: Entry.where(journal_id: r[0]).count, balances: balances(book, %w[1000 1200 2900 2901], false) }
end

STEPS["G21"] = lambda do
  book = book_id("acme-jp")
  a = post_tx(book, nil, "2026-03-01", [["1000", d("1500")], ["4000", d("-1500")]])
  return a if a.is_a?(Hash)
  bal = balances(book, %w[1000], false)
  b = post_tx(book, nil, "2026-03-01", [["1000", d("10.5")], ["4000", d("-10.5")]])
  { a: { balance_1000: bal[0][:balance] }, b: b.is_a?(Hash) ? b : "posted" }
end

STEPS["G22"] = lambda do
  book = book_id("acme-us")
  total = d("100.00")
  codes = %w[5100 5101 5102]
  share = (total / 3).round(2, :down)
  rest = total - share * 3
  amounts = codes.map { rest > 0 ? (rest -= d("0.01"); share + d("0.01")) : share }
  r = post_tx(book, "step-g22", "2026-03-01", [["1000", -total]] + codes.zip(amounts))
  return r if r.is_a?(Hash)
  { allocations: codes.zip(amounts).map { |c, a| { code: c, amount: dec(a, 2) } }, credit_1000: dec(total, 2) }
end

def reverse(book, reference)
  accts = accounts(book)
  orig = Journal.find_by!(book_id: book, external_ref: reference)
  legs = Entry.where(journal_id: orig.id).order(:line_no).map { |e| [accts[e.account_id].code, -e.amount] }
  ActiveRecord::Base.transaction do
    [post(book, "rev:#{reference}", "2026-03-01", "reversal", legs, reverses: orig.id)[0], nil]
  end
rescue ValidationError => e
  { error: "validation:#{e.message}" }
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

STEPS["G23"] = lambda do
  book = book_id("acme-us")
  r = reverse(book, "anchor-j-2")
  return r if r.is_a?(Hash)
  accts = accounts(book)
  { reverses_ref: "anchor-j-2",
    entries: Entry.where(journal_id: r[0]).order(:line_no).map { |e| { line_no: e.line_no, code: accts[e.account_id].code, amount: dec(e.amount, 4) } },
    balances: balances(book, %w[1000 5000], false) }
end

STEPS["G24"] = lambda do
  r = reverse(book_id("acme-us"), "anchor-j-3")
  r.is_a?(Hash) ? r : "reversed"
end

def close_period(book, starts)
  ActiveRecord::Base.transaction do
    period = Period.find_by!(book_id: book, starts_on: starts)
    if Journal.where(period_id: period.id, status: "pending").exists?
      raise ValidationError, "pending_journals"
    end
    accts = accounts(book)
    ls = lines(book, nil, period.ends_on).reject { |l| l[:account].is_header }
    ls.group_by { |l| l[:account].id }.each do |aid, es|
      BalanceSnapshot.create!(account_id: aid, as_of: period.ends_on, balance: es.sum(0.to_d) { |l| l[:amount] },
                              entries_count: es.size)
    end
    period.update!(status: "closed", closed_at: NOW)
    ls.map { |l| l[:account].id }.uniq.size
  end
rescue ValidationError => e
  { error: "validation:#{e.message}" }
end

STEPS["G25"] = lambda do
  book = book_id("acme-us")
  jan = close_period(book, "2026-01-01")
  jan = { snapshots: jan, status: "closed" } unless jan.is_a?(Hash)
  feb = close_period(book, "2026-02-01")
  { jan: jan, feb: feb.is_a?(Hash) ? feb : "closed" }
end

def place_hold(book, code, reference, amount)
  ActiveRecord::Base.transaction do
    a = Account.where(book_id: book, code: code).lock.first
    avail = display(a.kind, a.balance) - active_holds(a.id).sum(0.to_d, &:amount)
    raise ValidationError, "insufficient_funds" if avail < amount
    Hold.create!(reference: reference, account_id: a.id, amount: amount, status: "active",
                 expires_at: NOW + 7 * 86_400)
    { status: "active", available_after: dec(avail - amount, 4) }
  end
rescue ValidationError => e
  { error: "validation:#{e.message}" }
end

STEPS["G26"] = -> { place_hold(book_id("acme-us"), "W-BOB", "step-g26", d("50.0000")) }
STEPS["G27"] = -> { place_hold(book_id("acme-us"), "W-ALICE", "step-g27", d("800.0000")) }

STEPS["G28"] = lambda do
  book = book_id("acme-us")
  begin
    ActiveRecord::Base.transaction do
      hold = Hold.find_by!(reference: "H-1")
      jid, = post(book, "capture:H-1", "2026-03-01", "capture", [["W-ALICE", d("200.0000")], ["4100", d("-200.0000")]])
      hold.update!(status: "captured", journal_id: jid)
    end
  rescue ValidationError => e
    return { error: "validation:#{e.message}" }
  end
  a = accounts(book).values.find { |x| x.code == "W-ALICE" }
  disp = display(a.kind, a.balance)
  { hold_status: Hold.find_by!(reference: "H-1").status, display: dec(disp, 4),
    available: dec(disp - active_holds(a.id).sum(0.to_d, &:amount), 4) }
end

STEPS["G29"] = lambda do
  due = Hold.where(status: "active").where("expires_at <= ?", NOW)
  refs = due.pluck(:reference).sort
  n = due.update_all(status: "expired")
  { expired: n, references: refs }
end

STEPS["G30"] = lambda do
  book = book_id("acme-us")
  copies = [Account.find_by!(book_id: book, code: "5100"), Account.find_by!(book_id: book, code: "5100")]
  copies.map do |copy|
    outcome = begin
      copy.update!(name: "Cost centre A (North)")
      "updated"
    rescue ActiveRecord::StaleObjectError
      { error: "stale" }
    end
    { outcome: outcome, name: Account.find_by!(book_id: book, code: "5100").name }
  end
end

STEPS["G31"] = lambda do
  book = book_id("acme-us")
  accepted = []
  rejected = []
  ActiveRecord::Base.transaction do
    period = Period.where(book_id: book).where("starts_on <= ? AND ends_on >= ?", "2026-03-01", "2026-03-01").first
    (1..20).each do |i|
      ext = i == 12 ? "anchor-j-1" : "imp-#{i}"
      debit = BigDecimal("#{i}.00")
      credit = [4, 9, 16].include?(i) ? debit - BigDecimal("0.01") : debit
      begin
        ActiveRecord::Base.transaction(requires_new: true) do
          cash = Account.find_by!(book_id: book, code: "1000")
          rev = Account.find_by!(book_id: book, code: "4000")
          j = Journal.create!(book_id: book, period_id: period.id, external_ref: ext, description: "import",
                              effective_date: "2026-03-01", status: "posted", posted_at: NOW)
          Entry.create!(journal_id: j.id, line_no: 1, account_id: cash.id, amount: debit, currency: cash.currency)
          Entry.create!(journal_id: j.id, line_no: 2, account_id: rev.id, amount: -credit, currency: rev.currency)
          sums = Entry.where(journal_id: j.id).group(:currency).sum(:amount)
          raise ValidationError, "unbalanced" if sums.values.any? { |v| !v.zero? }
          cash.update!(balance: cash.balance + debit, entries_count: cash.entries_count + 1)
          rev.update!(balance: rev.balance - credit, entries_count: rev.entries_count + 1)
        end
        accepted << ext
      rescue ValidationError => e
        rejected << { ref: ext, error: "validation:#{e.message}" }
      rescue ActiveRecord::RecordNotUnique
        rejected << { ref: ext, error: "unique_violation" }
      end
    end
  end
  { accepted: accepted, rejected: rejected }
end

STEPS["G32"] = lambda do
  book = book_id("acme-us")
  conn = ActiveRecord::Base.connection
  conn.begin_transaction(joinable: false)
  begin
    sp = %w[s1 s2 s3 s4 s5]
    (1..5).each do |n|
      conn.create_savepoint(sp[n - 1])
      post(book, "nest-#{n}", "2026-03-01", "nest",
           [["9000", BigDecimal("#{n}.0000")], ["3000", -BigDecimal("#{n}.0000")]])
    end
    j5 = Journal.find_by!(book_id: book, external_ref: "nest-5")
    begin
      Entry.create!(journal_id: j5.id, line_no: 3, account_id: -1, amount: 1, currency: "USD")
      raise "expected foreign key violation"
    rescue ActiveRecord::InvalidForeignKey
      nil
    end
    conn.rollback_to_savepoint("s5")
    conn.release_savepoint("s5")
    conn.rollback_to_savepoint("s4")
    conn.release_savepoint("s4")
    %w[s3 s2 s1].each { |s| conn.release_savepoint(s) }
    conn.commit_transaction
  rescue StandardError
    conn.rollback_transaction
    raise
  end
  refs = Journal.where(book_id: book).where("external_ref LIKE 'nest-%'").pluck(:external_ref).sort
  { refs: refs, suspense_balance: dec(Account.find_by!(book_id: book, code: "9000").balance, 4) }
end

STEPS["G33"] = lambda do
  book = book_id("acme-us")
  before = Account.find_by!(book_id: book, code: "1000").balance
  begin
    ActiveRecord::Base.transaction do
      (1..3).each do |n|
        post(book, "rb-#{n}", "2026-03-01", "rollback", [["1000", d("1.00")], ["4000", d("-1.00")]])
      end
      raise ValidationError, "application_error"
    end
  rescue ValidationError
    nil
  end
  { journals: Journal.where(book_id: book).where("external_ref LIKE 'rb-%'").count,
    cash_balance_unchanged: before == Account.find_by!(book_id: book, code: "1000").balance }
end

STEPS["G34"] = lambda do
  book = book_id("acme-us")
  a5000 = Account.find_by!(book_id: book, code: "5000")
  a1000 = Account.find_by!(book_id: book, code: "1000")
  before5, before1 = a5000.balance, a1000.balance
  journals = entries = 0
  ActiveRecord::Base.transaction do
    period = Period.where(book_id: book).where("starts_on <= ? AND ends_on >= ?", "2026-03-01", "2026-03-01").first
    (1..5000).each_slice(1000) do |chunk|
      journals += Journal.insert_all!(chunk.map do |i|
        { book_id: book, period_id: period.id, external_ref: "bf-#{i}", description: "backfill",
          effective_date: "2026-03-01", status: "posted", posted_at: NOW, reverses_id: nil, created_at: NOW }
      end).length
    end
    ids = Journal.where(book_id: book).where("external_ref LIKE 'bf-%'").pluck(:external_ref, :id).to_h
    delta = BigDecimal("0")
    (1..5000).each_slice(500) do |chunk|
      rows = chunk.flat_map do |i|
        amt = BigDecimal("#{i % 97}.25")
        delta += amt
        [{ journal_id: ids["bf-#{i}"], line_no: 1, account_id: a5000.id, amount: amt, currency: "USD" },
         { journal_id: ids["bf-#{i}"], line_no: 2, account_id: a1000.id, amount: -amt, currency: "USD" }]
      end
      entries += Entry.insert_all!(rows).length
    end
    Account.where(id: a5000.id).update_all(["balance = balance + ?, entries_count = entries_count + 5000", delta])
    Account.where(id: a1000.id).update_all(["balance = balance - ?, entries_count = entries_count + 5000", delta])
  end
  { journals: journals, entries: entries,
    delta_5000: dec(Account.find(a5000.id).balance - before5, 4),
    delta_1000: dec(Account.find(a1000.id).balance - before1, 4) }
end

STEPS["G35"] = lambda do
  book = book_id("acme-us")
  sums = Hash.new { |h, k| h[k] = [BigDecimal("0"), 0] }
  lines(book).each { |l| s = sums[l[:account].id]; s[0] += l[:amount]; s[1] += 1 }
  changed = 0
  ActiveRecord::Base.transaction do
    accounts(book).each_value do |a|
      balance, n = sums.key?(a.id) ? sums[a.id] : [BigDecimal("0"), 0]
      next if a.balance == balance && a.entries_count == n
      a.update!(balance: balance, entries_count: n)
      changed += 1
    end
  end
  { changed: changed }
end

STEPS["G36"] = lambda do
  book = book_id("acme-us")
  %w[X-MIN X-MAX].each do |code|
    Account.create!(book_id: book, code: code, name: code, kind: "asset", currency: "USD", parent_id: nil,
                    is_header: false, allow_negative: false, overdraft_group: nil, balance: 0, entries_count: 0,
                    closed_at: nil)
  end
  post_in_tx = lambda do |legs|
    ActiveRecord::Base.transaction { post(book, nil, "2026-03-01", "extremes", legs) }
  end
  small = begin
    post_in_tx.call([["X-MIN", d("0.0001")], ["X-MAX", d("-0.0001")]])
    "posted"
  rescue ValidationError => e
    { error: "validation:#{e.message}" }
  end
  # SQLite keeps 15 digits of a decimal, and the balance it is added to has four after the point.
  big = d(IS_PG ? "9999999999999999.99" : "99999999999.99")
  post_in_tx.call([["X-MAX", big], ["9000", -big]])
  { small: small, max_balance: dec(Account.find_by!(book_id: book, code: "X-MAX").balance, 4) }
end

# --- G37-G43: concurrency and fault steps (PG-only ones are skipped on SQLite, see GAPS_concurrency.md)
PG_ONLY = %w[G37 G38 G39 G42 G43 G44 G45 G46].freeze

class Gate
  def initialize(n) = (@n = n; @count = 0; @m = Mutex.new; @cv = ConditionVariable.new)

  def wait
    @m.synchronize do
      @count += 1
      if @count >= @n then @cv.broadcast else @cv.wait(@m) while @count < @n end
    end
  end
end

# n threads released together, each on its own connection; returns the block results in order.
def race(n)
  gate = Gate.new(n)
  threads = (0...n).map do |k|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do |c|
        c.raw_connection.busy_handler { |i| sleep 0.002; i < 5000 } unless IS_PG
        gate.wait
        yield k
      end
    end
  end
  threads.map(&:value)
end

RETRYABLE = [ActiveRecord::SerializationFailure, ActiveRecord::Deadlocked,
             ActiveRecord::StaleObjectError].freeze

def with_retry(times)
  attempt = 0
  begin
    yield attempt
  rescue *RETRYABLE
    attempt += 1
    raise if attempt > times
    sleep rand(1..20) / 1000.0
    retry
  end
end

def display_balance(book, code)
  a = Account.find_by!(book_id: book, code: code)
  dec(display(a.kind, a.balance), 4)
end

STEPS["G37"] = lambda do
  book = book_id("acme-us")
  outs = race(16) do |_|
    (0...5).map do
      with_retry(50) do
        ActiveRecord::Base.transaction(isolation: :serializable) do
          post(book, nil, "2026-03-01", "G37", [["W-BOB", d("10.00")], ["W-CAROL", d("-10.00")]])
        end
        "ok"
      end
    rescue ValidationError => e
      raise unless e.message == "insufficient_funds"
      "rejected"
    end
  end.flatten
  { succeeded: outs.count("ok"), rejected: outs.count("rejected"),
    bob: display_balance(book, "W-BOB"), carol: display_balance(book, "W-CAROL") }
end

STEPS["G38"] = lambda do
  book = book_id("acme-us")
  gate = Gate.new(2)
  outs = race(2) do |k|
    mine = k.zero? ? "W-JOINT-A" : "W-JOINT-B"
    first = true
    begin
      with_retry(50) do
        ActiveRecord::Base.transaction(isolation: :serializable) do
          members = Account.where(book_id: book).where("code LIKE 'W-JOINT-%'").to_a
          sum = members.sum { |a| display(a.kind, a.balance) }
          if first
            first = false
            gate.wait
          end
          raise ValidationError, "insufficient_funds" if sum - d("150.00") < 0
          post(book, nil, "2026-03-01", "G38", [[mine, d("150.00")], ["1000", d("-150.00")]])
        end
        "ok"
      end
    rescue ValidationError => e
      raise unless e.message == "insufficient_funds"
      "rejected"
    end
  end.sort
  group = Account.where(book_id: book).where("code LIKE 'W-JOINT-%'").sum { |a| display(a.kind, a.balance) }
  { outcomes: outs, group_sum: dec(group, 4) }
end

STEPS["G39"] = lambda do
  book = book_id("acme-us")
  gate = Gate.new(2)
  race(2) do |k|
    src, dst = k.zero? ? %w[W-ALICE W-CAROL] : %w[W-CAROL W-ALICE]
    first = true
    with_retry(5) do
      ActiveRecord::Base.transaction do
        Account.where(book_id: book, code: src).lock.first!
        if first
          first = false
          gate.wait
        end
        Account.where(book_id: book, code: dst).lock.first!
        post(book, nil, "2026-03-01", "G39", [[src, d("5.00")], [dst, d("-5.00")]])
      end
    end
  end
  { alice: display_balance(book, "W-ALICE"), carol: display_balance(book, "W-CAROL") }
end

STEPS["G40"] = lambda do
  book = book_id("acme-us")
  outs = race(8) do |_|
    r = nil
    4.times do
      r = begin
        _, created = ActiveRecord::Base.transaction do
          post(book, "race-1", "2026-03-01", "G40", [["1000", d("10.00")], ["4000", d("-10.00")]])
        end
        created ? "created" : "existing"
      rescue ActiveRecord::RecordNotUnique
        nil
      end
      break if r
    end
    raise "race-1 never settled" unless r
    r
  end.sort
  { outcomes: outs, journals: Journal.where(book_id: book, external_ref: "race-1").count,
    cash_balance: dec(Account.find_by!(book_id: book, code: "1000").balance, 4) }
end

STEPS["G41"] = lambda do
  book = book_id("acme-us")
  outs = race(8) do |k|
    ActiveRecord::Base.transaction do
      a = Account.where(book_id: book, code: "W-BOB").lock.first!
      avail = display(a.kind, a.balance) - active_holds(a.id).sum(0.to_d, &:amount)
      raise ValidationError, "insufficient_funds" if avail < d("150.0000")
      Hold.create!(reference: "race-#{k}", account_id: a.id, amount: d("150.0000"), status: "active",
                   expires_at: NOW + 7 * 86_400)
    end
    "ok"
  rescue ValidationError => e
    raise unless e.message == "insufficient_funds"
    "rejected"
  end
  bob = Account.find_by!(book_id: book, code: "W-BOB")
  { succeeded: outs.count("ok"), rejected: outs.count("rejected"),
    active_total: dec(active_holds(bob.id).sum(0.to_d, &:amount), 4) }
end

# A tiny TCP proxy. With cut_on_commit it closes both sides when a client chunk contains
# "COMMIT" (not forwarded). Returns [server, port, close_all].
def cut_proxy(target_url, cut_on_commit: true)
  require "socket"
  require "uri"
  u = URI.parse(target_url)
  server = TCPServer.new("127.0.0.1", 0)
  socks = []
  lock = Mutex.new
  close_all = lambda do
    lock.synchronize { socks.each { |s| s.close rescue nil }; socks.clear }
  end
  Thread.new do
    loop do
      client = server.accept
      Thread.new do
        up = TCPSocket.new(u.host || "127.0.0.1", u.port || 5432)
        lock.synchronize { socks << client << up }
        pump = lambda do |from, to, cut|
          loop do
            data = from.readpartial(16_384)
            if cut && cut_on_commit && data.include?("COMMIT")
              client.close rescue nil
              up.close rescue nil
              break
            end
            to.write(data)
          end
        rescue StandardError
          client.close rescue nil
          up.close rescue nil
        end
        Thread.new { pump.call(up, client, false) }
        pump.call(client, up, true)
      rescue StandardError
        client.close rescue nil
      end
    end
  end
  [server, server.addr[1], close_all]
end

STEPS["G42"] = lambda do
  book = book_id("acme-us")
  by = ->(code) { Account.find_by!(book_id: book, code: code).balance }
  before = [by.("1000"), by.("4000")]
  server, port, = cut_proxy(path)
  via = path.sub(%r{@[^/]+/}, "@127.0.0.1:#{port}/") + "?sslmode=disable"
  ActiveRecord::Base.establish_connection(url: via, pool: 1)
  error =
    begin
      ActiveRecord::Base.transaction do
        post(book, "cut-1", "2026-03-01", "G42", [["1000", d("1.00")], ["4000", d("-1.00")]])
      end
      nil
    rescue ActiveRecord::ConnectionFailed, ActiveRecord::ConnectionNotEstablished,
           ActiveRecord::StatementInvalid => e
      warn "G42 #{e.class}: #{e.message[0, 120]}" if ENV["LEDGER_DEBUG"]
      "connection_lost"
    end
  ActiveRecord::Base.connection_handler.clear_all_connections!
  ar_connect(path)
  server.close
  journals = Journal.where(book_id: book, external_ref: "cut-1").to_a
  after = [by.("1000"), by.("4000")]
  all_or_nothing =
    case journals.size
    when 0 then after == before
    when 1
      Entry.where(journal_id: journals[0].id).count == 2 &&
        after[0] == before[0] + d("1.00") && after[1] == before[1] - d("1.00")
    else false
    end
  { error: error, all_or_nothing: all_or_nothing }
end

STEPS["G43"] = lambda do
  book = book_id("acme-us")
  report =
    begin
      ActiveRecord::Base.transaction do
        ActiveRecord::Base.connection.execute("SET LOCAL statement_timeout = 1")
        n = Entry.joins("INNER JOIN journals ON journals.id = entries.journal_id " \
                        "INNER JOIN accounts ON accounts.id = entries.account_id " \
                        "INNER JOIN entries e2 ON e2.account_id = entries.account_id")
                 .where(journals: { book_id: book, status: "posted" }).count
        { rows: n }
      end
    rescue ActiveRecord::QueryCanceled
      { error: "statement_timeout" }
    end
  { report: report, after: Journal.count }
end


# --- G44-G46: KPI15 faults, the ledger must balance with no partial posting (D1353)
def ledger_check
  per_journal = Entry.group(:journal_id).sum(:amount)
  counts = Entry.group(:journal_id).count
  # the cached balance ignores a pending journal (inv04)
  per_account = Entry.joins("JOIN journals ON journals.id = entries.journal_id").where(journals: { status: "posted" }).group(:account_id).sum(:amount)
  journals = Journal.pluck(:id)
  { unbalanced: per_journal.values.count { |v| !v.zero? },
    partial: counts.values.count { |n| n < 2 },
    orphan_entries: per_journal.keys.count { |k| !journals.include?(k) },
    empty_journals: journals.count { |j| !per_journal.key?(j) },
    balance_mismatch: Account.all.count { |a| a.balance != (per_account[a.id] || BigDecimal("0")) } }
end

def reconnect(path)
  ActiveRecord::Base.connection_handler.clear_all_connections!
  ar_connect(path)
end

STEPS["G44"] = lambda do
  book = book_id("acme-us")
  alice = Account.find_by!(book_id: book, code: "W-ALICE")
  carol = Account.find_by!(book_id: book, code: "W-CAROL")
  period = Period.where(book_id: book).where("starts_on <= ? AND ends_on >= ?", "2026-03-01", "2026-03-01").first
  server, port, close_all = cut_proxy(path, cut_on_commit: false)
  ActiveRecord::Base.establish_connection(url: path.sub(%r{@[^/]+/}, "@127.0.0.1:#{port}/") + "?sslmode=disable", pool: 1)
  error =
    begin
      ActiveRecord::Base.transaction do
        j = Journal.create!(book_id: book, period_id: period.id, external_ref: "kill-1", description: "G44",
                            effective_date: "2026-03-01", status: "posted", posted_at: NOW)
        Entry.create!(journal_id: j.id, line_no: 1, account_id: alice.id, amount: d("5.00"), currency: "USD")
        close_all.call
        Entry.create!(journal_id: j.id, line_no: 2, account_id: carol.id, amount: d("-5.00"), currency: "USD")
      end
      nil
    rescue ActiveRecord::ConnectionFailed, ActiveRecord::ConnectionNotEstablished, ActiveRecord::StatementInvalid => e
      warn "G44 #{e.class}: #{e.message[0, 120]}" if ENV["LEDGER_DEBUG"]
      "connection_lost"
    end
  reconnect(path)
  server.close
  { error: error, journals: Journal.where(book_id: book, external_ref: "kill-1").count, ledger: ledger_check }
end

STEPS["G45"] = lambda do
  book = book_id("acme-us")
  c = ActiveRecord::Base.connection
  c.execute("CREATE FUNCTION ledger_balanced() RETURNS trigger AS $$ BEGIN " \
            "IF (SELECT sum(amount) FROM entries WHERE journal_id = NEW.journal_id) <> 0 THEN " \
            "RAISE EXCEPTION 'journal does not balance' USING ERRCODE = 'check_violation'; END IF; " \
            "RETURN NULL; END $$ LANGUAGE plpgsql")
  c.execute("CREATE CONSTRAINT TRIGGER ledger_balanced AFTER INSERT ON entries DEFERRABLE " \
            "INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION ledger_balanced()")
  alice = Account.find_by!(book_id: book, code: "W-ALICE")
  carol = Account.find_by!(book_id: book, code: "W-CAROL")
  period = Period.where(book_id: book).where("starts_on <= ? AND ends_on >= ?", "2026-03-01", "2026-03-01").first
  bad =
    begin
      ActiveRecord::Base.transaction do
        j = Journal.create!(book_id: book, period_id: period.id, external_ref: "def-bad", description: "G45",
                            effective_date: "2026-03-01", status: "posted", posted_at: NOW)
        [[alice, d("10.00")], [carol, d("-5.00")]].each_with_index do |(a, amt), i|
          Entry.create!(journal_id: j.id, line_no: i + 1, account_id: a.id, amount: amt, currency: "USD")
        end
      end
      "committed"
    rescue ActiveRecord::CheckViolation
      "check_violation"
    end
  good =
    begin
      ActiveRecord::Base.transaction do
        post(book, "def-ok", "2026-03-01", "G45", [["W-ALICE", d("2.00")], ["W-CAROL", d("-2.00")]])
      end
      true
    rescue StandardError
      false
    end
  c.execute("DROP TRIGGER ledger_balanced ON entries")
  c.execute("DROP FUNCTION ledger_balanced()")
  { bad: bad, bad_journals: Journal.where(book_id: book, external_ref: "def-bad").count, good: good,
    good_journals: Journal.where(book_id: book, external_ref: "def-ok").count, ledger: ledger_check }
end

STEPS["G46"] = lambda do
  book = book_id("acme-us")
  url = path
  ActiveRecord::Base.connection_handler.clear_all_connections!
  ActiveRecord::Base.establish_connection(url: url, pool: 4, checkout_timeout: 0.3)
  held = Gate.new(12)
  done = Gate.new(12)
  transfer = lambda do
    ActiveRecord::Base.transaction do
      post(book, nil, "2026-03-01", "G46", [["W-ALICE", d("1.00")], ["W-CAROL", d("-1.00")]])
    end
  end
  threads = (0...12).map do |k|
    Thread.new do
      if k < 4
        first = true
        with_retry(20) do
          ActiveRecord::Base.transaction do
            if first
              first = false
              held.wait
              done.wait
            end
            post(book, nil, "2026-03-01", "G46", [["W-ALICE", d("1.00")], ["W-CAROL", d("-1.00")]])
          end
        end
        "ok"
      else
        held.wait
        r = begin
          transfer.call
          "ok"
        rescue ActiveRecord::ConnectionTimeoutError
          "pool_timeout"
        end
        done.wait
        r
      end
    end
  end
  outs = threads.map(&:value)
  reconnect(path)
  { outcomes: outs.tally.sort.to_h, ledger: ledger_check }
end

# --- G47-G50: bulk import, typed constraint errors, rollup, pluck/pick over joins
def rate_rows(range, r)
  range.map { |n| { base: "GBP", quote: "USD", as_of: Date.new(2030, 1, n), rate: BigDecimal(r) } }
end

STEPS["G47"] = lambda do
  first = ExchangeRate.insert_all(rate_rows(1..5, "1.2500")).length
  second = ExchangeRate.insert_all(rate_rows(3..9, "1.3000")).length
  third = ExchangeRate.upsert_all(rate_rows(8..11, "1.4000"), unique_by: %i[base quote as_of]).length
  mine = ExchangeRate.where(base: "GBP").where("as_of >= ?", "2030-01-01")
  { inserted: first, ignored_batch_inserted: second, upserted: third,
    rows: mine.order(:as_of).map { |r| { as_of: r.as_of.to_s, rate: dec(r.rate, 8) } },
    total: dec(mine.sum(:rate), 8) }
end

def lab
  yield
  "inserted"
rescue ActiveRecord::CheckViolation
  "check_violation"
rescue ActiveRecord::InvalidForeignKey
  "foreign_key_violation"
rescue ActiveRecord::RecordNotUnique
  "unique_violation"
end

STEPS["G48"] = lambda do
  book = book_id("acme-us")
  aid = Account.find_by!(book_id: book, code: "W-ALICE").id
  jid = Journal.where(book_id: book).order(:id).first.id
  entry = ->(line, account, amount) { Entry.create!(journal_id: jid, line_no: line, account_id: account, amount: BigDecimal(amount), currency: "USD") }
  hold = lambda do |ref, amount, status|
    Hold.create!(reference: ref, account_id: aid, amount: BigDecimal(amount), status: status, expires_at: NOW, journal_id: nil)
  end
  e0, h0, r0 = Entry.count, Hold.count, ExchangeRate.count
  labels = {
    zero_entry: lab { entry.(98, aid, "0") },
    orphan_entry: lab { entry.(97, 999_999, "1.00") },
    duplicate_line: lab { entry.(1, aid, "1.00") },
    negative_hold: lab { hold.("G48-NEG", "-1.00", "active") },
    bad_status: lab { hold.("G48-BAD", "1.00", "bogus") },
    hold_ok: lab { hold.("G48-OK", "1.00", "active") },
    hold_dup: lab { hold.("G48-OK", "2.00", "active") },
    zero_rate: lab { ExchangeRate.create!(base: "GBP", quote: "USD", as_of: Date.new(2030, 1, 20), rate: BigDecimal("0")) }
  }
  { labels: labels, added: { entries: Entry.count - e0, holds: Hold.count - h0, rates: ExchangeRate.count - r0 } }
end

POSTED_JOIN = "INNER JOIN journals ON journals.id = entries.journal_id INNER JOIN accounts ON accounts.id = entries.account_id".freeze

STEPS["G49"] = lambda do
  book = book_id("acme-us")
  base = Entry.joins(POSTED_JOIN).where(journals: { book_id: book, status: "posted" })
  cell = ->((k, c, s, n)) { { kind: k, currency: c, sum: dec(s || BigDecimal("0"), 4), n: n } }
  plain = base.group("accounts.kind", "entries.currency").having("COUNT(entries.id) > 2")
              .pluck(Arel.sql("accounts.kind"), Arel.sql("entries.currency"), Arel.sql("SUM(entries.amount)"), Arel.sql("COUNT(entries.id)"))
              .sort_by { |k, c, _, _| [k, c] }
  rolled =
    if IS_PG
      rows = base.group(Arel.sql("ROLLUP (accounts.kind, entries.currency)"))
                 .pluck(Arel.sql("COALESCE(accounts.kind, 'ALL')"), Arel.sql("COALESCE(entries.currency, 'ALL')"),
                        Arel.sql("SUM(entries.amount)"), Arel.sql("COUNT(entries.id)"))
      rows.sort_by { |k, c, _, _| [k == "ALL" ? 1 : 0, k, c == "ALL" ? 1 : 0, c] }.map(&cell)
    else
      { unsupported: true }
    end
  { plain: plain.map(&cell), rollup: rolled }
end

STEPS["G50"] = lambda do
  book = book_id("acme-us")
  base = Entry.joins(POSTED_JOIN).where(journals: { book_id: book, status: "posted" }).where(accounts: { code: "W-ALICE" })
  pairs = base.order("entries.id").pluck("journals.effective_date", "entries.amount")
  last = base.order("entries.id DESC").pick("entries.amount")
  accounts = Entry.joins(POSTED_JOIN).where(journals: { book_id: book, status: "posted" })
                  .where(entries: { currency: "USD" }).where(accounts: { kind: "liability" })
                  .distinct.order("accounts.code").pluck("accounts.code")
  { n: pairs.length, first: pairs.first && [pairs.first[0].to_s, dec(pairs.first[1], 4)],
    last_amount: last && dec(last, 4), sum: dec(pairs.sum { |p| p[1] }, 4), liability_accounts: accounts }
end

STEPS["G51"] = lambda do
  ActiveRecord::Base.connection.add_foreign_key :holds, :journals, column: :journal_id, name: "fk_holds_journal", deferrable: :deferred
  Hold.reset_column_information
  book = book_id("acme-us")
  aid = Account.find_by!(book_id: book, code: "W-ALICE").id
  hold = ->(ref) { Hold.create!(reference: ref, account_id: aid, amount: BigDecimal("1.00"), status: "active", expires_at: NOW, journal_id: 888_888) }
  repaired = lab do
    ActiveRecord::Base.transaction do
      hold.("G51-A")
      Hold.where(reference: "G51-A").delete_all
    end
  end
  dangling = lab { ActiveRecord::Base.transaction { hold.("G51-B") } }
  { repaired: repaired, dangling: dangling, left: Hold.where("reference LIKE 'G51-%'").count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  next if !IS_PG && PG_ONLY.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
