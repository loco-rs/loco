Rails.application.routes.draw do
  get "up" => "rails/health#show", as: :rails_health_check

  namespace :api do
    resources :posts, only: %i[index show create update destroy] do
      resources :comments, only: :create
    end
  end
end
