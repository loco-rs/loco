require_relative "_setup"
probe("p7 fragment 'published_at > ?', 1") { Post.where("published_at > ?", 1).order(:id).pluck(:title) }
probe("p7 hash range published_at: 1..") { Post.where(published_at: 1..).order(:id).pluck(:title) }
probe("p7 hash equality published_at: 1") { Post.where(published_at: 1).pluck(:title) }
