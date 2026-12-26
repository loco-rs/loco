-- Rails test schema (activerecord/test/schema/schema.rb + sqlite specific schema)
-- loaded by Rails 8.1.4.1 on sqlite; produced by loco-orm-conformance/oracle/bin/dump.rb

CREATE TABLE "1_need_quoting" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "accounts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "firm_id" integer, "firm_name" varchar, "credit_limit" integer, "status" varchar, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" integer, "updated_at" datetime(6));

CREATE TABLE "admin_accounts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "admin_users" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "settings" varchar(1024), "parent" varchar(1024), "spouse" varchar(1024), "configs" varchar(1024), "preferences" varchar(1024) DEFAULT '', "json_data" varchar(1024), "json_data_empty" varchar(1024) DEFAULT '', "params" text, "account_id" integer, "json_options" json);

CREATE INDEX "index_admin_users_on_account_id" ON "admin_users" ("account_id");

CREATE TABLE "admin_user_jsons" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "settings" varchar(1024), "parent" varchar(1024), "spouse" varchar(1024), "configs" varchar(1024), "preferences" varchar(1024) DEFAULT '', "json_data" varchar(1024), "json_data_empty" varchar(1024) DEFAULT '', "params" text, "account_id" integer);

CREATE INDEX "index_admin_user_jsons_on_account_id" ON "admin_user_jsons" ("account_id");

CREATE TABLE "aircraft" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "wheels_count" integer DEFAULT 0 NOT NULL, "wheels_owned_at" datetime(6), "manufactured_at" datetime(6) DEFAULT CURRENT_TIMESTAMP);

CREATE TABLE "articles" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "articles_magazines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "article_id" integer, "magazine_id" integer);

CREATE INDEX "index_articles_magazines_on_article_id" ON "articles_magazines" ("article_id");

CREATE INDEX "index_articles_magazines_on_magazine_id" ON "articles_magazines" ("magazine_id");

CREATE TABLE "articles_tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "article_id" integer, "tag_id" integer);

CREATE INDEX "index_articles_tags_on_article_id" ON "articles_tags" ("article_id");

CREATE INDEX "index_articles_tags_on_tag_id" ON "articles_tags" ("tag_id");

CREATE TABLE "attachments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "record_type" varchar NOT NULL, "record_id" integer NOT NULL);

CREATE INDEX "index_attachments_on_record" ON "attachments" ("record_type", "record_id");

CREATE TABLE "audit_logs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "message" varchar NOT NULL, "developer_id" integer NOT NULL, "unvalidated_developer_id" integer);

CREATE TABLE "author_addresses" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "authors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL, "author_address_id" integer, "author_address_extra_id" integer, "organization_id" varchar, "owned_essay_id" varchar, "published_author_id" integer, CONSTRAINT "fk_rails_94423a17a3"
FOREIGN KEY ("author_address_id")
  REFERENCES "author_addresses" ("id")
 DEFERRABLE INITIALLY IMMEDIATE);

CREATE INDEX "index_authors_on_author_address_id" ON "authors" ("author_address_id");

CREATE INDEX "index_authors_on_author_address_extra_id" ON "authors" ("author_address_extra_id");

CREATE TABLE "author_favorites" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "favorite_author_id" integer);

CREATE TABLE "auto_id_tests" ("value" integer, "published_at" datetime(6) DEFAULT CURRENT_TIMESTAMP, "auto_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "binaries" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "data" blob, "short_data" blob(2048), "blob_data" blob);

CREATE TABLE "birds" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "color" varchar, "pirate_id" integer);

CREATE TABLE "books" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "format" varchar, "format_record_id" integer, "format_record_type" varchar, "name" varchar, "status" integer DEFAULT 0, "last_read" integer DEFAULT 0, "nullable_status" integer, "language" integer DEFAULT 0, "author_visibility" integer DEFAULT 0, "illustrator_visibility" integer DEFAULT 0, "font_size" integer DEFAULT 0, "difficulty" integer DEFAULT 0, "rating" float, "cover" varchar DEFAULT 'hard', "symbol_status" varchar DEFAULT 'proposed', "isbn" varchar, "external_id" varchar, "original_name" varchar, "published_on" datetime(6), "boolean_status" boolean, "tags_count" integer DEFAULT 0, "created_at" datetime(6), "updated_at" datetime(6), "updated_on" date);

CREATE INDEX "index_books_on_author_id" ON "books" ("author_id");

CREATE UNIQUE INDEX "index_books_on_author_id_and_name" ON "books" ("author_id", "name");

CREATE UNIQUE INDEX "index_books_on_isbn" ON "books" ("isbn") WHERE published_on IS NOT NULL;

CREATE UNIQUE INDEX "index_books_on_lower_external_id" ON "books" ((lower(external_id)));

CREATE TABLE "book_identifiers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "book_id" integer, "id_type" varchar NOT NULL, "id_value" varchar NOT NULL);

CREATE INDEX "index_book_identifiers_on_book_id" ON "book_identifiers" ("book_id");

CREATE TABLE "encrypted_books" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "format" varchar, "name" varchar(1024) DEFAULT '<untitled>', "original_name" varchar, "logo" blob, "metadata" json, "created_at" datetime(6), "updated_at" datetime(6));

