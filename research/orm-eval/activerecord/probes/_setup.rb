require_relative "../scenario"
connect(File.expand_path("../data/probe.db", __dir__))
migrate; seed
$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") { |*, p| $sql << p[:sql] unless p[:name] == "SCHEMA" }
def probe(label)
  $sql.clear
  r = yield
  puts "#{label} => OK #{r.inspect}"
rescue => e
  puts "#{label} => #{e.class}: #{e.message.lines.first.strip}"
ensure
  puts "   sql: #{$sql.map { |s| s.gsub(/\s+/, ' ') }.inspect}"
end
