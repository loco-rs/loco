class Api::PostsController < ApplicationController
  before_action :set_post, only: %i[show update destroy]

  def index
    page = [params.fetch(:page, 1).to_i, 1].max
    per_page = params.fetch(:per_page, 20).to_i.clamp(1, 100)
    posts, total = Post.feed(page, per_page, params[:tag])
    render json: { data: posts.map(&:api_json),
                   meta: { page:, per_page:, total:, total_pages: total.fdiv(per_page).ceil } }
  end

  def show
    render json: { data: @post.api_json(comments: true) }
  end

  def create
    attrs = params.permit(:title, :content, :author_id)
    attrs[:published_at] = Time.current if params[:publish]
    post = Post.create_with_tags(attrs, params[:tags])
    if post.persisted?
      render json: { data: post.api_json }, status: :created
    else
      render json: { errors: post.errors }, status: :unprocessable_content
    end
  end

  def update
    if @post.update(params.permit(:title, :content))
      render json: { data: @post.api_json }
    else
      render json: { errors: @post.errors }, status: :unprocessable_content
    end
  end

  def destroy
    @post.destroy
    head :no_content
  end

  private

  def set_post
    @post = Post.find(params[:id])
  end
end