CREATE INDEX "index_encrypted_books_on_author_id" ON "encrypted_books" ("author_id");

CREATE TABLE "hardbacks" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "booleans" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "value" boolean, "has_fun" boolean DEFAULT FALSE NOT NULL);

CREATE TABLE "branches" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "branch_id" integer);

CREATE INDEX "index_branches_on_branch_id" ON "branches" ("branch_id");

CREATE TABLE "bulbs" ("ID" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "car_id" integer, "name" varchar, "frickinawesome" boolean DEFAULT FALSE, "color" varchar);

CREATE TABLE "CamelCase" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "cars" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "person_id" integer, "name" varchar, "engines_count" integer, "wheels_count" integer DEFAULT 0 NOT NULL, "wheels_owned_at" datetime(6), "bulbs_count" integer, "custom_tires_count" integer, "lock_version" integer DEFAULT 0 NOT NULL, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE INDEX "index_cars_on_person_id" ON "cars" ("person_id");

CREATE TABLE "old_cars" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "carriers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "carts" ("id" bigint NOT NULL, "shop_id" bigint, "title" varchar, PRIMARY KEY ("shop_id", "id"));

CREATE INDEX "index_carts_on_id" ON "carts" ("id");

CREATE TABLE "categories" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL, "type" varchar, "categorizations_count" integer);

CREATE TABLE "categories_posts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "category_id" integer NOT NULL, "post_id" integer NOT NULL);

CREATE TABLE "categorizations" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "category_id" integer, "named_category_name" varchar, "post_id" integer, "author_id" integer, "special" boolean);

CREATE TABLE "citations" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "book1_id" integer, "book2_id" integer, "citation_id" integer);

CREATE INDEX "index_citations_on_book1_id" ON "citations" ("book1_id");

CREATE INDEX "index_citations_on_book2_id" ON "citations" ("book2_id");

CREATE INDEX "index_citations_on_citation_id" ON "citations" ("citation_id");

CREATE TABLE "cpk_books" ("author_id" integer, "id" integer, "title" varchar, "revision" integer, "order_id" integer, "shop_id" integer, PRIMARY KEY ("author_id", "id"));

CREATE TABLE "cpk_chapters" ("author_id" integer, "id" integer, "book_id" integer, "title" varchar, PRIMARY KEY ("author_id", "id"));

CREATE TABLE "cpk_authors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "cpk_posts" ("title" varchar, "author" varchar, PRIMARY KEY ("title", "author"));

CREATE TABLE "cpk_posts_tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "post_title" varchar, "post_author" varchar, "tag_id" integer);

CREATE TABLE "cpk_comments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "commentable_title" varchar, "commentable_author" varchar, "commentable_type" varchar, "text" text);

CREATE TABLE "cpk_reviews" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "number" integer, "rating" integer, "comment" varchar);

CREATE TABLE "cpk_orders" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "shop_id" integer, "status" varchar, "books_count" integer DEFAULT 0, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "cpk_order_tags" ("order_id" integer, "tag_id" integer, "attached_by" varchar, "attached_reason" varchar, PRIMARY KEY ("order_id", "tag_id"));

CREATE TABLE "cpk_tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL);

CREATE TABLE "cpk_order_agreements" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "order_id" integer, "signature" varchar);

CREATE INDEX "index_cpk_order_agreements_on_order_id" ON "cpk_order_agreements" ("order_id");

CREATE TABLE "cpk_cars" ("make" varchar NOT NULL, "model" varchar NOT NULL, PRIMARY KEY ("make", "model"));

CREATE TABLE "cpk_car_reviews" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "car_make" varchar NOT NULL, "car_model" varchar NOT NULL, "comment" text, "rating" integer);

CREATE TABLE "paragraphs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "book_id" integer);

CREATE INDEX "index_paragraphs_on_book_id" ON "paragraphs" ("book_id");

CREATE TABLE "clothing_items" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "clothing_type" varchar, "color" varchar, "type" varchar, "size" varchar, "description" text);

CREATE UNIQUE INDEX "index_clothing_items_on_clothing_type_and_color" ON "clothing_items" ("clothing_type", "color");

CREATE TABLE "sharded_blogs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "sharded_blog_posts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar, "parent_type" varchar, "parent_id" integer, "blog_id" integer, "revision" integer);

CREATE INDEX "index_sharded_blog_posts_on_parent" ON "sharded_blog_posts" ("parent_type", "parent_id");

CREATE TABLE "sharded_comments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "body" varchar, "blog_post_id" integer, "blog_id" integer);

CREATE TABLE "sharded_tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "blog_id" integer);

CREATE TABLE "sharded_blog_posts_tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "blog_id" integer, "blog_post_id" integer, "tag_id" integer);

CREATE TABLE "clubs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "category_id" integer);

CREATE TABLE "collections" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "colnametests" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "references" integer NOT NULL);

CREATE TABLE "columns" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "record_id" integer);

CREATE INDEX "index_columns_on_record_id" ON "columns" ("record_id");

