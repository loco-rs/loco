require_relative "_setup"
ActiveSupport::Notifications.subscribe("sql.active_record") { |*, p| puts "   binds #{p[:sql][0,60]}... => #{p[:type_casted_binds].inspect}" if p[:sql] =~ /votes|published_at/ && p[:name] != "SCHEMA" }
Post.where(votes: "ten").pluck(:title)
Post.where(published_at: 1..).pluck(:title)
Post.where(published_at: 1).pluck(:title)
Post.where("published_at > ?", 1).pluck(:title)
