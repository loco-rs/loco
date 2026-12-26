class Api::CommentsController < ApplicationController
  def create
    comment = Post.find(params[:post_id]).comments.build(params.permit(:author_id, :body))
    if comment.save
      render json: { data: comment.api_json }, status: :created
    else
      render json: { errors: comment.errors }, status: :unprocessable_content
    end
  end
end