CREATE TABLE "comments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "post_id" integer NOT NULL, "body" text NOT NULL, "type" varchar, "label" integer DEFAULT 0, "tags_count" integer DEFAULT 0, "children_count" integer DEFAULT 0, "parent_id" integer, "author_type" varchar, "author_id" integer, "resource_id" varchar, "resource_type" varchar, "origin_id" integer, "origin_type" varchar, "developer_id" integer, "updated_at" datetime(6), "deleted_at" datetime(6), "comments" integer, "company" integer);

CREATE INDEX "index_comments_on_author" ON "comments" ("author_type", "author_id");

CREATE TABLE "comment_overlapping_counter_caches" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "user_comments_count_id" integer, "post_comments_count_id" integer, "commentable_type" varchar, "commentable_id" integer);

CREATE TABLE "companies" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "type" varchar, "firm_id" integer, "firm_name" varchar, "name" varchar, "client_of" bigint, "rating" bigint DEFAULT 1, "account_id" integer, "description" varchar DEFAULT '', "status" integer DEFAULT 0);

CREATE INDEX "index_companies_on_name_and_rating" ON "companies" ("name" DESC, "rating" DESC);

CREATE INDEX "index_companies_on_name_and_description" ON "companies" ("name", "description");

CREATE INDEX "company_index" ON "companies" ("firm_id", "type", "rating" DESC);

CREATE INDEX "company_partial_index" ON "companies" ("firm_id", "type") WHERE (rating > 10);

CREATE INDEX "company_nulls_not_distinct" ON "companies" ("firm_id");

CREATE INDEX "company_name_index" ON "companies" ("name");

CREATE INDEX "company_expression_index" ON "companies" ((CASE WHEN rating > 0 THEN lower(name) END) DESC);

CREATE TABLE "content" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar, "book_id" integer, "book_destroy_async_id" integer);

CREATE INDEX "index_content_on_book_id" ON "content" ("book_id");

CREATE INDEX "index_content_on_book_destroy_async_id" ON "content" ("book_destroy_async_id");

CREATE TABLE "content_positions" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "content_id" integer);

CREATE TABLE "vegetables" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "seller_id" integer, "custom_type" varchar);

CREATE TABLE "computers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "system" varchar, "developer" integer NOT NULL, "extendedWarranty" integer NOT NULL, "timezone" integer, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "computers_developers" ("computer_id" integer, "developer_id" integer, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE INDEX "index_computers_developers_on_computer_id" ON "computers_developers" ("computer_id");

CREATE INDEX "index_computers_developers_on_developer_id" ON "computers_developers" ("developer_id");

CREATE TABLE "contracts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "developer_id" integer, "company_id" integer, "metadata" varchar, "count" integer);

CREATE TABLE "customers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "balance" integer DEFAULT 0, "address_street" varchar, "address_city" varchar, "address_country" varchar, "gps_location" varchar);

CREATE TABLE "customer_carriers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "customer_id" integer, "carrier_id" integer);

CREATE INDEX "index_customer_carriers_on_customer_id" ON "customer_carriers" ("customer_id");

CREATE INDEX "index_customer_carriers_on_carrier_id" ON "customer_carriers" ("carrier_id");

CREATE TABLE "dashboards" ("dashboard_id" varchar, "name" varchar);

CREATE TABLE "destroy_async_parents" ("parent_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "tags_count" integer DEFAULT 0);

CREATE TABLE "destroy_async_parent_soft_deletes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "tags_count" integer DEFAULT 0, "deleted" boolean);

CREATE TABLE "discounts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "amount" integer);

CREATE TABLE "dl_keyed_belongs_tos" ("belongs_key" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "destroy_async_parent_id" integer);

CREATE INDEX "index_dl_keyed_belongs_tos_on_destroy_async_parent_id" ON "dl_keyed_belongs_tos" ("destroy_async_parent_id");

CREATE TABLE "dl_keyed_belongs_to_soft_deletes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "destroy_async_parent_soft_delete_id" integer, "deleted" boolean);

CREATE INDEX "soft_del_parent" ON "dl_keyed_belongs_to_soft_deletes" ("destroy_async_parent_soft_delete_id");

CREATE TABLE "dl_keyed_has_ones" ("has_one_key" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "destroy_async_parent_id" integer, "destroy_async_parent_soft_delete_id" integer);

CREATE INDEX "index_dl_keyed_has_ones_on_destroy_async_parent_id" ON "dl_keyed_has_ones" ("destroy_async_parent_id");

CREATE INDEX "index_dl_keyed_has_ones_on_destroy_async_parent_soft_delete_id" ON "dl_keyed_has_ones" ("destroy_async_parent_soft_delete_id");

CREATE TABLE "dl_keyed_has_manies" ("many_key" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "destroy_async_parent_id" integer);

CREATE INDEX "index_dl_keyed_has_manies_on_destroy_async_parent_id" ON "dl_keyed_has_manies" ("destroy_async_parent_id");

CREATE TABLE "dl_keyed_has_many_throughs" ("through_key" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "dl_keyed_joins" ("joins_key" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "destroy_async_parent_id" integer, "dl_keyed_has_many_through_id" integer);

CREATE INDEX "index_dl_keyed_joins_on_destroy_async_parent_id" ON "dl_keyed_joins" ("destroy_async_parent_id");

CREATE INDEX "index_dl_keyed_joins_on_dl_keyed_has_many_through_id" ON "dl_keyed_joins" ("dl_keyed_has_many_through_id");

CREATE TABLE "developers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "first_name" varchar, "salary" integer DEFAULT 70000, "firm_id" integer, "mentor_id" integer, "legacy_created_at" datetime(6), "legacy_updated_at" datetime(6), "legacy_created_on" datetime(6), "legacy_updated_on" datetime(6));

CREATE TABLE "developers_projects" ("developer_id" integer NOT NULL, "project_id" integer NOT NULL, "joined_on" date, "access_level" integer DEFAULT 1);

CREATE TABLE "dog_lovers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "trained_dogs_count" integer DEFAULT 0, "bred_dogs_count" integer DEFAULT 0, "dogs_count" integer DEFAULT 0);

CREATE TABLE "dogs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "trainer_id" integer, "breeder_id" integer, "dog_lover_id" integer, "alias" varchar);

CREATE TABLE "doubloons" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "pirate_id" integer, "weight" integer);

CREATE TABLE "edges" ("source_id" integer NOT NULL, "sink_id" integer NOT NULL);

CREATE UNIQUE INDEX "unique_edge_index" ON "edges" ("source_id", "sink_id");

CREATE TABLE "editorships" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "publication_id" varchar, "editor_id" varchar);

