require_relative "_setup"
probe("p1 hash equality votes: '20'") { Post.where(votes: "20").pluck(:title) }
probe("p1 range votes: '11'..") { Post.where(votes: "11"..).order(:id).pluck(:title) }
probe("p1 fragment 'votes > ?', '10'") { Post.where("votes > ?", "10").order(:id).pluck(:title) }
probe("p1 hash with non-numeric 'ten'") { Post.where(votes: "ten").pluck(:title) }
