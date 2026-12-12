# frozen_string_literal: true

# Recreates the per-worker test databases named in config/arconfig.yml.erb.
# Usage: ruby bin/fresh_db.rb <sqlite3|postgresql|trilogy>
require "uri"
require "fileutils"

adapter = ARGV.fetch(0)
prefix = ENV.fetch("ORACLE_DB_PREFIX", "orm_oracle")
names = ["#{prefix}_1", "#{prefix}_2"]

case adapter
when "sqlite3"
  w = ENV.fetch("ORACLE_WORKDIR")
  Dir[File.join(w, "ar[12].sqlite3*")].each { |f| FileUtils.rm_f(f) }
when "postgresql"
  require "pg"
  c = PG.connect(ENV.fetch("ORM_PG_URL", "postgres://orm:orm@localhost/orm_test"))
  names.each do |n|
    c.exec(%(DROP DATABASE IF EXISTS "#{n}" WITH (FORCE)))
    c.exec(%(CREATE DATABASE "#{n}" ENCODING 'UTF8' TEMPLATE template0))
  end
  c.close
when "trilogy"
  require "trilogy"
  u = URI(ENV.fetch("ORM_MYSQL_URL", "mysql://root:orm@127.0.0.1:3306/orm_test"))
  c = Trilogy.new(host: u.host, port: u.port || 3306, username: u.user, password: u.password)
  names.each do |n|
    c.query("DROP DATABASE IF EXISTS `#{n}`")
    c.query("CREATE DATABASE `#{n}` DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci")
  end
  c.close
else
  abort "unknown adapter #{adapter}"
end