CREATE TABLE "editors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "engines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "car_id" integer);

CREATE TABLE "enrollments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "program_id" integer, "member_id" integer);

CREATE TABLE "entrants" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL, "course_id" integer NOT NULL);

CREATE TABLE "entries" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "entryable_type" varchar NOT NULL, "entryable_id" integer NOT NULL, "account_id" integer NOT NULL, "updated_at" datetime(6));

CREATE TABLE "essays" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "type" varchar, "name" varchar, "writer_id" varchar, "writer_type" varchar, "category_id" varchar, "author_id" varchar, "book_id" integer);

CREATE INDEX "index_essays_on_book_id" ON "essays" ("book_id");

CREATE TABLE "events" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar(5));

CREATE TABLE "eyes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "families" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "family_trees" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "family_id" integer, "member_id" integer, "token" varchar);

CREATE INDEX "index_family_trees_on_family_id" ON "family_trees" ("family_id");

CREATE INDEX "index_family_trees_on_member_id" ON "family_trees" ("member_id");

CREATE TABLE "frogs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "funny_jokes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "cold_jokes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "cold_name" varchar);

CREATE TABLE "friendships" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "friend_id" integer, "follower_id" integer);

CREATE TABLE "goofy_string_id" ("id" varchar NOT NULL, "info" varchar);

CREATE TABLE "having" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "where" varchar);

CREATE TABLE "guids" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "key" varchar);

CREATE TABLE "guitars" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "color" varchar);

CREATE TABLE "inept_wizards" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL, "city" varchar NOT NULL, "type" varchar);

CREATE TABLE "integer_limits" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "c_int_without_limit" integer, "c_int_1" integer(1), "c_int_2" integer(2), "c_int_3" integer(3), "c_int_4" integer(4), "c_int_5" integer(5), "c_int_6" integer(6), "c_int_7" integer(7), "c_int_8" integer(8));

CREATE TABLE "invoices" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "balance" integer, "updated_at" datetime(6));

CREATE TABLE "iris" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "eye_id" integer, "color" varchar);

CREATE INDEX "index_iris_on_eye_id" ON "iris" ("eye_id");

CREATE TABLE "items" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "jobs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "ideal_reference_id" integer);

CREATE TABLE "jobs_pool" ("job_id" integer NOT NULL, "user_id" integer NOT NULL);

CREATE INDEX "index_jobs_pool_on_job_id" ON "jobs_pool" ("job_id");

CREATE INDEX "index_jobs_pool_on_user_id" ON "jobs_pool" ("user_id");

CREATE TABLE "keyboards" ("key_number" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "kitchens" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "legacy_things" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "tps_report_number" integer, "version" integer DEFAULT 0 NOT NULL);

CREATE TABLE "lessons" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "students" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "active" boolean, "college_id" integer);

CREATE TABLE "lessons_students" ("lesson_id" integer, "student_id" integer, CONSTRAINT "fk_rails_2d8a694165"
FOREIGN KEY ("student_id")
  REFERENCES "students" ("id")
 ON DELETE CASCADE DEFERRABLE INITIALLY IMMEDIATE);

CREATE INDEX "index_lessons_students_on_lesson_id" ON "lessons_students" ("lesson_id");

CREATE INDEX "index_lessons_students_on_student_id" ON "lessons_students" ("student_id");

CREATE TABLE "lint_models" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "line_items" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "invoice_id" integer, "amount" integer);

CREATE TABLE "line_item_discount_applications" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "line_item_id" integer, "discount_id" integer);

CREATE TABLE "lions" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "gender" integer, "is_vegetarian" boolean DEFAULT FALSE);

CREATE TABLE "lock_without_defaults" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar, "lock_version" integer, "created_at" datetime(6), "updated_at" datetime(6));

CREATE TABLE "lock_without_defaults_cust" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar, "custom_lock_version" integer, "created_at" datetime(6), "updated_at" datetime(6));

CREATE TABLE "magazines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "mateys" ("pirate_id" integer, "target_id" integer, "weight" integer);

CREATE TABLE "members" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "member_type_id" integer, "admittable_type" varchar, "admittable_id" integer);

CREATE TABLE "member_details" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "member_id" integer, "organization_id" integer, "extra_data" varchar);

CREATE TABLE "member_friends" ("member_id" integer, "friend_id" integer);

CREATE TABLE "memberships" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "joined_on" datetime(6), "club_id" integer, "member_id" integer, "favorite" boolean DEFAULT FALSE, "type" integer, "created_at" datetime(6), "updated_at" datetime(6));

CREATE TABLE "member_types" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "mentors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "messages" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "subject" varchar, "updated_at" datetime(6));

CREATE TABLE "minivans" ("minivan_id" varchar, "name" varchar, "speedometer_id" varchar, "color" varchar);

CREATE TABLE "minimalistics" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "expires_at" bigint);

CREATE TABLE "mixed_case_monkeys" ("monkeyID" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "fleaCount" integer);

CREATE TABLE "mixins" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "parent_id" integer, "pos" integer, "created_at" datetime(6), "updated_at" datetime(6), "lft" integer, "rgt" integer, "root_id" integer, "type" varchar);

CREATE TABLE "mice" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "movies" ("movieid" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "notifications" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "message" varchar);

CREATE TABLE "numeric_data" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "bank_balance" decimal(10,2), "big_bank_balance" decimal(15,2), "unscaled_bank_balance" decimal(10), "world_population" decimal(20,0), "my_house_population" decimal(2,0), "decimal_number" decimal, "decimal_number_with_default" decimal(3,2) DEFAULT 2.78, "numeric_number" decimal, "temperature" float, "temperature_with_limit" float(24), "decimal_number_big_precision" decimal(20), "atoms_in_universe" decimal(55,0));

CREATE TABLE "orders" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "billing_customer_id" integer, "shipping_customer_id" integer);

CREATE TABLE "organizations" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "owners" ("owner_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "updated_at" datetime(6), "happy_at" datetime(6), "essay_id" varchar);

CREATE TABLE "paint_colors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "non_poly_one_id" integer);

CREATE TABLE "paint_textures" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "non_poly_two_id" integer);

CREATE TABLE "parrots" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "breed" integer DEFAULT 0, "color" varchar, "parrot_sti_class" varchar, "killer_id" integer, "updated_count" integer DEFAULT 0, "integer" integer DEFAULT 0, "created_at" datetime(0), "created_on" datetime(0), "updated_at" datetime(0), "updated_on" datetime(0));

CREATE TABLE "pirates" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "catchphrase" varchar, "parrot_id" integer, "non_validated_parrot_id" integer, "created_on" datetime(6), "updated_on" datetime(6));

CREATE TABLE "treasures" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "type" varchar, "looter_type" varchar, "looter_id" integer, "ship_id" integer);

CREATE INDEX "index_treasures_on_looter" ON "treasures" ("looter_type", "looter_id");

CREATE INDEX "index_treasures_on_ship_id" ON "treasures" ("ship_id");

CREATE TABLE "parrots_pirates" ("parrot_id" integer, "pirate_id" integer, CONSTRAINT "fk_rails_65e99344dc"
FOREIGN KEY ("parrot_id")
  REFERENCES "parrots" ("id")
, CONSTRAINT "fk_rails_8c00c26daf"
FOREIGN KEY ("pirate_id")
  REFERENCES "pirates" ("id")
);

CREATE INDEX "index_parrots_pirates_on_parrot_id" ON "parrots_pirates" ("parrot_id");

CREATE INDEX "index_parrots_pirates_on_pirate_id" ON "parrots_pirates" ("pirate_id");

CREATE TABLE "parrots_treasures" ("parrot_id" integer, "treasure_id" integer, CONSTRAINT "fk_rails_2a549fd937"
FOREIGN KEY ("parrot_id")
  REFERENCES "parrots" ("id")
, CONSTRAINT "fk_rails_df7e5cc9cf"
FOREIGN KEY ("treasure_id")
  REFERENCES "treasures" ("id")
);

CREATE INDEX "index_parrots_treasures_on_parrot_id" ON "parrots_treasures" ("parrot_id");

CREATE INDEX "index_parrots_treasures_on_treasure_id" ON "parrots_treasures" ("treasure_id");

CREATE TABLE "parrot_treasures" ("parrot_id" integer, "treasure_id" integer, CONSTRAINT "fk_rails_87c3e18ca5"
FOREIGN KEY ("parrot_id")
  REFERENCES "parrots" ("id")
, CONSTRAINT "fk_rails_d572a66a2d"
FOREIGN KEY ("treasure_id")
  REFERENCES "treasures" ("id")
);

CREATE INDEX "index_parrot_treasures_on_parrot_id" ON "parrot_treasures" ("parrot_id");

CREATE INDEX "index_parrot_treasures_on_treasure_id" ON "parrot_treasures" ("treasure_id");

CREATE TABLE "people" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "first_name" varchar NOT NULL, "primary_contact_id" integer, "gender" varchar(1), "number1_fan_id" integer, "lock_version" integer DEFAULT 0 NOT NULL, "comments" varchar, "followers_count" integer DEFAULT 0, "friends_too_count" integer DEFAULT 0, "best_friend_id" integer, "best_friend_of_id" integer, "insures" integer DEFAULT 0 NOT NULL, "born_at" datetime(6), "cars_count" integer DEFAULT 0, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE INDEX "index_people_on_primary_contact_id" ON "people" ("primary_contact_id");

CREATE INDEX "index_people_on_number1_fan_id" ON "people" ("number1_fan_id");

CREATE INDEX "index_people_on_best_friend_id" ON "people" ("best_friend_id");

CREATE INDEX "index_people_on_best_friend_of_id" ON "people" ("best_friend_of_id");

CREATE TABLE "peoples_treasures" ("rich_person_id" integer, "treasure_id" integer);

CREATE TABLE "personal_legacy_things" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "tps_report_number" integer, "person_id" integer, "version" integer DEFAULT 0 NOT NULL);

CREATE TABLE "pets" ("pet_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "owner_id" integer, "integer" integer, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "pets_treasures" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "treasure_id" integer, "pet_id" integer, "rainbow_color" varchar);

CREATE TABLE "posts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "title" varchar NOT NULL, "body" text NOT NULL, "type" varchar, "legacy_comments_count" integer DEFAULT 0, "taggings_with_delete_all_count" integer DEFAULT 0, "taggings_with_destroy_count" integer DEFAULT 0, "tags_count" integer DEFAULT 0, "indestructible_tags_count" integer DEFAULT 0, "tags_with_destroy_count" integer DEFAULT 0, "tags_with_nullify_count" integer DEFAULT 0, "deleted_at" datetime(6));

CREATE INDEX "index_posts_on_author_id" ON "posts" ("author_id");

CREATE TABLE "postesques" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_name" varchar, "author_id" varchar);

CREATE TABLE "post_comments_counts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "comments_count" integer DEFAULT 0);

CREATE TABLE "serialized_posts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "author_id" integer, "title" varchar NOT NULL);

CREATE TABLE "images" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "imageable_identifier" integer, "imageable_class" varchar);

CREATE TABLE "price_estimates" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "estimate_of_type" varchar, "estimate_of_id" integer, "price" integer, "currency" varchar);

CREATE TABLE "program_offerings" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "club_id" integer, "program_id" integer, "start_date" datetime(6));

CREATE TABLE "programs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "products" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "collection_id" integer, "type_id" integer, "name" varchar, "price" decimal, "discounted_price" decimal, CONSTRAINT products_price_check CHECK (price > discounted_price));

CREATE INDEX "index_products_on_collection_id" ON "products" ("collection_id");

CREATE INDEX "index_products_on_type_id" ON "products" ("type_id");

CREATE TABLE "product_types" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "projects" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "type" varchar, "firm_id" integer, "mentor_id" integer);

CREATE TABLE "publications" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "editor_in_chief_id" integer);

CREATE TABLE "randomly_named_table1" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "some_attribute" varchar, "another_attribute" integer);

CREATE TABLE "randomly_named_table2" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "some_attribute" varchar, "another_attribute" integer);

CREATE TABLE "randomly_named_table3" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "some_attribute" varchar, "another_attribute" integer);

CREATE TABLE "ratings" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "comment_id" integer, "value" integer);

CREATE TABLE "readers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "post_id" integer NOT NULL, "person_id" integer NOT NULL, "skimmer" boolean DEFAULT FALSE, "first_post_id" integer);

CREATE TABLE "references" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "person_id" integer, "job_id" integer, "favorite" boolean, "lock_version" integer DEFAULT 0);

CREATE TABLE "rooms" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "user_id" integer, "owner_id" integer, "landlord_id" integer, "tenant_id" integer);

CREATE INDEX "index_rooms_on_user_id" ON "rooms" ("user_id");

CREATE INDEX "index_rooms_on_owner_id" ON "rooms" ("owner_id");

CREATE INDEX "index_rooms_on_landlord_id" ON "rooms" ("landlord_id");

CREATE INDEX "index_rooms_on_tenant_id" ON "rooms" ("tenant_id");

CREATE TABLE "seminars" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "sessions" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "start_date" date, "end_date" date, "name" varchar);

CREATE TABLE "sections" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "short_name" varchar, "session_id" integer, "seminar_id" integer, CONSTRAINT "fk_rails_51f4a0fcd0"
FOREIGN KEY ("session_id")
  REFERENCES "sessions" ("id")
, CONSTRAINT "fk_rails_ae38e823dc"
FOREIGN KEY ("seminar_id")
  REFERENCES "seminars" ("id")
);

CREATE INDEX "index_sections_on_session_id" ON "sections" ("session_id");

CREATE INDEX "index_sections_on_seminar_id" ON "sections" ("seminar_id");

CREATE TABLE "shape_expressions" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "paint_type" varchar, "paint_id" integer, "shape_type" varchar, "shape_id" integer);

CREATE TABLE "shipping_lines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "invoice_id" integer, "amount" integer);

CREATE TABLE "shipping_line_discount_applications" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "shipping_line_id" integer, "discount_id" integer);

CREATE TABLE "ships" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "pirate_id" integer, "developer_id" integer, "update_only_pirate_id" integer, "treasures_count" integer DEFAULT 0, "created_at" datetime(6), "created_on" datetime(6), "updated_at" datetime(6), "updated_on" datetime(6));

CREATE INDEX "index_ships_on_developer_id" ON "ships" ("developer_id");

CREATE TABLE "ship_parts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "ship_id" integer, "updated_at" datetime(6));

CREATE TABLE "squeaks" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "mouse_id" integer);

CREATE TABLE "prisoners" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "ship_id" integer);

CREATE INDEX "index_prisoners_on_ship_id" ON "prisoners" ("ship_id");

CREATE TABLE "sinks" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "kitchen_id" integer);

CREATE INDEX "index_sinks_on_kitchen_id" ON "sinks" ("kitchen_id");

CREATE TABLE "shop_accounts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "customer_id" integer, "customer_carrier_id" integer);

CREATE INDEX "index_shop_accounts_on_customer_id" ON "shop_accounts" ("customer_id");

CREATE INDEX "index_shop_accounts_on_customer_carrier_id" ON "shop_accounts" ("customer_carrier_id");

CREATE TABLE "speedometers" ("speedometer_id" varchar, "name" varchar, "dashboard_id" varchar);

CREATE TABLE "sponsors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "club_id" integer, "sponsorable_type" varchar, "sponsorable_id" integer, "sponsor_type" varchar, "sponsor_id" integer);

CREATE TABLE "string_key_objects" ("id" varchar NOT NULL, "name" varchar, "lock_version" integer DEFAULT 0 NOT NULL);

CREATE UNIQUE INDEX "index_string_key_objects_on_id" ON "string_key_objects" ("id");

CREATE TABLE "subscribers" ("nick" varchar NOT NULL, "name" varchar, "id" integer, "books_count" integer DEFAULT 0 NOT NULL, "update_count" integer DEFAULT 0 NOT NULL);

CREATE UNIQUE INDEX "index_subscribers_on_nick" ON "subscribers" ("nick");

CREATE TABLE "subscriptions" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "subscriber_id" varchar, "book_id" integer);

CREATE TABLE "tags" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "taggings_count" integer DEFAULT 0);

CREATE TABLE "taggings" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "tag_id" integer, "super_tag_id" integer, "taggable_type" varchar, "taggable_id" integer, "comment" varchar, "type" varchar);

CREATE TABLE "tasks" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "starting" datetime(6), "ending" datetime(6));

CREATE TABLE "topics" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar(250), "author_name" varchar, "author_email_address" varchar, "written_on" datetime(6), "bonus_time" time, "last_read" date, "content" text, "important" text, "binary_content" blob, "approved" boolean DEFAULT TRUE, "replies_count" integer DEFAULT 0, "unique_replies_count" integer DEFAULT 0, "parent_id" integer, "parent_title" varchar, "type" varchar, "group" varchar, "created_at" datetime(6), "updated_at" datetime(6));

CREATE INDEX "index_topics_on_author_name_and_title" ON "topics" ("author_name", "title");

CREATE TABLE "toys" ("toy_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "pet_id" integer, "integer" integer, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "traffic_lights" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "location" varchar, "state" varchar, "long_state" text NOT NULL, "created_at" datetime(6), "updated_at" datetime(6));

CREATE TABLE "translations" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "locale" varchar NOT NULL, "key" varchar NOT NULL, "value" varchar NOT NULL, "attachment_id" integer);

CREATE INDEX "index_translations_on_attachment_id" ON "translations" ("attachment_id");

CREATE TABLE "tuning_pegs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "guitar_id" integer, "pitch" float);

CREATE TABLE "tires" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "car_id" integer);

CREATE TABLE "unused_destroy_asyncs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "unused_belongs_to" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "unused_destroy_async_id" integer);

CREATE INDEX "index_unused_belongs_to_on_unused_destroy_async_id" ON "unused_belongs_to" ("unused_destroy_async_id");

CREATE TABLE "variants" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "product_id" integer, "name" varchar);

CREATE INDEX "index_variants_on_product_id" ON "variants" ("product_id");

CREATE TABLE "vertices" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "label" varchar);

CREATE TABLE "warehouse-things" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "value" integer);

CREATE TABLE "circles" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "squares" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "triangles" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "non_poly_ones" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "non_poly_twos" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "humans" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "faces" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "description" varchar, "human_id" integer, "polymorphic_human_id" integer, "polymorphic_human_type" varchar, "poly_human_without_inverse_id" integer, "poly_human_without_inverse_type" varchar, "puzzled_polymorphic_human_id" integer, "puzzled_polymorphic_human_type" varchar, "super_human_type" varchar, "super_human_id" integer);

CREATE TABLE "interests" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "topic" varchar, "human_id" integer, "polymorphic_human_id" integer, "polymorphic_human_type" varchar, "zine_id" integer);

CREATE TABLE "zines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar);

CREATE TABLE "strict_zines" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "title" varchar);

CREATE TABLE "wheels" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "size" integer, "wheelable_type" varchar, "wheelable_id" integer);

CREATE INDEX "index_wheels_on_wheelable" ON "wheels" ("wheelable_type", "wheelable_id");

CREATE TABLE "countries" ("country_id" varchar NOT NULL PRIMARY KEY, "name" varchar);

CREATE TABLE "treaties" ("treaty_id" varchar NOT NULL PRIMARY KEY, "name" varchar);

CREATE TABLE "countries_treaties" ("country_id" varchar NOT NULL, "treaty_id" varchar NOT NULL, PRIMARY KEY ("country_id", "treaty_id"));

CREATE TABLE "liquid" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "molecules" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "liquid_id" integer, "name" varchar);

CREATE TABLE "electrons" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "molecule_id" integer, "name" varchar);

CREATE TABLE "weirds" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "a$b" varchar, "なまえ" varchar, "from" varchar);

CREATE TABLE "nodes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "tree_id" integer, "parent_id" integer, "name" varchar, "updated_at" datetime(6));

CREATE TABLE "trees" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar, "updated_at" datetime(6));

CREATE TABLE "hotels" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "departments" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "hotel_id" integer);

CREATE TABLE "cake_designers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "drink_designers" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar);

CREATE TABLE "chefs" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "employable_id" integer, "employable_type" varchar, "department_id" integer, "employable_list_type" varchar, "employable_list_id" integer, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "recipes" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "chef_id" integer, "hotel_id" integer);

CREATE TABLE "recipients" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "message_id" integer, "email_address" varchar);

CREATE TABLE "records" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "fk_test_has_pk" ("pk_id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "fk_test_has_fk" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "fk_id" integer NOT NULL, CONSTRAINT "fk_name"
FOREIGN KEY ("fk_id")
  REFERENCES "fk_test_has_pk" ("pk_id")
);

CREATE INDEX "index_fk_test_has_fk_on_fk_id" ON "fk_test_has_fk" ("fk_id");

CREATE TABLE "fk_object_to_point_tos" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL);

CREATE TABLE "fk_pointing_to_non_existent_objects" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "fk_object_to_point_to_id" integer NOT NULL, CONSTRAINT "fk_that_will_be_broken"
FOREIGN KEY ("fk_object_to_point_to_id")
  REFERENCES "fk_object_to_point_tos" ("id")
);

CREATE TABLE "overloaded_types" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "overloaded_float" float DEFAULT 500.0, "unoverloaded_float" float, "overloaded_string_with_limit" varchar(255), "string_with_default" varchar DEFAULT 'the original default', "inferred_string" varchar(255), "overloaded_boolean" boolean DEFAULT FALSE, "starts_at" datetime(6), "ends_at" datetime(6));

CREATE TABLE "users" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "token" varchar, "auth_token" varchar, "password_digest" varchar, "recovery_password_digest" varchar, "created_at" datetime(6), "updated_at" datetime(6));

CREATE TABLE "user_comments_counts" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "comments_count" integer DEFAULT 0);

CREATE TABLE "test_with_keyword_column_name" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "desc" varchar);

CREATE TABLE "non_primary_keys" ("id" integer, "created_at" datetime(6));

CREATE TABLE "toooooooooooooooooooooooooooooooooo_long_table_names" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "toooooooo_long_a_id" bigint NOT NULL, "toooooooo_long_b_id" bigint NOT NULL);

CREATE TABLE "schema_migrations" ("version" varchar NOT NULL PRIMARY KEY);

CREATE TABLE "ar_internal_metadata" ("key" varchar NOT NULL PRIMARY KEY, "value" varchar, "created_at" datetime(6) NOT NULL, "updated_at" datetime(6) NOT NULL);

CREATE TABLE "defaults" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "random_number" integer DEFAULT (ABS(RANDOM())), "ruby_on_rails" varchar DEFAULT ('Ruby ' || 'on ' || 'Rails'), "modified_date" date DEFAULT CURRENT_DATE, "modified_date_function" date DEFAULT (DATE('now')), "fixed_date" date DEFAULT '2004-01-01', "modified_time" datetime(6) DEFAULT CURRENT_TIMESTAMP, "modified_time_without_precision" datetime DEFAULT CURRENT_TIMESTAMP, "modified_time_with_precision_0" datetime(0) DEFAULT CURRENT_TIMESTAMP, "modified_time_function" datetime(6) DEFAULT (DATETIME('now')), "fixed_time" datetime(6) DEFAULT '2004-01-01 00:00:00', "char1" char(1) DEFAULT 'Y', "char2" varchar(50) DEFAULT 'a varchar field', "char3" text DEFAULT 'a text field', "multiline_default" text DEFAULT '--- []

');

-- arunit2 tables (Rails' second test database; `dogs` omitted: it clashes with the main `dogs`)

CREATE TABLE "courses" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL, "college_id" integer);

CREATE INDEX "index_courses_on_college_id" ON "courses" ("college_id");

CREATE TABLE "colleges" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL);

CREATE TABLE "professors" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "name" varchar NOT NULL);

CREATE TABLE "courses_professors" ("course_id" integer, "professor_id" integer);

CREATE INDEX "index_courses_professors_on_course_id" ON "courses_professors" ("course_id");

CREATE INDEX "index_courses_professors_on_professor_id" ON "courses_professors" ("professor_id");
