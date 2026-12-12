-- Rails test schema (activerecord/test/schema/schema.rb + postgresql specific schema)
-- loaded by Rails 8.1.4.1 on postgresql; produced by loco-orm-conformance/oracle/bin/dump.rb

SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

--
-- Name: pgcrypto; Type: EXTENSION; Schema: -; Owner: -
--

CREATE EXTENSION IF NOT EXISTS pgcrypto WITH SCHEMA public;


--
-- Name: EXTENSION pgcrypto; Type: COMMENT; Schema: -; Owner: -
--

COMMENT ON EXTENSION pgcrypto IS 'cryptographic functions';


--
-- Name: uuid-ossp; Type: EXTENSION; Schema: -; Owner: -
--

CREATE EXTENSION IF NOT EXISTS "uuid-ossp" WITH SCHEMA public;


--
-- Name: EXTENSION "uuid-ossp"; Type: COMMENT; Schema: -; Owner: -
--

COMMENT ON EXTENSION "uuid-ossp" IS 'generate universally unique identifiers (UUIDs)';


--
-- Name: partitioned_insert_trigger(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.partitioned_insert_trigger() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
    BEGIN
      INSERT INTO postgresql_partitioned_table VALUES (NEW.*);
      RETURN NULL;
    END;
    $$;


--
-- Name: populate_column(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.populate_column() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
  max_value INTEGER;
BEGIN
    SELECT MAX(id) INTO max_value FROM pk_autopopulated_by_a_trigger_records;
    NEW.id = COALESCE(max_value, 0) + 1;
    RETURN NEW;
END;
$$;


SET default_tablespace = '';

SET default_table_access_method = heap;

--
-- Name: 1_need_quoting; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."1_need_quoting" (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: 1_need_quoting_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public."1_need_quoting_id_seq"
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: 1_need_quoting_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public."1_need_quoting_id_seq" OWNED BY public."1_need_quoting".id;


--
-- Name: CamelCase; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."CamelCase" (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: CamelCase_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public."CamelCase_id_seq"
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: CamelCase_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public."CamelCase_id_seq" OWNED BY public."CamelCase".id;


--
-- Name: accounts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.accounts (
    id bigint NOT NULL,
    firm_id bigint,
    firm_name character varying,
    credit_limit integer,
    status character varying,
    aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa integer,
    updated_at timestamp(6) without time zone
);


--
-- Name: accounts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.accounts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: accounts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.accounts_id_seq OWNED BY public.accounts.id;


--
-- Name: admin_accounts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.admin_accounts (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: admin_accounts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.admin_accounts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: admin_accounts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.admin_accounts_id_seq OWNED BY public.admin_accounts.id;


--
-- Name: admin_user_jsons; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.admin_user_jsons (
    id bigint NOT NULL,
    name character varying,
    settings character varying(1024),
    parent character varying(1024),
    spouse character varying(1024),
    configs character varying(1024),
    preferences character varying(1024) DEFAULT ''::character varying,
    json_data character varying(1024),
    json_data_empty character varying(1024) DEFAULT ''::character varying,
    params text,
    account_id bigint
);


--
-- Name: admin_user_jsons_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.admin_user_jsons_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: admin_user_jsons_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.admin_user_jsons_id_seq OWNED BY public.admin_user_jsons.id;


--
-- Name: admin_users; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.admin_users (
    id bigint NOT NULL,
    name character varying,
    settings character varying(1024),
    parent character varying(1024),
    spouse character varying(1024),
    configs character varying(1024),
    preferences character varying(1024) DEFAULT ''::character varying,
    json_data character varying(1024),
    json_data_empty character varying(1024) DEFAULT ''::character varying,
    params text,
    account_id bigint,
    json_options json
);


--
-- Name: admin_users_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.admin_users_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: admin_users_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.admin_users_id_seq OWNED BY public.admin_users.id;


--
-- Name: aircraft; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.aircraft (
    id bigint NOT NULL,
    name character varying,
    wheels_count integer DEFAULT 0 NOT NULL,
    wheels_owned_at timestamp(6) without time zone,
    manufactured_at timestamp without time zone DEFAULT CURRENT_TIMESTAMP
);


--
-- Name: aircraft_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.aircraft_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: aircraft_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.aircraft_id_seq OWNED BY public.aircraft.id;


--
-- Name: ar_internal_metadata; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ar_internal_metadata (
    key character varying NOT NULL,
    value character varying,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: articles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.articles (
    id bigint NOT NULL
);


--
-- Name: articles_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.articles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: articles_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.articles_id_seq OWNED BY public.articles.id;


--
-- Name: articles_magazines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.articles_magazines (
    id bigint NOT NULL,
    article_id bigint,
    magazine_id bigint
);


--
-- Name: articles_magazines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.articles_magazines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: articles_magazines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.articles_magazines_id_seq OWNED BY public.articles_magazines.id;


--
-- Name: articles_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.articles_tags (
    id bigint NOT NULL,
    article_id bigint,
    tag_id bigint
);


--
-- Name: articles_tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.articles_tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: articles_tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.articles_tags_id_seq OWNED BY public.articles_tags.id;


--
-- Name: attachments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attachments (
    id bigint NOT NULL,
    record_type character varying NOT NULL,
    record_id bigint NOT NULL
);


--
-- Name: attachments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.attachments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: attachments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.attachments_id_seq OWNED BY public.attachments.id;


--
-- Name: audit_logs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.audit_logs (
    id bigint NOT NULL,
    message character varying NOT NULL,
    developer_id integer NOT NULL,
    unvalidated_developer_id integer
);


--
-- Name: audit_logs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.audit_logs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: audit_logs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.audit_logs_id_seq OWNED BY public.audit_logs.id;


--
-- Name: author_addresses; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.author_addresses (
    id bigint NOT NULL
);


--
-- Name: author_addresses_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.author_addresses_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: author_addresses_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.author_addresses_id_seq OWNED BY public.author_addresses.id;


--
-- Name: author_favorites; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.author_favorites (
    id bigint NOT NULL,
    author_id integer,
    favorite_author_id integer
);


--
-- Name: author_favorites_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.author_favorites_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: author_favorites_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.author_favorites_id_seq OWNED BY public.author_favorites.id;


--
-- Name: authors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.authors (
    id bigint NOT NULL,
    name character varying NOT NULL,
    author_address_id bigint,
    author_address_extra_id bigint,
    organization_id character varying,
    owned_essay_id character varying,
    published_author_id integer
);


--
-- Name: authors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.authors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: authors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.authors_id_seq OWNED BY public.authors.id;


--
-- Name: auto_id_tests; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.auto_id_tests (
    value integer,
    published_at timestamp without time zone DEFAULT CURRENT_TIMESTAMP,
    auto_id bigint NOT NULL
);


--
-- Name: auto_id_tests_auto_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.auto_id_tests_auto_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: auto_id_tests_auto_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.auto_id_tests_auto_id_seq OWNED BY public.auto_id_tests.auto_id;


--
-- Name: bigint_array; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.bigint_array (
    id bigint NOT NULL,
    big_int_data_points bigint[],
    decimal_array_default numeric[] DEFAULT '{1.23,3.45}'::numeric[]
);


--
-- Name: bigint_array_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.bigint_array_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: bigint_array_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.bigint_array_id_seq OWNED BY public.bigint_array.id;


--
-- Name: binaries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.binaries (
    id bigint NOT NULL,
    name character varying,
    data bytea,
    short_data bytea,
    blob_data bytea
);


--
-- Name: binaries_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.binaries_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: binaries_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.binaries_id_seq OWNED BY public.binaries.id;


--
-- Name: birds; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.birds (
    id bigint NOT NULL,
    name character varying,
    color character varying,
    pirate_id integer
);


--
-- Name: birds_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.birds_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: birds_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.birds_id_seq OWNED BY public.birds.id;


--
-- Name: book_identifiers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.book_identifiers (
    id integer NOT NULL,
    book_id bigint,
    id_type character varying NOT NULL,
    id_value character varying NOT NULL
);


--
-- Name: book_identifiers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.book_identifiers_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: book_identifiers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.book_identifiers_id_seq OWNED BY public.book_identifiers.id;


--
-- Name: books; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.books (
    id integer NOT NULL,
    author_id bigint,
    format character varying,
    format_record_id integer,
    format_record_type character varying,
    name character varying,
    status integer DEFAULT 0,
    last_read integer DEFAULT 0,
    nullable_status integer,
    language integer DEFAULT 0,
    author_visibility integer DEFAULT 0,
    illustrator_visibility integer DEFAULT 0,
    font_size integer DEFAULT 0,
    difficulty integer DEFAULT 0,
    rating double precision,
    cover character varying DEFAULT 'hard'::character varying,
    symbol_status character varying DEFAULT 'proposed'::character varying,
    isbn character varying,
    external_id character varying,
    original_name character varying,
    published_on timestamp(6) without time zone,
    boolean_status boolean,
    tags_count integer DEFAULT 0,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone,
    updated_on date
);


--
-- Name: books_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.books_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: books_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.books_id_seq OWNED BY public.books.id;


--
-- Name: booleans; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.booleans (
    id bigint NOT NULL,
    value boolean,
    has_fun boolean DEFAULT false NOT NULL
);


--
-- Name: booleans_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.booleans_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: booleans_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.booleans_id_seq OWNED BY public.booleans.id;


--
-- Name: branches; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.branches (
    id bigint NOT NULL,
    branch_id bigint
);


--
-- Name: branches_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.branches_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: branches_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.branches_id_seq OWNED BY public.branches.id;


--
-- Name: bulbs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.bulbs (
    "ID" bigint NOT NULL,
    car_id integer,
    name character varying,
    frickinawesome boolean DEFAULT false,
    color character varying
);


--
-- Name: bulbs_ID_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public."bulbs_ID_seq"
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: bulbs_ID_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public."bulbs_ID_seq" OWNED BY public.bulbs."ID";


--
-- Name: cake_designers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cake_designers (
    id bigint NOT NULL
);


--
-- Name: cake_designers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cake_designers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cake_designers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cake_designers_id_seq OWNED BY public.cake_designers.id;


--
-- Name: carriers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.carriers (
    id bigint NOT NULL
);


--
-- Name: carriers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.carriers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: carriers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.carriers_id_seq OWNED BY public.carriers.id;


--
-- Name: cars; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cars (
    id bigint NOT NULL,
    person_id bigint,
    name character varying,
    engines_count integer,
    wheels_count integer DEFAULT 0 NOT NULL,
    wheels_owned_at timestamp(6) without time zone,
    bulbs_count integer,
    custom_tires_count integer,
    lock_version integer DEFAULT 0 NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: cars_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cars_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cars_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cars_id_seq OWNED BY public.cars.id;


--
-- Name: carts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.carts (
    id bigint NOT NULL,
    shop_id bigint NOT NULL,
    title character varying
);


--
-- Name: categories; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.categories (
    id bigint NOT NULL,
    name character varying NOT NULL,
    type character varying,
    categorizations_count integer
);


--
-- Name: categories_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.categories_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: categories_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.categories_id_seq OWNED BY public.categories.id;


--
-- Name: categories_posts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.categories_posts (
    id bigint NOT NULL,
    category_id integer NOT NULL,
    post_id integer NOT NULL
);


--
-- Name: categories_posts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.categories_posts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: categories_posts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.categories_posts_id_seq OWNED BY public.categories_posts.id;


--
-- Name: categorizations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.categorizations (
    id bigint NOT NULL,
    category_id integer,
    named_category_name character varying,
    post_id integer,
    author_id integer,
    special boolean
);


--
-- Name: categorizations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.categorizations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: categorizations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.categorizations_id_seq OWNED BY public.categorizations.id;


--
-- Name: chat_messages; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.chat_messages (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    content text
);


--
-- Name: chat_messages_custom_pk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.chat_messages_custom_pk (
    message_id uuid DEFAULT public.uuid_generate_v4() NOT NULL,
    content text
);


--
-- Name: chefs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.chefs (
    id bigint NOT NULL,
    employable_id integer,
    employable_type character varying,
    department_id integer,
    employable_list_type character varying,
    employable_list_id integer,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: chefs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.chefs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: chefs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.chefs_id_seq OWNED BY public.chefs.id;


--
-- Name: circles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.circles (
    id bigint NOT NULL
);


--
-- Name: circles_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.circles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: circles_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.circles_id_seq OWNED BY public.circles.id;


--
-- Name: citations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.citations (
    id bigint NOT NULL,
    book1_id bigint,
    book2_id bigint,
    citation_id bigint
);


--
-- Name: citations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.citations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: citations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.citations_id_seq OWNED BY public.citations.id;


--
-- Name: clothing_items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.clothing_items (
    id bigint NOT NULL,
    clothing_type character varying,
    color character varying,
    type character varying,
    size character varying,
    description text
);


--
-- Name: clothing_items_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.clothing_items_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: clothing_items_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.clothing_items_id_seq OWNED BY public.clothing_items.id;


--
-- Name: clubs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.clubs (
    id bigint NOT NULL,
    name character varying,
    category_id integer
);


--
-- Name: clubs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.clubs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: clubs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.clubs_id_seq OWNED BY public.clubs.id;


--
-- Name: cold_jokes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cold_jokes (
    id bigint NOT NULL,
    cold_name character varying
);


--
-- Name: cold_jokes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cold_jokes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cold_jokes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cold_jokes_id_seq OWNED BY public.cold_jokes.id;


--
-- Name: collections; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.collections (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: collections_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.collections_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: collections_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.collections_id_seq OWNED BY public.collections.id;


--
-- Name: colnametests; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.colnametests (
    id bigint NOT NULL,
    "references" integer NOT NULL
);


--
-- Name: colnametests_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.colnametests_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: colnametests_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.colnametests_id_seq OWNED BY public.colnametests.id;


--
-- Name: columns; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.columns (
    id bigint NOT NULL,
    record_id bigint
);


--
-- Name: columns_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.columns_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: columns_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.columns_id_seq OWNED BY public.columns.id;


--
-- Name: comment_overlapping_counter_caches; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.comment_overlapping_counter_caches (
    id bigint NOT NULL,
    user_comments_count_id integer,
    post_comments_count_id integer,
    commentable_type character varying,
    commentable_id bigint
);


--
-- Name: comment_overlapping_counter_caches_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.comment_overlapping_counter_caches_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: comment_overlapping_counter_caches_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.comment_overlapping_counter_caches_id_seq OWNED BY public.comment_overlapping_counter_caches.id;


--
-- Name: comments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.comments (
    id bigint NOT NULL,
    post_id integer NOT NULL,
    body text NOT NULL,
    type character varying,
    label integer DEFAULT 0,
    tags_count integer DEFAULT 0,
    children_count integer DEFAULT 0,
    parent_id integer,
    author_type character varying,
    author_id bigint,
    resource_id character varying,
    resource_type character varying,
    origin_id integer,
    origin_type character varying,
    developer_id integer,
    updated_at timestamp(6) without time zone,
    deleted_at timestamp(6) without time zone,
    comments integer,
    company integer
);


--
-- Name: comments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.comments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: comments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.comments_id_seq OWNED BY public.comments.id;


--
-- Name: companies; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.companies (
    id bigint NOT NULL,
    type character varying,
    firm_id bigint,
    firm_name character varying,
    name character varying,
    client_of bigint,
    rating bigint DEFAULT 1,
    account_id integer,
    description character varying DEFAULT ''::character varying,
    status integer DEFAULT 0
);


--
-- Name: companies_nonstd_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.companies_nonstd_seq
    START WITH 101
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: companies_nonstd_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.companies_nonstd_seq OWNED BY public.companies.id;


--
-- Name: computers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.computers (
    id bigint NOT NULL,
    system character varying,
    developer integer NOT NULL,
    "extendedWarranty" integer NOT NULL,
    timezone integer,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: computers_developers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.computers_developers (
    computer_id bigint,
    developer_id bigint,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: computers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.computers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: computers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.computers_id_seq OWNED BY public.computers.id;


--
-- Name: content; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.content (
    id bigint NOT NULL,
    title character varying,
    book_id bigint,
    book_destroy_async_id bigint
);


--
-- Name: content_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.content_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: content_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.content_id_seq OWNED BY public.content.id;


--
-- Name: content_positions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.content_positions (
    id bigint NOT NULL,
    content_id integer
);


--
-- Name: content_positions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.content_positions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: content_positions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.content_positions_id_seq OWNED BY public.content_positions.id;


--
-- Name: contracts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.contracts (
    id bigint NOT NULL,
    developer_id bigint,
    company_id bigint,
    metadata character varying,
    count integer
);


--
-- Name: contracts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.contracts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: contracts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.contracts_id_seq OWNED BY public.contracts.id;


--
-- Name: countries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.countries (
    country_id character varying NOT NULL,
    name character varying
);


--
-- Name: countries_treaties; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.countries_treaties (
    country_id character varying NOT NULL,
    treaty_id character varying NOT NULL
);


--
-- Name: cpk_authors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_authors (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: cpk_authors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_authors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_authors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_authors_id_seq OWNED BY public.cpk_authors.id;


--
-- Name: cpk_books; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_books (
    author_id integer NOT NULL,
    id integer NOT NULL,
    title character varying,
    revision integer,
    order_id integer,
    shop_id integer
);


--
-- Name: cpk_car_reviews; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_car_reviews (
    id bigint NOT NULL,
    car_make character varying NOT NULL,
    car_model character varying NOT NULL,
    comment text,
    rating integer
);


--
-- Name: cpk_car_reviews_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_car_reviews_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_car_reviews_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_car_reviews_id_seq OWNED BY public.cpk_car_reviews.id;


--
-- Name: cpk_cars; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_cars (
    make character varying NOT NULL,
    model character varying NOT NULL
);


--
-- Name: cpk_chapters; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_chapters (
    author_id integer NOT NULL,
    id integer NOT NULL,
    book_id integer,
    title character varying
);


--
-- Name: cpk_comments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_comments (
    id bigint NOT NULL,
    commentable_title character varying,
    commentable_author character varying,
    commentable_type character varying,
    text text
);


--
-- Name: cpk_comments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_comments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_comments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_comments_id_seq OWNED BY public.cpk_comments.id;


--
-- Name: cpk_order_agreements; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_order_agreements (
    id bigint NOT NULL,
    order_id integer,
    signature character varying
);


--
-- Name: cpk_order_agreements_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_order_agreements_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_order_agreements_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_order_agreements_id_seq OWNED BY public.cpk_order_agreements.id;


--
-- Name: cpk_order_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_order_tags (
    order_id integer NOT NULL,
    tag_id integer NOT NULL,
    attached_by character varying,
    attached_reason character varying
);


--
-- Name: cpk_orders; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_orders (
    id bigint NOT NULL,
    shop_id integer,
    status character varying,
    books_count integer DEFAULT 0,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: cpk_orders_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_orders_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_orders_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_orders_id_seq OWNED BY public.cpk_orders.id;


--
-- Name: cpk_postgresql_identity_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_postgresql_identity_table (
    another_id integer NOT NULL,
    id integer NOT NULL
);


--
-- Name: cpk_postgresql_identity_table_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.cpk_postgresql_identity_table ALTER COLUMN id ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.cpk_postgresql_identity_table_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: cpk_posts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_posts (
    title character varying NOT NULL,
    author character varying NOT NULL
);


--
-- Name: cpk_posts_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_posts_tags (
    id bigint NOT NULL,
    post_title character varying,
    post_author character varying,
    tag_id integer
);


--
-- Name: cpk_posts_tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_posts_tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_posts_tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_posts_tags_id_seq OWNED BY public.cpk_posts_tags.id;


--
-- Name: cpk_reviews; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_reviews (
    id bigint NOT NULL,
    author_id integer,
    number integer,
    rating integer,
    comment character varying
);


--
-- Name: cpk_reviews_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_reviews_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_reviews_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_reviews_id_seq OWNED BY public.cpk_reviews.id;


--
-- Name: cpk_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cpk_tags (
    id bigint NOT NULL,
    name character varying NOT NULL
);


--
-- Name: cpk_tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.cpk_tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: cpk_tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.cpk_tags_id_seq OWNED BY public.cpk_tags.id;


--
-- Name: customer_carriers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.customer_carriers (
    id bigint NOT NULL,
    customer_id bigint,
    carrier_id bigint
);


--
-- Name: customer_carriers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.customer_carriers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: customer_carriers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.customer_carriers_id_seq OWNED BY public.customer_carriers.id;


--
-- Name: customers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.customers (
    id bigint NOT NULL,
    name character varying,
    balance integer DEFAULT 0,
    address_street character varying,
    address_city character varying,
    address_country character varying,
    gps_location character varying
);


--
-- Name: customers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.customers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: customers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.customers_id_seq OWNED BY public.customers.id;


--
-- Name: dashboards; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dashboards (
    dashboard_id character varying,
    name character varying
);


--
-- Name: defaults; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.defaults (
    id bigint NOT NULL,
    virtual_stored_number integer GENERATED ALWAYS AS ((random_number * 10)) STORED,
    random_number integer DEFAULT (random() * (100)::double precision),
    ruby_on_rails character varying DEFAULT concat('Ruby ', 'on ', 'Rails'),
    modified_date date DEFAULT CURRENT_DATE,
    modified_date_function date DEFAULT now(),
    fixed_date date DEFAULT '2004-01-01'::date,
    modified_time timestamp(6) without time zone DEFAULT CURRENT_TIMESTAMP,
    modified_time_without_precision timestamp without time zone DEFAULT CURRENT_TIMESTAMP,
    modified_time_with_precision_0 timestamp(0) without time zone DEFAULT CURRENT_TIMESTAMP,
    modified_time_function timestamp(6) without time zone DEFAULT now(),
    fixed_time timestamp(6) without time zone DEFAULT '2004-01-01 00:00:00'::timestamp without time zone,
    fixed_time_with_time_zone timestamp with time zone DEFAULT '2004-01-01 00:00:00+00'::timestamp with time zone,
    char1 character(1) DEFAULT 'Y'::bpchar,
    char2 character varying(50) DEFAULT 'a varchar field'::character varying,
    char3 text DEFAULT 'a text field'::text,
    bigint_default bigint DEFAULT (0)::bigint,
    binary_default_function bytea DEFAULT convert_to('A'::text, 'UTF8'::name),
    multiline_default text DEFAULT '--- []

'::text
);


--
-- Name: defaults_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.defaults_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: defaults_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.defaults_id_seq OWNED BY public.defaults.id;


--
-- Name: departments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.departments (
    id bigint NOT NULL,
    hotel_id integer
);


--
-- Name: departments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.departments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: departments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.departments_id_seq OWNED BY public.departments.id;


--
-- Name: destroy_async_parent_soft_deletes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.destroy_async_parent_soft_deletes (
    id bigint NOT NULL,
    tags_count integer DEFAULT 0,
    deleted boolean
);


--
-- Name: destroy_async_parent_soft_deletes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.destroy_async_parent_soft_deletes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: destroy_async_parent_soft_deletes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.destroy_async_parent_soft_deletes_id_seq OWNED BY public.destroy_async_parent_soft_deletes.id;


--
-- Name: destroy_async_parents; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.destroy_async_parents (
    parent_id bigint NOT NULL,
    name character varying,
    tags_count integer DEFAULT 0
);


--
-- Name: destroy_async_parents_parent_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.destroy_async_parents_parent_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: destroy_async_parents_parent_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.destroy_async_parents_parent_id_seq OWNED BY public.destroy_async_parents.parent_id;


--
-- Name: developers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.developers (
    id bigint NOT NULL,
    name character varying,
    first_name character varying,
    salary integer DEFAULT 70000,
    firm_id bigint,
    mentor_id integer,
    legacy_created_at timestamp(6) without time zone,
    legacy_updated_at timestamp(6) without time zone,
    legacy_created_on timestamp(6) without time zone,
    legacy_updated_on timestamp(6) without time zone
);


--
-- Name: developers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.developers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: developers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.developers_id_seq OWNED BY public.developers.id;


--
-- Name: developers_projects; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.developers_projects (
    developer_id integer NOT NULL,
    project_id integer NOT NULL,
    joined_on date,
    access_level integer DEFAULT 1
);


--
-- Name: discounts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.discounts (
    id bigint NOT NULL,
    amount integer
);


--
-- Name: discounts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.discounts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: discounts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.discounts_id_seq OWNED BY public.discounts.id;


--
-- Name: dl_keyed_belongs_to_soft_deletes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_belongs_to_soft_deletes (
    id bigint NOT NULL,
    destroy_async_parent_soft_delete_id bigint,
    deleted boolean
);


--
-- Name: dl_keyed_belongs_to_soft_deletes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_belongs_to_soft_deletes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_belongs_to_soft_deletes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_belongs_to_soft_deletes_id_seq OWNED BY public.dl_keyed_belongs_to_soft_deletes.id;


--
-- Name: dl_keyed_belongs_tos; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_belongs_tos (
    belongs_key bigint NOT NULL,
    destroy_async_parent_id bigint
);


--
-- Name: dl_keyed_belongs_tos_belongs_key_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_belongs_tos_belongs_key_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_belongs_tos_belongs_key_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_belongs_tos_belongs_key_seq OWNED BY public.dl_keyed_belongs_tos.belongs_key;


--
-- Name: dl_keyed_has_manies; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_has_manies (
    many_key bigint NOT NULL,
    destroy_async_parent_id bigint
);


--
-- Name: dl_keyed_has_manies_many_key_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_has_manies_many_key_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_has_manies_many_key_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_has_manies_many_key_seq OWNED BY public.dl_keyed_has_manies.many_key;


--
-- Name: dl_keyed_has_many_throughs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_has_many_throughs (
    through_key bigint NOT NULL
);


--
-- Name: dl_keyed_has_many_throughs_through_key_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_has_many_throughs_through_key_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_has_many_throughs_through_key_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_has_many_throughs_through_key_seq OWNED BY public.dl_keyed_has_many_throughs.through_key;


--
-- Name: dl_keyed_has_ones; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_has_ones (
    has_one_key bigint NOT NULL,
    destroy_async_parent_id bigint,
    destroy_async_parent_soft_delete_id bigint
);


--
-- Name: dl_keyed_has_ones_has_one_key_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_has_ones_has_one_key_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_has_ones_has_one_key_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_has_ones_has_one_key_seq OWNED BY public.dl_keyed_has_ones.has_one_key;


--
-- Name: dl_keyed_joins; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dl_keyed_joins (
    joins_key bigint NOT NULL,
    destroy_async_parent_id bigint,
    dl_keyed_has_many_through_id bigint
);


--
-- Name: dl_keyed_joins_joins_key_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dl_keyed_joins_joins_key_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dl_keyed_joins_joins_key_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dl_keyed_joins_joins_key_seq OWNED BY public.dl_keyed_joins.joins_key;


--
-- Name: dog_lovers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dog_lovers (
    id bigint NOT NULL,
    trained_dogs_count integer DEFAULT 0,
    bred_dogs_count integer DEFAULT 0,
    dogs_count integer DEFAULT 0
);


--
-- Name: dog_lovers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dog_lovers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dog_lovers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dog_lovers_id_seq OWNED BY public.dog_lovers.id;


--
-- Name: dogs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dogs (
    id bigint NOT NULL,
    trainer_id integer,
    breeder_id integer,
    dog_lover_id integer,
    alias character varying
);


--
-- Name: dogs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.dogs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: dogs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.dogs_id_seq OWNED BY public.dogs.id;


--
-- Name: doubloons; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.doubloons (
    id bigint NOT NULL,
    pirate_id integer,
    weight integer
);


--
-- Name: doubloons_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.doubloons_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: doubloons_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.doubloons_id_seq OWNED BY public.doubloons.id;


--
-- Name: drink_designers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.drink_designers (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: drink_designers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.drink_designers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: drink_designers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.drink_designers_id_seq OWNED BY public.drink_designers.id;


--
-- Name: edges; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.edges (
    source_id integer NOT NULL,
    sink_id integer NOT NULL
);


--
-- Name: editors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.editors (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: editors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.editors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: editors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.editors_id_seq OWNED BY public.editors.id;


--
-- Name: editorships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.editorships (
    id bigint NOT NULL,
    publication_id character varying,
    editor_id character varying
);


--
-- Name: editorships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.editorships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: editorships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.editorships_id_seq OWNED BY public.editorships.id;


--
-- Name: electrons; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.electrons (
    id bigint NOT NULL,
    molecule_id integer,
    name character varying
);


--
-- Name: electrons_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.electrons_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: electrons_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.electrons_id_seq OWNED BY public.electrons.id;


--
-- Name: encrypted_books; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.encrypted_books (
    id integer NOT NULL,
    author_id bigint,
    format character varying,
    name character varying(1024) DEFAULT '<untitled>'::character varying,
    original_name character varying,
    logo bytea,
    metadata json,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: encrypted_books_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.encrypted_books_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: encrypted_books_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.encrypted_books_id_seq OWNED BY public.encrypted_books.id;


--
-- Name: engines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.engines (
    id bigint NOT NULL,
    car_id bigint
);


--
-- Name: engines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.engines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: engines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.engines_id_seq OWNED BY public.engines.id;


--
-- Name: enrollments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.enrollments (
    id bigint NOT NULL,
    program_id integer,
    member_id integer
);


--
-- Name: enrollments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.enrollments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: enrollments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.enrollments_id_seq OWNED BY public.enrollments.id;


--
-- Name: entrants; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.entrants (
    id bigint NOT NULL,
    name character varying NOT NULL,
    course_id integer NOT NULL
);


--
-- Name: entrants_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.entrants_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: entrants_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.entrants_id_seq OWNED BY public.entrants.id;


--
-- Name: entries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.entries (
    id bigint NOT NULL,
    entryable_type character varying NOT NULL,
    entryable_id integer NOT NULL,
    account_id integer NOT NULL,
    updated_at timestamp(6) without time zone
);


--
-- Name: entries_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.entries_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: entries_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.entries_id_seq OWNED BY public.entries.id;


--
-- Name: essays; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.essays (
    id bigint NOT NULL,
    type character varying,
    name character varying,
    writer_id character varying,
    writer_type character varying,
    category_id character varying,
    author_id character varying,
    book_id bigint
);


--
-- Name: essays_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.essays_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: essays_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.essays_id_seq OWNED BY public.essays.id;


--
-- Name: events; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.events (
    id bigint NOT NULL,
    title character varying(5)
);


--
-- Name: events_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.events_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: events_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.events_id_seq OWNED BY public.events.id;


--
-- Name: eyes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.eyes (
    id bigint NOT NULL
);


--
-- Name: eyes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.eyes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: eyes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.eyes_id_seq OWNED BY public.eyes.id;


--
-- Name: faces; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.faces (
    id bigint NOT NULL,
    description character varying,
    human_id integer,
    polymorphic_human_id integer,
    polymorphic_human_type character varying,
    poly_human_without_inverse_id integer,
    poly_human_without_inverse_type character varying,
    puzzled_polymorphic_human_id integer,
    puzzled_polymorphic_human_type character varying,
    super_human_type character varying,
    super_human_id bigint
);


--
-- Name: faces_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.faces_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: faces_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.faces_id_seq OWNED BY public.faces.id;


--
-- Name: families; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.families (
    id bigint NOT NULL
);


--
-- Name: families_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.families_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: families_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.families_id_seq OWNED BY public.families.id;


--
-- Name: family_trees; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.family_trees (
    id bigint NOT NULL,
    family_id bigint,
    member_id bigint,
    token character varying
);


--
-- Name: family_trees_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.family_trees_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: family_trees_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.family_trees_id_seq OWNED BY public.family_trees.id;


--
-- Name: fk_object_to_point_tos; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_object_to_point_tos (
    id bigint NOT NULL
);


--
-- Name: fk_object_to_point_tos_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.fk_object_to_point_tos_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: fk_object_to_point_tos_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.fk_object_to_point_tos_id_seq OWNED BY public.fk_object_to_point_tos.id;


--
-- Name: fk_pointing_to_non_existent_objects; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_pointing_to_non_existent_objects (
    id bigint NOT NULL,
    fk_object_to_point_to_id bigint NOT NULL
);


--
-- Name: fk_pointing_to_non_existent_objects_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.fk_pointing_to_non_existent_objects_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: fk_pointing_to_non_existent_objects_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.fk_pointing_to_non_existent_objects_id_seq OWNED BY public.fk_pointing_to_non_existent_objects.id;


--
-- Name: fk_test_has_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_test_has_fk (
    id bigint NOT NULL,
    fk_id bigint NOT NULL
);


--
-- Name: fk_test_has_fk_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.fk_test_has_fk_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: fk_test_has_fk_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.fk_test_has_fk_id_seq OWNED BY public.fk_test_has_fk.id;


--
-- Name: fk_test_has_pk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_test_has_pk (
    pk_id bigint NOT NULL
);


--
-- Name: fk_test_has_pk_pk_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.fk_test_has_pk_pk_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: fk_test_has_pk_pk_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.fk_test_has_pk_pk_id_seq OWNED BY public.fk_test_has_pk.pk_id;


--
-- Name: friendships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.friendships (
    id bigint NOT NULL,
    friend_id integer,
    follower_id integer
);


--
-- Name: friendships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.friendships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: friendships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.friendships_id_seq OWNED BY public.friendships.id;


--
-- Name: frogs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.frogs (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: frogs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.frogs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: frogs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.frogs_id_seq OWNED BY public.frogs.id;


--
-- Name: funny_jokes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.funny_jokes (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: funny_jokes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.funny_jokes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: funny_jokes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.funny_jokes_id_seq OWNED BY public.funny_jokes.id;


--
-- Name: goofy_string_id; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.goofy_string_id (
    id character varying NOT NULL,
    info character varying
);


--
-- Name: guids; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.guids (
    id bigint NOT NULL,
    key character varying
);


--
-- Name: guids_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.guids_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: guids_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.guids_id_seq OWNED BY public.guids.id;


--
-- Name: guitars; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.guitars (
    id bigint NOT NULL,
    color character varying
);


--
-- Name: guitars_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.guitars_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: guitars_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.guitars_id_seq OWNED BY public.guitars.id;


--
-- Name: hardbacks; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.hardbacks (
    id bigint NOT NULL
);


--
-- Name: hardbacks_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.hardbacks_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: hardbacks_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.hardbacks_id_seq OWNED BY public.hardbacks.id;


--
-- Name: having; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."having" (
    id bigint NOT NULL,
    "where" character varying
);


--
-- Name: having_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.having_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: having_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.having_id_seq OWNED BY public."having".id;


--
-- Name: hotels; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.hotels (
    id bigint NOT NULL
);


--
-- Name: hotels_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.hotels_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: hotels_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.hotels_id_seq OWNED BY public.hotels.id;


--
-- Name: humans; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.humans (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: humans_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.humans_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: humans_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.humans_id_seq OWNED BY public.humans.id;


--
-- Name: images; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.images (
    id bigint NOT NULL,
    imageable_identifier integer,
    imageable_class character varying
);


--
-- Name: images_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.images_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: images_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.images_id_seq OWNED BY public.images.id;


--
-- Name: inept_wizards; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.inept_wizards (
    id bigint NOT NULL,
    name character varying NOT NULL,
    city character varying NOT NULL,
    type character varying
);


--
-- Name: inept_wizards_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.inept_wizards_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: inept_wizards_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.inept_wizards_id_seq OWNED BY public.inept_wizards.id;


--
-- Name: integer_limits; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.integer_limits (
    id bigint NOT NULL,
    c_int_without_limit integer,
    c_int_1 smallint,
    c_int_2 smallint,
    c_int_3 integer,
    c_int_4 integer,
    c_int_5 bigint,
    c_int_6 bigint,
    c_int_7 bigint,
    c_int_8 bigint
);


--
-- Name: integer_limits_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.integer_limits_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: integer_limits_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.integer_limits_id_seq OWNED BY public.integer_limits.id;


--
-- Name: interests; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.interests (
    id bigint NOT NULL,
    topic character varying,
    human_id integer,
    polymorphic_human_id integer,
    polymorphic_human_type character varying,
    zine_id integer
);


--
-- Name: interests_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.interests_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: interests_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.interests_id_seq OWNED BY public.interests.id;


--
-- Name: invoices; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.invoices (
    id bigint NOT NULL,
    balance integer,
    updated_at timestamp(6) without time zone
);


--
-- Name: invoices_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.invoices_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: invoices_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.invoices_id_seq OWNED BY public.invoices.id;


--
-- Name: iris; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.iris (
    id bigint NOT NULL,
    eye_id bigint,
    color character varying
);


--
-- Name: iris_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.iris_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: iris_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.iris_id_seq OWNED BY public.iris.id;


--
-- Name: items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.items (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: items_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.items_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: items_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.items_id_seq OWNED BY public.items.id;


--
-- Name: jobs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.jobs (
    id bigint NOT NULL,
    ideal_reference_id integer
);


--
-- Name: jobs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.jobs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: jobs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.jobs_id_seq OWNED BY public.jobs.id;


--
-- Name: jobs_pool; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.jobs_pool (
    job_id bigint NOT NULL,
    user_id bigint NOT NULL
);


--
-- Name: keyboards; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.keyboards (
    key_number bigint NOT NULL,
    name character varying
);


--
-- Name: keyboards_key_number_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.keyboards_key_number_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: keyboards_key_number_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.keyboards_key_number_seq OWNED BY public.keyboards.key_number;


--
-- Name: kitchens; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.kitchens (
    id bigint NOT NULL
);


--
-- Name: kitchens_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.kitchens_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: kitchens_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.kitchens_id_seq OWNED BY public.kitchens.id;


--
-- Name: legacy_things; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.legacy_things (
    id bigint NOT NULL,
    tps_report_number integer,
    version integer DEFAULT 0 NOT NULL
);


--
-- Name: legacy_things_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.legacy_things_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: legacy_things_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.legacy_things_id_seq OWNED BY public.legacy_things.id;


--
-- Name: lessons; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lessons (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: lessons_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.lessons_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: lessons_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.lessons_id_seq OWNED BY public.lessons.id;


--
-- Name: lessons_students; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lessons_students (
    lesson_id bigint,
    student_id bigint
);


--
-- Name: limitless_fields; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.limitless_fields (
    id bigint NOT NULL,
    "binary" bytea,
    text text
);


--
-- Name: limitless_fields_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.limitless_fields_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: limitless_fields_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.limitless_fields_id_seq OWNED BY public.limitless_fields.id;


--
-- Name: line_item_discount_applications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.line_item_discount_applications (
    id bigint NOT NULL,
    line_item_id integer,
    discount_id integer
);


--
-- Name: line_item_discount_applications_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.line_item_discount_applications_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: line_item_discount_applications_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.line_item_discount_applications_id_seq OWNED BY public.line_item_discount_applications.id;


--
-- Name: line_items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.line_items (
    id bigint NOT NULL,
    invoice_id integer,
    amount integer
);


--
-- Name: line_items_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.line_items_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: line_items_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.line_items_id_seq OWNED BY public.line_items.id;


--
-- Name: lint_models; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lint_models (
    id bigint NOT NULL
);


--
-- Name: lint_models_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.lint_models_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: lint_models_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.lint_models_id_seq OWNED BY public.lint_models.id;


--
-- Name: lions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lions (
    id bigint NOT NULL,
    gender integer,
    is_vegetarian boolean DEFAULT false
);


--
-- Name: lions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.lions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: lions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.lions_id_seq OWNED BY public.lions.id;


--
-- Name: liquid; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.liquid (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: liquid_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.liquid_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: liquid_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.liquid_id_seq OWNED BY public.liquid.id;


--
-- Name: lock_without_defaults; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lock_without_defaults (
    id bigint NOT NULL,
    title character varying,
    lock_version integer,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: lock_without_defaults_cust; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lock_without_defaults_cust (
    id bigint NOT NULL,
    title character varying,
    custom_lock_version integer,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: lock_without_defaults_cust_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.lock_without_defaults_cust_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: lock_without_defaults_cust_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.lock_without_defaults_cust_id_seq OWNED BY public.lock_without_defaults_cust.id;


--
-- Name: lock_without_defaults_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.lock_without_defaults_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: lock_without_defaults_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.lock_without_defaults_id_seq OWNED BY public.lock_without_defaults.id;


--
-- Name: magazines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.magazines (
    id bigint NOT NULL
);


--
-- Name: magazines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.magazines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: magazines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.magazines_id_seq OWNED BY public.magazines.id;


--
-- Name: mateys; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mateys (
    pirate_id integer,
    target_id integer,
    weight integer
);


--
-- Name: measurements; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.measurements (
    city_id character varying NOT NULL,
    logdate date NOT NULL,
    peaktemp integer,
    unitsales integer
)
PARTITION BY LIST (city_id);


--
-- Name: measurements_concepcion; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.measurements_concepcion (
    city_id character varying NOT NULL,
    logdate date NOT NULL,
    peaktemp integer,
    unitsales integer
);


--
-- Name: measurements_toronto; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.measurements_toronto (
    city_id character varying NOT NULL,
    logdate date NOT NULL,
    peaktemp integer,
    unitsales integer
);


--
-- Name: member_details; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.member_details (
    id bigint NOT NULL,
    member_id integer,
    organization_id integer,
    extra_data character varying
);


--
-- Name: member_details_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.member_details_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: member_details_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.member_details_id_seq OWNED BY public.member_details.id;


--
-- Name: member_friends; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.member_friends (
    member_id integer,
    friend_id integer
);


--
-- Name: member_types; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.member_types (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: member_types_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.member_types_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: member_types_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.member_types_id_seq OWNED BY public.member_types.id;


--
-- Name: members; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.members (
    id bigint NOT NULL,
    name character varying,
    member_type_id bigint,
    admittable_type character varying,
    admittable_id bigint
);


--
-- Name: members_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.members_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: members_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.members_id_seq OWNED BY public.members.id;


--
-- Name: memberships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.memberships (
    id bigint NOT NULL,
    joined_on timestamp(6) without time zone,
    club_id integer,
    member_id integer,
    favorite boolean DEFAULT false,
    type integer,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: memberships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.memberships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: memberships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.memberships_id_seq OWNED BY public.memberships.id;


--
-- Name: mentors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mentors (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: mentors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.mentors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: mentors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.mentors_id_seq OWNED BY public.mentors.id;


--
-- Name: messages; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.messages (
    id bigint NOT NULL,
    subject character varying,
    updated_at timestamp(6) without time zone
);


--
-- Name: messages_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.messages_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: messages_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.messages_id_seq OWNED BY public.messages.id;


--
-- Name: mice; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mice (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: mice_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.mice_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: mice_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.mice_id_seq OWNED BY public.mice.id;


--
-- Name: minimalistics; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.minimalistics (
    id bigint NOT NULL,
    expires_at bigint
);


--
-- Name: minimalistics_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.minimalistics_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: minimalistics_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.minimalistics_id_seq OWNED BY public.minimalistics.id;


--
-- Name: minivans; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.minivans (
    minivan_id character varying,
    name character varying,
    speedometer_id character varying,
    color character varying
);


--
-- Name: mixed_case_monkeys; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mixed_case_monkeys (
    "monkeyID" bigint NOT NULL,
    "fleaCount" integer
);


--
-- Name: mixed_case_monkeys_monkeyID_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public."mixed_case_monkeys_monkeyID_seq"
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: mixed_case_monkeys_monkeyID_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public."mixed_case_monkeys_monkeyID_seq" OWNED BY public.mixed_case_monkeys."monkeyID";


--
-- Name: mixins; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mixins (
    id bigint NOT NULL,
    parent_id integer,
    pos integer,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone,
    lft integer,
    rgt integer,
    root_id integer,
    type character varying
);


--
-- Name: mixins_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.mixins_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: mixins_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.mixins_id_seq OWNED BY public.mixins.id;


--
-- Name: molecules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.molecules (
    id bigint NOT NULL,
    liquid_id integer,
    name character varying
);


--
-- Name: molecules_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.molecules_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: molecules_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.molecules_id_seq OWNED BY public.molecules.id;


--
-- Name: movies; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.movies (
    movieid bigint NOT NULL,
    name character varying
);


--
-- Name: movies_movieid_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.movies_movieid_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: movies_movieid_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.movies_movieid_seq OWNED BY public.movies.movieid;


--
-- Name: nodes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nodes (
    id bigint NOT NULL,
    tree_id integer,
    parent_id integer,
    name character varying,
    updated_at timestamp(6) without time zone
);


--
-- Name: nodes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.nodes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: nodes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.nodes_id_seq OWNED BY public.nodes.id;


--
-- Name: non_poly_ones; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.non_poly_ones (
    id bigint NOT NULL
);


--
-- Name: non_poly_ones_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.non_poly_ones_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: non_poly_ones_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.non_poly_ones_id_seq OWNED BY public.non_poly_ones.id;


--
-- Name: non_poly_twos; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.non_poly_twos (
    id bigint NOT NULL
);


--
-- Name: non_poly_twos_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.non_poly_twos_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: non_poly_twos_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.non_poly_twos_id_seq OWNED BY public.non_poly_twos.id;


--
-- Name: non_primary_keys; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.non_primary_keys (
    id integer,
    created_at timestamp(6) without time zone
);


--
-- Name: notifications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notifications (
    id bigint NOT NULL,
    message character varying
);


--
-- Name: notifications_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.notifications_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: notifications_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.notifications_id_seq OWNED BY public.notifications.id;


--
-- Name: numeric_data; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.numeric_data (
    id bigint NOT NULL,
    bank_balance numeric(10,2),
    big_bank_balance numeric(15,2),
    unscaled_bank_balance numeric(10,0),
    world_population numeric(20,0),
    my_house_population numeric(2,0),
    decimal_number numeric,
    decimal_number_with_default numeric(3,2) DEFAULT 2.78,
    numeric_number numeric,
    temperature double precision,
    temperature_with_limit real,
    decimal_number_big_precision numeric(20,0),
    atoms_in_universe numeric(55,0)
);


--
-- Name: numeric_data_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.numeric_data_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: numeric_data_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.numeric_data_id_seq OWNED BY public.numeric_data.id;


--
-- Name: old_cars; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.old_cars (
    id integer NOT NULL
);


--
-- Name: old_cars_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.old_cars_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: old_cars_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.old_cars_id_seq OWNED BY public.old_cars.id;


--
-- Name: orders; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.orders (
    id bigint NOT NULL,
    name character varying,
    billing_customer_id integer,
    shipping_customer_id integer
);


--
-- Name: orders_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.orders_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: orders_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.orders_id_seq OWNED BY public.orders.id;


--
-- Name: organizations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.organizations (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: organizations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.organizations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: organizations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.organizations_id_seq OWNED BY public.organizations.id;


--
-- Name: overloaded_types; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.overloaded_types (
    id bigint NOT NULL,
    overloaded_float double precision DEFAULT 500.0,
    unoverloaded_float double precision,
    overloaded_string_with_limit character varying(255),
    string_with_default character varying DEFAULT 'the original default'::character varying,
    inferred_string character varying(255),
    overloaded_boolean boolean DEFAULT false,
    starts_at timestamp(6) without time zone,
    ends_at timestamp(6) without time zone
);


--
-- Name: overloaded_types_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.overloaded_types_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: overloaded_types_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.overloaded_types_id_seq OWNED BY public.overloaded_types.id;


--
-- Name: owners; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.owners (
    owner_id bigint NOT NULL,
    name character varying,
    updated_at timestamp(6) without time zone,
    happy_at timestamp(6) without time zone,
    essay_id character varying
);


--
-- Name: owners_owner_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.owners_owner_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: owners_owner_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.owners_owner_id_seq OWNED BY public.owners.owner_id;


--
-- Name: paint_colors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.paint_colors (
    id bigint NOT NULL,
    non_poly_one_id integer
);


--
-- Name: paint_colors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.paint_colors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: paint_colors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.paint_colors_id_seq OWNED BY public.paint_colors.id;


--
-- Name: paint_textures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.paint_textures (
    id bigint NOT NULL,
    non_poly_two_id integer
);


--
-- Name: paint_textures_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.paint_textures_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: paint_textures_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.paint_textures_id_seq OWNED BY public.paint_textures.id;


--
-- Name: paragraphs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.paragraphs (
    id bigint NOT NULL,
    book_id bigint
);


--
-- Name: paragraphs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.paragraphs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: paragraphs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.paragraphs_id_seq OWNED BY public.paragraphs.id;


--
-- Name: parrot_treasures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.parrot_treasures (
    parrot_id bigint,
    treasure_id bigint
);


--
-- Name: parrots; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.parrots (
    id bigint NOT NULL,
    name character varying,
    breed integer DEFAULT 0,
    color character varying,
    parrot_sti_class character varying,
    killer_id integer,
    updated_count integer DEFAULT 0,
    "integer" integer DEFAULT 0,
    created_at timestamp(0) without time zone,
    created_on timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    updated_on timestamp(0) without time zone
);


--
-- Name: parrots_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.parrots_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: parrots_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.parrots_id_seq OWNED BY public.parrots.id;


--
-- Name: parrots_pirates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.parrots_pirates (
    parrot_id bigint,
    pirate_id bigint
);


--
-- Name: parrots_treasures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.parrots_treasures (
    parrot_id bigint,
    treasure_id bigint
);


--
-- Name: people; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.people (
    id bigint NOT NULL,
    first_name character varying NOT NULL,
    primary_contact_id bigint,
    gender character varying(1),
    number1_fan_id bigint,
    lock_version integer DEFAULT 0 NOT NULL,
    comments character varying,
    followers_count integer DEFAULT 0,
    friends_too_count integer DEFAULT 0,
    best_friend_id bigint,
    best_friend_of_id bigint,
    insures integer DEFAULT 0 NOT NULL,
    born_at timestamp without time zone,
    cars_count integer DEFAULT 0,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: people_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.people_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: people_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.people_id_seq OWNED BY public.people.id;


--
-- Name: peoples_treasures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.peoples_treasures (
    rich_person_id integer,
    treasure_id integer
);


--
-- Name: personal_legacy_things; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.personal_legacy_things (
    id bigint NOT NULL,
    tps_report_number integer,
    person_id integer,
    version integer DEFAULT 0 NOT NULL
);


--
-- Name: personal_legacy_things_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.personal_legacy_things_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: personal_legacy_things_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.personal_legacy_things_id_seq OWNED BY public.personal_legacy_things.id;


--
-- Name: pets; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pets (
    pet_id bigint NOT NULL,
    name character varying,
    owner_id integer,
    "integer" integer,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: pets_pet_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.pets_pet_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: pets_pet_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.pets_pet_id_seq OWNED BY public.pets.pet_id;


--
-- Name: pets_treasures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pets_treasures (
    id bigint NOT NULL,
    treasure_id integer,
    pet_id integer,
    rainbow_color character varying
);


--
-- Name: pets_treasures_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.pets_treasures_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: pets_treasures_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.pets_treasures_id_seq OWNED BY public.pets_treasures.id;


--
-- Name: pirates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pirates (
    id bigint NOT NULL,
    catchphrase character varying,
    parrot_id integer,
    non_validated_parrot_id integer,
    created_on timestamp(6) without time zone,
    updated_on timestamp(6) without time zone
);


--
-- Name: pirates_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.pirates_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: pirates_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.pirates_id_seq OWNED BY public.pirates.id;


--
-- Name: pk_autopopulated_by_a_trigger_records; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pk_autopopulated_by_a_trigger_records (
    id integer NOT NULL
);


--
-- Name: post_comments_counts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.post_comments_counts (
    id bigint NOT NULL,
    comments_count integer DEFAULT 0
);


--
-- Name: post_comments_counts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.post_comments_counts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: post_comments_counts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.post_comments_counts_id_seq OWNED BY public.post_comments_counts.id;


--
-- Name: postesques; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postesques (
    id bigint NOT NULL,
    author_name character varying,
    author_id character varying
);


--
-- Name: postesques_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.postesques_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: postesques_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.postesques_id_seq OWNED BY public.postesques.id;


--
-- Name: postgresql_identity_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_identity_table (
    id integer NOT NULL
);


--
-- Name: postgresql_identity_table_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.postgresql_identity_table ALTER COLUMN id ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.postgresql_identity_table_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: postgresql_oids; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_oids (
    id bigint NOT NULL,
    obj_id oid
);


--
-- Name: postgresql_oids_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.postgresql_oids_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: postgresql_oids_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.postgresql_oids_id_seq OWNED BY public.postgresql_oids.id;


--
-- Name: postgresql_partitioned_table_parent; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_partitioned_table_parent (
    id integer NOT NULL,
    number integer
);


--
-- Name: postgresql_partitioned_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_partitioned_table (
)
INHERITS (public.postgresql_partitioned_table_parent);


--
-- Name: postgresql_partitioned_table_parent_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.postgresql_partitioned_table_parent_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: postgresql_partitioned_table_parent_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.postgresql_partitioned_table_parent_id_seq OWNED BY public.postgresql_partitioned_table_parent.id;


--
-- Name: postgresql_times; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_times (
    id bigint NOT NULL,
    time_interval interval,
    scaled_time_interval interval(6)
);


--
-- Name: postgresql_times_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.postgresql_times_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: postgresql_times_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.postgresql_times_id_seq OWNED BY public.postgresql_times.id;


--
-- Name: postgresql_timestamp_with_zones; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.postgresql_timestamp_with_zones (
    id integer NOT NULL,
    "time" timestamp with time zone
);


--
-- Name: postgresql_timestamp_with_zones_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.postgresql_timestamp_with_zones_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: postgresql_timestamp_with_zones_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.postgresql_timestamp_with_zones_id_seq OWNED BY public.postgresql_timestamp_with_zones.id;


--
-- Name: posts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.posts (
    id bigint NOT NULL,
    author_id bigint,
    title character varying NOT NULL,
    body text NOT NULL,
    type character varying,
    legacy_comments_count integer DEFAULT 0,
    taggings_with_delete_all_count integer DEFAULT 0,
    taggings_with_destroy_count integer DEFAULT 0,
    tags_count integer DEFAULT 0,
    indestructible_tags_count integer DEFAULT 0,
    tags_with_destroy_count integer DEFAULT 0,
    tags_with_nullify_count integer DEFAULT 0,
    deleted_at timestamp(6) without time zone
);


--
-- Name: posts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.posts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: posts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.posts_id_seq OWNED BY public.posts.id;


--
-- Name: price_estimates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.price_estimates (
    id bigint NOT NULL,
    estimate_of_type character varying,
    estimate_of_id integer,
    price integer,
    currency character varying
);


--
-- Name: price_estimates_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.price_estimates_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: price_estimates_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.price_estimates_id_seq OWNED BY public.price_estimates.id;


--
-- Name: prisoners; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.prisoners (
    id bigint NOT NULL,
    ship_id bigint
);


--
-- Name: prisoners_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.prisoners_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: prisoners_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.prisoners_id_seq OWNED BY public.prisoners.id;


--
-- Name: product_types; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.product_types (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: product_types_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.product_types_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: product_types_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.product_types_id_seq OWNED BY public.product_types.id;


--
-- Name: products; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.products (
    id bigint NOT NULL,
    collection_id bigint,
    type_id bigint,
    name character varying,
    price numeric,
    discounted_price numeric,
    CONSTRAINT products_price_check CHECK ((price > discounted_price))
);


--
-- Name: products_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.products_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: products_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.products_id_seq OWNED BY public.products.id;


--
-- Name: program_offerings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.program_offerings (
    id bigint NOT NULL,
    club_id integer,
    program_id integer,
    start_date timestamp(6) without time zone
);


--
-- Name: program_offerings_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.program_offerings_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: program_offerings_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.program_offerings_id_seq OWNED BY public.program_offerings.id;


--
-- Name: programs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.programs (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: programs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.programs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: programs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.programs_id_seq OWNED BY public.programs.id;


--
-- Name: projects; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.projects (
    id bigint NOT NULL,
    name character varying,
    type character varying,
    firm_id bigint,
    mentor_id integer
);


--
-- Name: projects_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.projects_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: projects_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.projects_id_seq OWNED BY public.projects.id;


--
-- Name: publications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.publications (
    id bigint NOT NULL,
    name character varying,
    editor_in_chief_id integer
);


--
-- Name: publications_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.publications_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: publications_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.publications_id_seq OWNED BY public.publications.id;


--
-- Name: randomly_named_table1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.randomly_named_table1 (
    id bigint NOT NULL,
    some_attribute character varying,
    another_attribute integer
);


--
-- Name: randomly_named_table1_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.randomly_named_table1_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: randomly_named_table1_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.randomly_named_table1_id_seq OWNED BY public.randomly_named_table1.id;


--
-- Name: randomly_named_table2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.randomly_named_table2 (
    id bigint NOT NULL,
    some_attribute character varying,
    another_attribute integer
);


--
-- Name: randomly_named_table2_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.randomly_named_table2_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: randomly_named_table2_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.randomly_named_table2_id_seq OWNED BY public.randomly_named_table2.id;


--
-- Name: randomly_named_table3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.randomly_named_table3 (
    id bigint NOT NULL,
    some_attribute character varying,
    another_attribute integer
);


--
-- Name: randomly_named_table3_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.randomly_named_table3_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: randomly_named_table3_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.randomly_named_table3_id_seq OWNED BY public.randomly_named_table3.id;


--
-- Name: ratings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ratings (
    id bigint NOT NULL,
    comment_id integer,
    value integer
);


--
-- Name: ratings_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.ratings_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: ratings_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.ratings_id_seq OWNED BY public.ratings.id;


--
-- Name: readers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.readers (
    id bigint NOT NULL,
    post_id integer NOT NULL,
    person_id integer NOT NULL,
    skimmer boolean DEFAULT false,
    first_post_id integer
);


--
-- Name: readers_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.readers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: readers_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.readers_id_seq OWNED BY public.readers.id;


--
-- Name: recipes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.recipes (
    id bigint NOT NULL,
    chef_id integer,
    hotel_id integer
);


--
-- Name: recipes_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.recipes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: recipes_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.recipes_id_seq OWNED BY public.recipes.id;


--
-- Name: recipients; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.recipients (
    id bigint NOT NULL,
    message_id integer,
    email_address character varying
);


--
-- Name: recipients_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.recipients_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: recipients_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.recipients_id_seq OWNED BY public.recipients.id;


--
-- Name: records; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.records (
    id bigint NOT NULL
);


--
-- Name: records_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.records_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: records_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.records_id_seq OWNED BY public.records.id;


--
-- Name: references; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."references" (
    id bigint NOT NULL,
    person_id integer,
    job_id integer,
    favorite boolean,
    lock_version integer DEFAULT 0
);


--
-- Name: references_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.references_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: references_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.references_id_seq OWNED BY public."references".id;


--
-- Name: rooms; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rooms (
    id bigint NOT NULL,
    user_id bigint,
    owner_id bigint,
    landlord_id bigint,
    tenant_id bigint
);


--
-- Name: rooms_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.rooms_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: rooms_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.rooms_id_seq OWNED BY public.rooms.id;


--
-- Name: schema_migrations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.schema_migrations (
    version character varying NOT NULL
);


--
-- Name: sections; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sections (
    id bigint NOT NULL,
    short_name character varying,
    session_id bigint,
    seminar_id bigint
);


--
-- Name: sections_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sections_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sections_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sections_id_seq OWNED BY public.sections.id;


--
-- Name: seminars; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.seminars (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: seminars_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.seminars_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: seminars_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.seminars_id_seq OWNED BY public.seminars.id;


--
-- Name: serialized_posts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.serialized_posts (
    id bigint NOT NULL,
    author_id integer,
    title character varying NOT NULL
);


--
-- Name: serialized_posts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.serialized_posts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: serialized_posts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.serialized_posts_id_seq OWNED BY public.serialized_posts.id;


--
-- Name: sessions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sessions (
    id bigint NOT NULL,
    start_date date,
    end_date date,
    name character varying
);


--
-- Name: sessions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sessions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sessions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sessions_id_seq OWNED BY public.sessions.id;


--
-- Name: shape_expressions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shape_expressions (
    id bigint NOT NULL,
    paint_type character varying,
    paint_id integer,
    shape_type character varying,
    shape_id integer
);


--
-- Name: shape_expressions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.shape_expressions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: shape_expressions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.shape_expressions_id_seq OWNED BY public.shape_expressions.id;


--
-- Name: sharded_blog_posts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sharded_blog_posts (
    id bigint NOT NULL,
    title character varying,
    parent_type character varying,
    parent_id bigint,
    blog_id integer,
    revision integer
);


--
-- Name: sharded_blog_posts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sharded_blog_posts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sharded_blog_posts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sharded_blog_posts_id_seq OWNED BY public.sharded_blog_posts.id;


--
-- Name: sharded_blog_posts_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sharded_blog_posts_tags (
    id bigint NOT NULL,
    blog_id integer,
    blog_post_id integer,
    tag_id integer
);


--
-- Name: sharded_blog_posts_tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sharded_blog_posts_tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sharded_blog_posts_tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sharded_blog_posts_tags_id_seq OWNED BY public.sharded_blog_posts_tags.id;


--
-- Name: sharded_blogs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sharded_blogs (
    id bigint NOT NULL,
    name character varying
);


--
-- Name: sharded_blogs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sharded_blogs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sharded_blogs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sharded_blogs_id_seq OWNED BY public.sharded_blogs.id;


--
-- Name: sharded_comments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sharded_comments (
    id bigint NOT NULL,
    body character varying,
    blog_post_id integer,
    blog_id integer
);


--
-- Name: sharded_comments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sharded_comments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sharded_comments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sharded_comments_id_seq OWNED BY public.sharded_comments.id;


--
-- Name: sharded_tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sharded_tags (
    id bigint NOT NULL,
    name character varying,
    blog_id integer
);


--
-- Name: sharded_tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sharded_tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sharded_tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sharded_tags_id_seq OWNED BY public.sharded_tags.id;


--
-- Name: ship_parts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ship_parts (
    id bigint NOT NULL,
    name character varying,
    ship_id integer,
    updated_at timestamp(6) without time zone
);


--
-- Name: ship_parts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.ship_parts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: ship_parts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.ship_parts_id_seq OWNED BY public.ship_parts.id;


--
-- Name: shipping_line_discount_applications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shipping_line_discount_applications (
    id bigint NOT NULL,
    shipping_line_id integer,
    discount_id integer
);


--
-- Name: shipping_line_discount_applications_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.shipping_line_discount_applications_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: shipping_line_discount_applications_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.shipping_line_discount_applications_id_seq OWNED BY public.shipping_line_discount_applications.id;


--
-- Name: shipping_lines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shipping_lines (
    id bigint NOT NULL,
    invoice_id integer,
    amount integer
);


--
-- Name: shipping_lines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.shipping_lines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: shipping_lines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.shipping_lines_id_seq OWNED BY public.shipping_lines.id;


--
-- Name: ships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ships (
    id bigint NOT NULL,
    name character varying,
    pirate_id integer,
    developer_id bigint,
    update_only_pirate_id integer,
    treasures_count integer DEFAULT 0,
    created_at timestamp(6) without time zone,
    created_on timestamp(6) without time zone,
    updated_at timestamp(6) without time zone,
    updated_on timestamp(6) without time zone
);


--
-- Name: ships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.ships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: ships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.ships_id_seq OWNED BY public.ships.id;


--
-- Name: shop_accounts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shop_accounts (
    id bigint NOT NULL,
    customer_id bigint,
    customer_carrier_id bigint
);


--
-- Name: shop_accounts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.shop_accounts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: shop_accounts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.shop_accounts_id_seq OWNED BY public.shop_accounts.id;


--
-- Name: sinks; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sinks (
    id bigint NOT NULL,
    kitchen_id bigint
);


--
-- Name: sinks_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sinks_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sinks_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sinks_id_seq OWNED BY public.sinks.id;


--
-- Name: speedometers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.speedometers (
    speedometer_id character varying,
    name character varying,
    dashboard_id character varying
);


--
-- Name: sponsors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sponsors (
    id bigint NOT NULL,
    club_id integer,
    sponsorable_type character varying,
    sponsorable_id bigint,
    sponsor_type character varying,
    sponsor_id bigint
);


--
-- Name: sponsors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sponsors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sponsors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sponsors_id_seq OWNED BY public.sponsors.id;


--
-- Name: squares; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.squares (
    id bigint NOT NULL
);


--
-- Name: squares_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.squares_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: squares_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.squares_id_seq OWNED BY public.squares.id;


--
-- Name: squeaks; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.squeaks (
    id bigint NOT NULL,
    mouse_id integer
);


--
-- Name: squeaks_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.squeaks_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: squeaks_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.squeaks_id_seq OWNED BY public.squeaks.id;


--
-- Name: strict_zines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.strict_zines (
    id bigint NOT NULL,
    title character varying
);


--
-- Name: strict_zines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.strict_zines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: strict_zines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.strict_zines_id_seq OWNED BY public.strict_zines.id;


--
-- Name: string_key_objects; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.string_key_objects (
    id character varying NOT NULL,
    name character varying,
    lock_version integer DEFAULT 0 NOT NULL
);


--
-- Name: students; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.students (
    id bigint NOT NULL,
    name character varying,
    active boolean,
    college_id integer
);


--
-- Name: students_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.students_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: students_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.students_id_seq OWNED BY public.students.id;


--
-- Name: subscribers; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.subscribers (
    nick character varying NOT NULL,
    name character varying,
    id integer,
    books_count integer DEFAULT 0 NOT NULL,
    update_count integer DEFAULT 0 NOT NULL
);


--
-- Name: subscriptions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.subscriptions (
    id bigint NOT NULL,
    subscriber_id character varying,
    book_id integer
);


--
-- Name: subscriptions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.subscriptions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: subscriptions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.subscriptions_id_seq OWNED BY public.subscriptions.id;


--
-- Name: taggings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.taggings (
    id bigint NOT NULL,
    tag_id integer,
    super_tag_id integer,
    taggable_type character varying,
    taggable_id integer,
    comment character varying,
    type character varying
);


--
-- Name: taggings_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.taggings_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: taggings_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.taggings_id_seq OWNED BY public.taggings.id;


--
-- Name: tags; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tags (
    id bigint NOT NULL,
    name character varying,
    taggings_count integer DEFAULT 0
);


--
-- Name: tags_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.tags_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: tags_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.tags_id_seq OWNED BY public.tags.id;


--
-- Name: tasks; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tasks (
    id bigint NOT NULL,
    starting timestamp(6) without time zone,
    ending timestamp(6) without time zone
);


--
-- Name: tasks_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.tasks_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: tasks_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.tasks_id_seq OWNED BY public.tasks.id;


--
-- Name: test_exclusion_constraints; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_exclusion_constraints (
    id bigint NOT NULL,
    start_date date,
    end_date date,
    valid_from date,
    valid_to date,
    transaction_from date,
    transaction_to date
);


--
-- Name: test_exclusion_constraints_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.test_exclusion_constraints_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: test_exclusion_constraints_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.test_exclusion_constraints_id_seq OWNED BY public.test_exclusion_constraints.id;


--
-- Name: test_unique_constraints; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_unique_constraints (
    id bigint NOT NULL,
    position_1 integer,
    position_2 integer,
    position_3 integer,
    position_4 integer
);


--
-- Name: test_unique_constraints_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.test_unique_constraints_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: test_unique_constraints_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.test_unique_constraints_id_seq OWNED BY public.test_unique_constraints.id;


--
-- Name: test_with_keyword_column_name; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_with_keyword_column_name (
    id bigint NOT NULL,
    "desc" character varying
);


--
-- Name: test_with_keyword_column_name_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.test_with_keyword_column_name_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: test_with_keyword_column_name_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.test_with_keyword_column_name_id_seq OWNED BY public.test_with_keyword_column_name.id;


--
-- Name: tires; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tires (
    id bigint NOT NULL,
    car_id integer
);


--
-- Name: tires_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.tires_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: tires_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.tires_id_seq OWNED BY public.tires.id;


--
-- Name: toooooooooooooooooooooooooooooooooo_long_table_names; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.toooooooooooooooooooooooooooooooooo_long_table_names (
    id bigint NOT NULL,
    toooooooo_long_a_id bigint NOT NULL,
    toooooooo_long_b_id bigint NOT NULL
);


--
-- Name: toooooooooooooooooooooooooooooooooo_long_table_names_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.toooooooooooooooooooooooooooooooooo_long_table_names_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: toooooooooooooooooooooooooooooooooo_long_table_names_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.toooooooooooooooooooooooooooooooooo_long_table_names_id_seq OWNED BY public.toooooooooooooooooooooooooooooooooo_long_table_names.id;


--
-- Name: topics; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.topics (
    id bigint NOT NULL,
    title character varying(250),
    author_name character varying,
    author_email_address character varying,
    written_on timestamp(6) without time zone,
    bonus_time time without time zone,
    last_read date,
    content text,
    important text,
    binary_content bytea,
    approved boolean DEFAULT true,
    replies_count integer DEFAULT 0,
    unique_replies_count integer DEFAULT 0,
    parent_id integer,
    parent_title character varying,
    type character varying,
    "group" character varying,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: topics_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.topics_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: topics_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.topics_id_seq OWNED BY public.topics.id;


--
-- Name: toys; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.toys (
    toy_id bigint NOT NULL,
    name character varying,
    pet_id integer,
    "integer" integer,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: toys_toy_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.toys_toy_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: toys_toy_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.toys_toy_id_seq OWNED BY public.toys.toy_id;


--
-- Name: traffic_lights; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.traffic_lights (
    id bigint NOT NULL,
    location character varying,
    state character varying,
    long_state text NOT NULL,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: traffic_lights_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.traffic_lights_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: traffic_lights_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.traffic_lights_id_seq OWNED BY public.traffic_lights.id;


--
-- Name: translations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.translations (
    id bigint NOT NULL,
    locale character varying NOT NULL,
    key character varying NOT NULL,
    value character varying NOT NULL,
    attachment_id bigint
);


--
-- Name: translations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.translations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: translations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.translations_id_seq OWNED BY public.translations.id;


--
-- Name: treasures; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.treasures (
    id bigint NOT NULL,
    name character varying,
    type character varying,
    looter_type character varying,
    looter_id bigint,
    ship_id bigint
);


--
-- Name: treasures_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.treasures_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: treasures_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.treasures_id_seq OWNED BY public.treasures.id;


--
-- Name: treaties; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.treaties (
    treaty_id character varying NOT NULL,
    name character varying
);


--
-- Name: trees; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trees (
    id bigint NOT NULL,
    name character varying,
    updated_at timestamp(6) without time zone
);


--
-- Name: trees_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.trees_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: trees_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.trees_id_seq OWNED BY public.trees.id;


--
-- Name: triangles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.triangles (
    id bigint NOT NULL
);


--
-- Name: triangles_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.triangles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: triangles_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.triangles_id_seq OWNED BY public.triangles.id;


--
-- Name: tuning_pegs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tuning_pegs (
    id bigint NOT NULL,
    guitar_id integer,
    pitch double precision
);


--
-- Name: tuning_pegs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.tuning_pegs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: tuning_pegs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.tuning_pegs_id_seq OWNED BY public.tuning_pegs.id;


--
-- Name: unused_belongs_to; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.unused_belongs_to (
    id bigint NOT NULL,
    unused_destroy_async_id bigint
);


--
-- Name: unused_belongs_to_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.unused_belongs_to_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: unused_belongs_to_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.unused_belongs_to_id_seq OWNED BY public.unused_belongs_to.id;


--
-- Name: unused_destroy_asyncs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.unused_destroy_asyncs (
    id bigint NOT NULL
);


--
-- Name: unused_destroy_asyncs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.unused_destroy_asyncs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: unused_destroy_asyncs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.unused_destroy_asyncs_id_seq OWNED BY public.unused_destroy_asyncs.id;


--
-- Name: user_comments_counts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_comments_counts (
    id bigint NOT NULL,
    comments_count integer DEFAULT 0
);


--
-- Name: user_comments_counts_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.user_comments_counts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: user_comments_counts_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.user_comments_counts_id_seq OWNED BY public.user_comments_counts.id;


--
-- Name: users; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.users (
    id bigint NOT NULL,
    token character varying,
    auth_token character varying,
    password_digest character varying,
    recovery_password_digest character varying,
    created_at timestamp(6) without time zone,
    updated_at timestamp(6) without time zone
);


--
-- Name: users_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.users_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: users_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.users_id_seq OWNED BY public.users.id;


--
-- Name: uuid_children; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_children (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying,
    uuid_parent_id uuid
);


--
-- Name: uuid_comments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_comments (
    uuid uuid NOT NULL,
    content character varying
);


--
-- Name: uuid_entries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_entries (
    uuid uuid NOT NULL,
    entryable_type character varying NOT NULL,
    entryable_uuid uuid NOT NULL
);


--
-- Name: uuid_items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_items (
    uuid uuid NOT NULL,
    title character varying
);


--
-- Name: uuid_messages; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_messages (
    uuid uuid NOT NULL,
    subject character varying
);


--
-- Name: uuid_parents; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uuid_parents (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying
);


--
-- Name: variants; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.variants (
    id bigint NOT NULL,
    product_id bigint,
    name character varying
);


--
-- Name: variants_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.variants_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: variants_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.variants_id_seq OWNED BY public.variants.id;


--
-- Name: vegetables; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.vegetables (
    id bigint NOT NULL,
    name character varying,
    seller_id integer,
    custom_type character varying
);


--
-- Name: vegetables_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.vegetables_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: vegetables_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.vegetables_id_seq OWNED BY public.vegetables.id;


--
-- Name: vertices; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.vertices (
    id bigint NOT NULL,
    label character varying
);


--
-- Name: vertices_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.vertices_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: vertices_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.vertices_id_seq OWNED BY public.vertices.id;


--
-- Name: warehouse-things; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public."warehouse-things" (
    id bigint NOT NULL,
    value integer
);


--
-- Name: warehouse-things_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public."warehouse-things_id_seq"
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: warehouse-things_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public."warehouse-things_id_seq" OWNED BY public."warehouse-things".id;


--
-- Name: weirds; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.weirds (
    id bigint NOT NULL,
    "a$b" character varying,
    "なまえ" character varying,
    "from" character varying
);


--
-- Name: weirds_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.weirds_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: weirds_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.weirds_id_seq OWNED BY public.weirds.id;


--
-- Name: wheels; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.wheels (
    id bigint NOT NULL,
    size integer,
    wheelable_type character varying,
    wheelable_id bigint
);


--
-- Name: wheels_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.wheels_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: wheels_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.wheels_id_seq OWNED BY public.wheels.id;


--
-- Name: zines; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.zines (
    id bigint NOT NULL,
    title character varying
);


--
-- Name: zines_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.zines_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: zines_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.zines_id_seq OWNED BY public.zines.id;


--
-- Name: measurements_concepcion; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.measurements ATTACH PARTITION public.measurements_concepcion FOR VALUES IN ('2');


--
-- Name: measurements_toronto; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.measurements ATTACH PARTITION public.measurements_toronto FOR VALUES IN ('1');


--
-- Name: 1_need_quoting id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."1_need_quoting" ALTER COLUMN id SET DEFAULT nextval('public."1_need_quoting_id_seq"'::regclass);


--
-- Name: CamelCase id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."CamelCase" ALTER COLUMN id SET DEFAULT nextval('public."CamelCase_id_seq"'::regclass);


--
-- Name: accounts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.accounts ALTER COLUMN id SET DEFAULT nextval('public.accounts_id_seq'::regclass);


--
-- Name: admin_accounts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_accounts ALTER COLUMN id SET DEFAULT nextval('public.admin_accounts_id_seq'::regclass);


--
-- Name: admin_user_jsons id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_user_jsons ALTER COLUMN id SET DEFAULT nextval('public.admin_user_jsons_id_seq'::regclass);


--
-- Name: admin_users id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_users ALTER COLUMN id SET DEFAULT nextval('public.admin_users_id_seq'::regclass);


--
-- Name: aircraft id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.aircraft ALTER COLUMN id SET DEFAULT nextval('public.aircraft_id_seq'::regclass);


--
-- Name: articles id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles ALTER COLUMN id SET DEFAULT nextval('public.articles_id_seq'::regclass);


--
-- Name: articles_magazines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles_magazines ALTER COLUMN id SET DEFAULT nextval('public.articles_magazines_id_seq'::regclass);


--
-- Name: articles_tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles_tags ALTER COLUMN id SET DEFAULT nextval('public.articles_tags_id_seq'::regclass);


--
-- Name: attachments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attachments ALTER COLUMN id SET DEFAULT nextval('public.attachments_id_seq'::regclass);


--
-- Name: audit_logs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_logs ALTER COLUMN id SET DEFAULT nextval('public.audit_logs_id_seq'::regclass);


--
-- Name: author_addresses id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.author_addresses ALTER COLUMN id SET DEFAULT nextval('public.author_addresses_id_seq'::regclass);


--
-- Name: author_favorites id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.author_favorites ALTER COLUMN id SET DEFAULT nextval('public.author_favorites_id_seq'::regclass);


--
-- Name: authors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.authors ALTER COLUMN id SET DEFAULT nextval('public.authors_id_seq'::regclass);


--
-- Name: auto_id_tests auto_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.auto_id_tests ALTER COLUMN auto_id SET DEFAULT nextval('public.auto_id_tests_auto_id_seq'::regclass);


--
-- Name: bigint_array id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bigint_array ALTER COLUMN id SET DEFAULT nextval('public.bigint_array_id_seq'::regclass);


--
-- Name: binaries id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.binaries ALTER COLUMN id SET DEFAULT nextval('public.binaries_id_seq'::regclass);


--
-- Name: birds id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.birds ALTER COLUMN id SET DEFAULT nextval('public.birds_id_seq'::regclass);


--
-- Name: book_identifiers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.book_identifiers ALTER COLUMN id SET DEFAULT nextval('public.book_identifiers_id_seq'::regclass);


--
-- Name: books id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.books ALTER COLUMN id SET DEFAULT nextval('public.books_id_seq'::regclass);


--
-- Name: booleans id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.booleans ALTER COLUMN id SET DEFAULT nextval('public.booleans_id_seq'::regclass);


--
-- Name: branches id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.branches ALTER COLUMN id SET DEFAULT nextval('public.branches_id_seq'::regclass);


--
-- Name: bulbs ID; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bulbs ALTER COLUMN "ID" SET DEFAULT nextval('public."bulbs_ID_seq"'::regclass);


--
-- Name: cake_designers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cake_designers ALTER COLUMN id SET DEFAULT nextval('public.cake_designers_id_seq'::regclass);


--
-- Name: carriers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.carriers ALTER COLUMN id SET DEFAULT nextval('public.carriers_id_seq'::regclass);


--
-- Name: cars id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cars ALTER COLUMN id SET DEFAULT nextval('public.cars_id_seq'::regclass);


--
-- Name: categories id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categories ALTER COLUMN id SET DEFAULT nextval('public.categories_id_seq'::regclass);


--
-- Name: categories_posts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categories_posts ALTER COLUMN id SET DEFAULT nextval('public.categories_posts_id_seq'::regclass);


--
-- Name: categorizations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categorizations ALTER COLUMN id SET DEFAULT nextval('public.categorizations_id_seq'::regclass);


--
-- Name: chefs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.chefs ALTER COLUMN id SET DEFAULT nextval('public.chefs_id_seq'::regclass);


--
-- Name: circles id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.circles ALTER COLUMN id SET DEFAULT nextval('public.circles_id_seq'::regclass);


--
-- Name: citations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.citations ALTER COLUMN id SET DEFAULT nextval('public.citations_id_seq'::regclass);


--
-- Name: clothing_items id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clothing_items ALTER COLUMN id SET DEFAULT nextval('public.clothing_items_id_seq'::regclass);


--
-- Name: clubs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clubs ALTER COLUMN id SET DEFAULT nextval('public.clubs_id_seq'::regclass);


--
-- Name: cold_jokes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cold_jokes ALTER COLUMN id SET DEFAULT nextval('public.cold_jokes_id_seq'::regclass);


--
-- Name: collections id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.collections ALTER COLUMN id SET DEFAULT nextval('public.collections_id_seq'::regclass);


--
-- Name: colnametests id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.colnametests ALTER COLUMN id SET DEFAULT nextval('public.colnametests_id_seq'::regclass);


--
-- Name: columns id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.columns ALTER COLUMN id SET DEFAULT nextval('public.columns_id_seq'::regclass);


--
-- Name: comment_overlapping_counter_caches id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comment_overlapping_counter_caches ALTER COLUMN id SET DEFAULT nextval('public.comment_overlapping_counter_caches_id_seq'::regclass);


--
-- Name: comments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comments ALTER COLUMN id SET DEFAULT nextval('public.comments_id_seq'::regclass);


--
-- Name: companies id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.companies ALTER COLUMN id SET DEFAULT nextval('public.companies_nonstd_seq'::regclass);


--
-- Name: computers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.computers ALTER COLUMN id SET DEFAULT nextval('public.computers_id_seq'::regclass);


--
-- Name: content id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.content ALTER COLUMN id SET DEFAULT nextval('public.content_id_seq'::regclass);


--
-- Name: content_positions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.content_positions ALTER COLUMN id SET DEFAULT nextval('public.content_positions_id_seq'::regclass);


--
-- Name: contracts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.contracts ALTER COLUMN id SET DEFAULT nextval('public.contracts_id_seq'::regclass);


--
-- Name: cpk_authors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_authors ALTER COLUMN id SET DEFAULT nextval('public.cpk_authors_id_seq'::regclass);


--
-- Name: cpk_car_reviews id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_car_reviews ALTER COLUMN id SET DEFAULT nextval('public.cpk_car_reviews_id_seq'::regclass);


--
-- Name: cpk_comments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_comments ALTER COLUMN id SET DEFAULT nextval('public.cpk_comments_id_seq'::regclass);


--
-- Name: cpk_order_agreements id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_order_agreements ALTER COLUMN id SET DEFAULT nextval('public.cpk_order_agreements_id_seq'::regclass);


--
-- Name: cpk_orders id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_orders ALTER COLUMN id SET DEFAULT nextval('public.cpk_orders_id_seq'::regclass);


--
-- Name: cpk_posts_tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_posts_tags ALTER COLUMN id SET DEFAULT nextval('public.cpk_posts_tags_id_seq'::regclass);


--
-- Name: cpk_reviews id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_reviews ALTER COLUMN id SET DEFAULT nextval('public.cpk_reviews_id_seq'::regclass);


--
-- Name: cpk_tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_tags ALTER COLUMN id SET DEFAULT nextval('public.cpk_tags_id_seq'::regclass);


--
-- Name: customer_carriers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.customer_carriers ALTER COLUMN id SET DEFAULT nextval('public.customer_carriers_id_seq'::regclass);


--
-- Name: customers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.customers ALTER COLUMN id SET DEFAULT nextval('public.customers_id_seq'::regclass);


--
-- Name: defaults id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.defaults ALTER COLUMN id SET DEFAULT nextval('public.defaults_id_seq'::regclass);


--
-- Name: departments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.departments ALTER COLUMN id SET DEFAULT nextval('public.departments_id_seq'::regclass);


--
-- Name: destroy_async_parent_soft_deletes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.destroy_async_parent_soft_deletes ALTER COLUMN id SET DEFAULT nextval('public.destroy_async_parent_soft_deletes_id_seq'::regclass);


--
-- Name: destroy_async_parents parent_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.destroy_async_parents ALTER COLUMN parent_id SET DEFAULT nextval('public.destroy_async_parents_parent_id_seq'::regclass);


--
-- Name: developers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.developers ALTER COLUMN id SET DEFAULT nextval('public.developers_id_seq'::regclass);


--
-- Name: discounts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.discounts ALTER COLUMN id SET DEFAULT nextval('public.discounts_id_seq'::regclass);


--
-- Name: dl_keyed_belongs_to_soft_deletes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_belongs_to_soft_deletes ALTER COLUMN id SET DEFAULT nextval('public.dl_keyed_belongs_to_soft_deletes_id_seq'::regclass);


--
-- Name: dl_keyed_belongs_tos belongs_key; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_belongs_tos ALTER COLUMN belongs_key SET DEFAULT nextval('public.dl_keyed_belongs_tos_belongs_key_seq'::regclass);


--
-- Name: dl_keyed_has_manies many_key; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_manies ALTER COLUMN many_key SET DEFAULT nextval('public.dl_keyed_has_manies_many_key_seq'::regclass);


--
-- Name: dl_keyed_has_many_throughs through_key; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_many_throughs ALTER COLUMN through_key SET DEFAULT nextval('public.dl_keyed_has_many_throughs_through_key_seq'::regclass);


--
-- Name: dl_keyed_has_ones has_one_key; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_ones ALTER COLUMN has_one_key SET DEFAULT nextval('public.dl_keyed_has_ones_has_one_key_seq'::regclass);


--
-- Name: dl_keyed_joins joins_key; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_joins ALTER COLUMN joins_key SET DEFAULT nextval('public.dl_keyed_joins_joins_key_seq'::regclass);


--
-- Name: dog_lovers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dog_lovers ALTER COLUMN id SET DEFAULT nextval('public.dog_lovers_id_seq'::regclass);


--
-- Name: dogs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dogs ALTER COLUMN id SET DEFAULT nextval('public.dogs_id_seq'::regclass);


--
-- Name: doubloons id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.doubloons ALTER COLUMN id SET DEFAULT nextval('public.doubloons_id_seq'::regclass);


--
-- Name: drink_designers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.drink_designers ALTER COLUMN id SET DEFAULT nextval('public.drink_designers_id_seq'::regclass);


--
-- Name: editors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.editors ALTER COLUMN id SET DEFAULT nextval('public.editors_id_seq'::regclass);


--
-- Name: editorships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.editorships ALTER COLUMN id SET DEFAULT nextval('public.editorships_id_seq'::regclass);


--
-- Name: electrons id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.electrons ALTER COLUMN id SET DEFAULT nextval('public.electrons_id_seq'::regclass);


--
-- Name: encrypted_books id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.encrypted_books ALTER COLUMN id SET DEFAULT nextval('public.encrypted_books_id_seq'::regclass);


--
-- Name: engines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.engines ALTER COLUMN id SET DEFAULT nextval('public.engines_id_seq'::regclass);


--
-- Name: enrollments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.enrollments ALTER COLUMN id SET DEFAULT nextval('public.enrollments_id_seq'::regclass);


--
-- Name: entrants id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.entrants ALTER COLUMN id SET DEFAULT nextval('public.entrants_id_seq'::regclass);


--
-- Name: entries id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.entries ALTER COLUMN id SET DEFAULT nextval('public.entries_id_seq'::regclass);


--
-- Name: essays id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.essays ALTER COLUMN id SET DEFAULT nextval('public.essays_id_seq'::regclass);


--
-- Name: events id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.events ALTER COLUMN id SET DEFAULT nextval('public.events_id_seq'::regclass);


--
-- Name: eyes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.eyes ALTER COLUMN id SET DEFAULT nextval('public.eyes_id_seq'::regclass);


--
-- Name: faces id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.faces ALTER COLUMN id SET DEFAULT nextval('public.faces_id_seq'::regclass);


--
-- Name: families id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.families ALTER COLUMN id SET DEFAULT nextval('public.families_id_seq'::regclass);


--
-- Name: family_trees id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.family_trees ALTER COLUMN id SET DEFAULT nextval('public.family_trees_id_seq'::regclass);


--
-- Name: fk_object_to_point_tos id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_object_to_point_tos ALTER COLUMN id SET DEFAULT nextval('public.fk_object_to_point_tos_id_seq'::regclass);


--
-- Name: fk_pointing_to_non_existent_objects id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_pointing_to_non_existent_objects ALTER COLUMN id SET DEFAULT nextval('public.fk_pointing_to_non_existent_objects_id_seq'::regclass);


--
-- Name: fk_test_has_fk id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_test_has_fk ALTER COLUMN id SET DEFAULT nextval('public.fk_test_has_fk_id_seq'::regclass);


--
-- Name: fk_test_has_pk pk_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_test_has_pk ALTER COLUMN pk_id SET DEFAULT nextval('public.fk_test_has_pk_pk_id_seq'::regclass);


--
-- Name: friendships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.friendships ALTER COLUMN id SET DEFAULT nextval('public.friendships_id_seq'::regclass);


--
-- Name: frogs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.frogs ALTER COLUMN id SET DEFAULT nextval('public.frogs_id_seq'::regclass);


--
-- Name: funny_jokes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.funny_jokes ALTER COLUMN id SET DEFAULT nextval('public.funny_jokes_id_seq'::regclass);


--
-- Name: guids id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.guids ALTER COLUMN id SET DEFAULT nextval('public.guids_id_seq'::regclass);


--
-- Name: guitars id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.guitars ALTER COLUMN id SET DEFAULT nextval('public.guitars_id_seq'::regclass);


--
-- Name: hardbacks id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.hardbacks ALTER COLUMN id SET DEFAULT nextval('public.hardbacks_id_seq'::regclass);


--
-- Name: having id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."having" ALTER COLUMN id SET DEFAULT nextval('public.having_id_seq'::regclass);


--
-- Name: hotels id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.hotels ALTER COLUMN id SET DEFAULT nextval('public.hotels_id_seq'::regclass);


--
-- Name: humans id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.humans ALTER COLUMN id SET DEFAULT nextval('public.humans_id_seq'::regclass);


--
-- Name: images id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.images ALTER COLUMN id SET DEFAULT nextval('public.images_id_seq'::regclass);


--
-- Name: inept_wizards id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.inept_wizards ALTER COLUMN id SET DEFAULT nextval('public.inept_wizards_id_seq'::regclass);


--
-- Name: integer_limits id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.integer_limits ALTER COLUMN id SET DEFAULT nextval('public.integer_limits_id_seq'::regclass);


--
-- Name: interests id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.interests ALTER COLUMN id SET DEFAULT nextval('public.interests_id_seq'::regclass);


--
-- Name: invoices id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.invoices ALTER COLUMN id SET DEFAULT nextval('public.invoices_id_seq'::regclass);


--
-- Name: iris id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.iris ALTER COLUMN id SET DEFAULT nextval('public.iris_id_seq'::regclass);


--
-- Name: items id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.items ALTER COLUMN id SET DEFAULT nextval('public.items_id_seq'::regclass);


--
-- Name: jobs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.jobs ALTER COLUMN id SET DEFAULT nextval('public.jobs_id_seq'::regclass);


--
-- Name: keyboards key_number; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.keyboards ALTER COLUMN key_number SET DEFAULT nextval('public.keyboards_key_number_seq'::regclass);


--
-- Name: kitchens id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.kitchens ALTER COLUMN id SET DEFAULT nextval('public.kitchens_id_seq'::regclass);


--
-- Name: legacy_things id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.legacy_things ALTER COLUMN id SET DEFAULT nextval('public.legacy_things_id_seq'::regclass);


--
-- Name: lessons id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lessons ALTER COLUMN id SET DEFAULT nextval('public.lessons_id_seq'::regclass);


--
-- Name: limitless_fields id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.limitless_fields ALTER COLUMN id SET DEFAULT nextval('public.limitless_fields_id_seq'::regclass);


--
-- Name: line_item_discount_applications id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.line_item_discount_applications ALTER COLUMN id SET DEFAULT nextval('public.line_item_discount_applications_id_seq'::regclass);


--
-- Name: line_items id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.line_items ALTER COLUMN id SET DEFAULT nextval('public.line_items_id_seq'::regclass);


--
-- Name: lint_models id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lint_models ALTER COLUMN id SET DEFAULT nextval('public.lint_models_id_seq'::regclass);


--
-- Name: lions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lions ALTER COLUMN id SET DEFAULT nextval('public.lions_id_seq'::regclass);


--
-- Name: liquid id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.liquid ALTER COLUMN id SET DEFAULT nextval('public.liquid_id_seq'::regclass);


--
-- Name: lock_without_defaults id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lock_without_defaults ALTER COLUMN id SET DEFAULT nextval('public.lock_without_defaults_id_seq'::regclass);


--
-- Name: lock_without_defaults_cust id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lock_without_defaults_cust ALTER COLUMN id SET DEFAULT nextval('public.lock_without_defaults_cust_id_seq'::regclass);


--
-- Name: magazines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.magazines ALTER COLUMN id SET DEFAULT nextval('public.magazines_id_seq'::regclass);


--
-- Name: member_details id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.member_details ALTER COLUMN id SET DEFAULT nextval('public.member_details_id_seq'::regclass);


--
-- Name: member_types id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.member_types ALTER COLUMN id SET DEFAULT nextval('public.member_types_id_seq'::regclass);


--
-- Name: members id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.members ALTER COLUMN id SET DEFAULT nextval('public.members_id_seq'::regclass);


--
-- Name: memberships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.memberships ALTER COLUMN id SET DEFAULT nextval('public.memberships_id_seq'::regclass);


--
-- Name: mentors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mentors ALTER COLUMN id SET DEFAULT nextval('public.mentors_id_seq'::regclass);


--
-- Name: messages id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.messages ALTER COLUMN id SET DEFAULT nextval('public.messages_id_seq'::regclass);


--
-- Name: mice id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mice ALTER COLUMN id SET DEFAULT nextval('public.mice_id_seq'::regclass);


--
-- Name: minimalistics id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.minimalistics ALTER COLUMN id SET DEFAULT nextval('public.minimalistics_id_seq'::regclass);


--
-- Name: mixed_case_monkeys monkeyID; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mixed_case_monkeys ALTER COLUMN "monkeyID" SET DEFAULT nextval('public."mixed_case_monkeys_monkeyID_seq"'::regclass);


--
-- Name: mixins id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mixins ALTER COLUMN id SET DEFAULT nextval('public.mixins_id_seq'::regclass);


--
-- Name: molecules id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.molecules ALTER COLUMN id SET DEFAULT nextval('public.molecules_id_seq'::regclass);


--
-- Name: movies movieid; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.movies ALTER COLUMN movieid SET DEFAULT nextval('public.movies_movieid_seq'::regclass);


--
-- Name: nodes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.nodes ALTER COLUMN id SET DEFAULT nextval('public.nodes_id_seq'::regclass);


--
-- Name: non_poly_ones id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.non_poly_ones ALTER COLUMN id SET DEFAULT nextval('public.non_poly_ones_id_seq'::regclass);


--
-- Name: non_poly_twos id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.non_poly_twos ALTER COLUMN id SET DEFAULT nextval('public.non_poly_twos_id_seq'::regclass);


--
-- Name: notifications id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notifications ALTER COLUMN id SET DEFAULT nextval('public.notifications_id_seq'::regclass);


--
-- Name: numeric_data id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.numeric_data ALTER COLUMN id SET DEFAULT nextval('public.numeric_data_id_seq'::regclass);


--
-- Name: old_cars id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.old_cars ALTER COLUMN id SET DEFAULT nextval('public.old_cars_id_seq'::regclass);


--
-- Name: orders id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.orders ALTER COLUMN id SET DEFAULT nextval('public.orders_id_seq'::regclass);


--
-- Name: organizations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organizations ALTER COLUMN id SET DEFAULT nextval('public.organizations_id_seq'::regclass);


--
-- Name: overloaded_types id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overloaded_types ALTER COLUMN id SET DEFAULT nextval('public.overloaded_types_id_seq'::regclass);


--
-- Name: owners owner_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.owners ALTER COLUMN owner_id SET DEFAULT nextval('public.owners_owner_id_seq'::regclass);


--
-- Name: paint_colors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paint_colors ALTER COLUMN id SET DEFAULT nextval('public.paint_colors_id_seq'::regclass);


--
-- Name: paint_textures id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paint_textures ALTER COLUMN id SET DEFAULT nextval('public.paint_textures_id_seq'::regclass);


--
-- Name: paragraphs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paragraphs ALTER COLUMN id SET DEFAULT nextval('public.paragraphs_id_seq'::regclass);


--
-- Name: parrots id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots ALTER COLUMN id SET DEFAULT nextval('public.parrots_id_seq'::regclass);


--
-- Name: people id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.people ALTER COLUMN id SET DEFAULT nextval('public.people_id_seq'::regclass);


--
-- Name: personal_legacy_things id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.personal_legacy_things ALTER COLUMN id SET DEFAULT nextval('public.personal_legacy_things_id_seq'::regclass);


--
-- Name: pets pet_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pets ALTER COLUMN pet_id SET DEFAULT nextval('public.pets_pet_id_seq'::regclass);


--
-- Name: pets_treasures id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pets_treasures ALTER COLUMN id SET DEFAULT nextval('public.pets_treasures_id_seq'::regclass);


--
-- Name: pirates id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pirates ALTER COLUMN id SET DEFAULT nextval('public.pirates_id_seq'::regclass);


--
-- Name: post_comments_counts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.post_comments_counts ALTER COLUMN id SET DEFAULT nextval('public.post_comments_counts_id_seq'::regclass);


--
-- Name: postesques id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postesques ALTER COLUMN id SET DEFAULT nextval('public.postesques_id_seq'::regclass);


--
-- Name: postgresql_oids id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_oids ALTER COLUMN id SET DEFAULT nextval('public.postgresql_oids_id_seq'::regclass);


--
-- Name: postgresql_partitioned_table id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_partitioned_table ALTER COLUMN id SET DEFAULT nextval('public.postgresql_partitioned_table_parent_id_seq'::regclass);


--
-- Name: postgresql_partitioned_table_parent id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_partitioned_table_parent ALTER COLUMN id SET DEFAULT nextval('public.postgresql_partitioned_table_parent_id_seq'::regclass);


--
-- Name: postgresql_times id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_times ALTER COLUMN id SET DEFAULT nextval('public.postgresql_times_id_seq'::regclass);


--
-- Name: postgresql_timestamp_with_zones id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_timestamp_with_zones ALTER COLUMN id SET DEFAULT nextval('public.postgresql_timestamp_with_zones_id_seq'::regclass);


--
-- Name: posts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.posts ALTER COLUMN id SET DEFAULT nextval('public.posts_id_seq'::regclass);


--
-- Name: price_estimates id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.price_estimates ALTER COLUMN id SET DEFAULT nextval('public.price_estimates_id_seq'::regclass);


--
-- Name: prisoners id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.prisoners ALTER COLUMN id SET DEFAULT nextval('public.prisoners_id_seq'::regclass);


--
-- Name: product_types id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.product_types ALTER COLUMN id SET DEFAULT nextval('public.product_types_id_seq'::regclass);


--
-- Name: products id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.products ALTER COLUMN id SET DEFAULT nextval('public.products_id_seq'::regclass);


--
-- Name: program_offerings id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.program_offerings ALTER COLUMN id SET DEFAULT nextval('public.program_offerings_id_seq'::regclass);


--
-- Name: programs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.programs ALTER COLUMN id SET DEFAULT nextval('public.programs_id_seq'::regclass);


--
-- Name: projects id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.projects ALTER COLUMN id SET DEFAULT nextval('public.projects_id_seq'::regclass);


--
-- Name: publications id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.publications ALTER COLUMN id SET DEFAULT nextval('public.publications_id_seq'::regclass);


--
-- Name: randomly_named_table1 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table1 ALTER COLUMN id SET DEFAULT nextval('public.randomly_named_table1_id_seq'::regclass);


--
-- Name: randomly_named_table2 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table2 ALTER COLUMN id SET DEFAULT nextval('public.randomly_named_table2_id_seq'::regclass);


--
-- Name: randomly_named_table3 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table3 ALTER COLUMN id SET DEFAULT nextval('public.randomly_named_table3_id_seq'::regclass);


--
-- Name: ratings id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ratings ALTER COLUMN id SET DEFAULT nextval('public.ratings_id_seq'::regclass);


--
-- Name: readers id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.readers ALTER COLUMN id SET DEFAULT nextval('public.readers_id_seq'::regclass);


--
-- Name: recipes id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.recipes ALTER COLUMN id SET DEFAULT nextval('public.recipes_id_seq'::regclass);


--
-- Name: recipients id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.recipients ALTER COLUMN id SET DEFAULT nextval('public.recipients_id_seq'::regclass);


--
-- Name: records id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.records ALTER COLUMN id SET DEFAULT nextval('public.records_id_seq'::regclass);


--
-- Name: references id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."references" ALTER COLUMN id SET DEFAULT nextval('public.references_id_seq'::regclass);


--
-- Name: rooms id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rooms ALTER COLUMN id SET DEFAULT nextval('public.rooms_id_seq'::regclass);


--
-- Name: sections id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sections ALTER COLUMN id SET DEFAULT nextval('public.sections_id_seq'::regclass);


--
-- Name: seminars id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.seminars ALTER COLUMN id SET DEFAULT nextval('public.seminars_id_seq'::regclass);


--
-- Name: serialized_posts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.serialized_posts ALTER COLUMN id SET DEFAULT nextval('public.serialized_posts_id_seq'::regclass);


--
-- Name: sessions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sessions ALTER COLUMN id SET DEFAULT nextval('public.sessions_id_seq'::regclass);


--
-- Name: shape_expressions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shape_expressions ALTER COLUMN id SET DEFAULT nextval('public.shape_expressions_id_seq'::regclass);


--
-- Name: sharded_blog_posts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blog_posts ALTER COLUMN id SET DEFAULT nextval('public.sharded_blog_posts_id_seq'::regclass);


--
-- Name: sharded_blog_posts_tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blog_posts_tags ALTER COLUMN id SET DEFAULT nextval('public.sharded_blog_posts_tags_id_seq'::regclass);


--
-- Name: sharded_blogs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blogs ALTER COLUMN id SET DEFAULT nextval('public.sharded_blogs_id_seq'::regclass);


--
-- Name: sharded_comments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_comments ALTER COLUMN id SET DEFAULT nextval('public.sharded_comments_id_seq'::regclass);


--
-- Name: sharded_tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_tags ALTER COLUMN id SET DEFAULT nextval('public.sharded_tags_id_seq'::regclass);


--
-- Name: ship_parts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ship_parts ALTER COLUMN id SET DEFAULT nextval('public.ship_parts_id_seq'::regclass);


--
-- Name: shipping_line_discount_applications id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shipping_line_discount_applications ALTER COLUMN id SET DEFAULT nextval('public.shipping_line_discount_applications_id_seq'::regclass);


--
-- Name: shipping_lines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shipping_lines ALTER COLUMN id SET DEFAULT nextval('public.shipping_lines_id_seq'::regclass);


--
-- Name: ships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ships ALTER COLUMN id SET DEFAULT nextval('public.ships_id_seq'::regclass);


--
-- Name: shop_accounts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shop_accounts ALTER COLUMN id SET DEFAULT nextval('public.shop_accounts_id_seq'::regclass);


--
-- Name: sinks id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sinks ALTER COLUMN id SET DEFAULT nextval('public.sinks_id_seq'::regclass);


--
-- Name: sponsors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sponsors ALTER COLUMN id SET DEFAULT nextval('public.sponsors_id_seq'::regclass);


--
-- Name: squares id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.squares ALTER COLUMN id SET DEFAULT nextval('public.squares_id_seq'::regclass);


--
-- Name: squeaks id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.squeaks ALTER COLUMN id SET DEFAULT nextval('public.squeaks_id_seq'::regclass);


--
-- Name: strict_zines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.strict_zines ALTER COLUMN id SET DEFAULT nextval('public.strict_zines_id_seq'::regclass);


--
-- Name: students id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.students ALTER COLUMN id SET DEFAULT nextval('public.students_id_seq'::regclass);


--
-- Name: subscriptions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.subscriptions ALTER COLUMN id SET DEFAULT nextval('public.subscriptions_id_seq'::regclass);


--
-- Name: taggings id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.taggings ALTER COLUMN id SET DEFAULT nextval('public.taggings_id_seq'::regclass);


--
-- Name: tags id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tags ALTER COLUMN id SET DEFAULT nextval('public.tags_id_seq'::regclass);


--
-- Name: tasks id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tasks ALTER COLUMN id SET DEFAULT nextval('public.tasks_id_seq'::regclass);


--
-- Name: test_exclusion_constraints id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_exclusion_constraints ALTER COLUMN id SET DEFAULT nextval('public.test_exclusion_constraints_id_seq'::regclass);


--
-- Name: test_unique_constraints id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints ALTER COLUMN id SET DEFAULT nextval('public.test_unique_constraints_id_seq'::regclass);


--
-- Name: test_with_keyword_column_name id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_with_keyword_column_name ALTER COLUMN id SET DEFAULT nextval('public.test_with_keyword_column_name_id_seq'::regclass);


--
-- Name: tires id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tires ALTER COLUMN id SET DEFAULT nextval('public.tires_id_seq'::regclass);


--
-- Name: toooooooooooooooooooooooooooooooooo_long_table_names id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.toooooooooooooooooooooooooooooooooo_long_table_names ALTER COLUMN id SET DEFAULT nextval('public.toooooooooooooooooooooooooooooooooo_long_table_names_id_seq'::regclass);


--
-- Name: topics id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.topics ALTER COLUMN id SET DEFAULT nextval('public.topics_id_seq'::regclass);


--
-- Name: toys toy_id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.toys ALTER COLUMN toy_id SET DEFAULT nextval('public.toys_toy_id_seq'::regclass);


--
-- Name: traffic_lights id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.traffic_lights ALTER COLUMN id SET DEFAULT nextval('public.traffic_lights_id_seq'::regclass);


--
-- Name: translations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.translations ALTER COLUMN id SET DEFAULT nextval('public.translations_id_seq'::regclass);


--
-- Name: treasures id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.treasures ALTER COLUMN id SET DEFAULT nextval('public.treasures_id_seq'::regclass);


--
-- Name: trees id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trees ALTER COLUMN id SET DEFAULT nextval('public.trees_id_seq'::regclass);


--
-- Name: triangles id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.triangles ALTER COLUMN id SET DEFAULT nextval('public.triangles_id_seq'::regclass);


--
-- Name: tuning_pegs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tuning_pegs ALTER COLUMN id SET DEFAULT nextval('public.tuning_pegs_id_seq'::regclass);


--
-- Name: unused_belongs_to id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.unused_belongs_to ALTER COLUMN id SET DEFAULT nextval('public.unused_belongs_to_id_seq'::regclass);


--
-- Name: unused_destroy_asyncs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.unused_destroy_asyncs ALTER COLUMN id SET DEFAULT nextval('public.unused_destroy_asyncs_id_seq'::regclass);


--
-- Name: user_comments_counts id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_comments_counts ALTER COLUMN id SET DEFAULT nextval('public.user_comments_counts_id_seq'::regclass);


--
-- Name: users id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users ALTER COLUMN id SET DEFAULT nextval('public.users_id_seq'::regclass);


--
-- Name: variants id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.variants ALTER COLUMN id SET DEFAULT nextval('public.variants_id_seq'::regclass);


--
-- Name: vegetables id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.vegetables ALTER COLUMN id SET DEFAULT nextval('public.vegetables_id_seq'::regclass);


--
-- Name: vertices id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.vertices ALTER COLUMN id SET DEFAULT nextval('public.vertices_id_seq'::regclass);


--
-- Name: warehouse-things id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."warehouse-things" ALTER COLUMN id SET DEFAULT nextval('public."warehouse-things_id_seq"'::regclass);


--
-- Name: weirds id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.weirds ALTER COLUMN id SET DEFAULT nextval('public.weirds_id_seq'::regclass);


--
-- Name: wheels id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.wheels ALTER COLUMN id SET DEFAULT nextval('public.wheels_id_seq'::regclass);


--
-- Name: zines id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.zines ALTER COLUMN id SET DEFAULT nextval('public.zines_id_seq'::regclass);


--
-- Name: 1_need_quoting 1_need_quoting_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."1_need_quoting"
    ADD CONSTRAINT "1_need_quoting_pkey" PRIMARY KEY (id);


--
-- Name: CamelCase CamelCase_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."CamelCase"
    ADD CONSTRAINT "CamelCase_pkey" PRIMARY KEY (id);


--
-- Name: accounts accounts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.accounts
    ADD CONSTRAINT accounts_pkey PRIMARY KEY (id);


--
-- Name: admin_accounts admin_accounts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_accounts
    ADD CONSTRAINT admin_accounts_pkey PRIMARY KEY (id);


--
-- Name: admin_user_jsons admin_user_jsons_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_user_jsons
    ADD CONSTRAINT admin_user_jsons_pkey PRIMARY KEY (id);


--
-- Name: admin_users admin_users_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.admin_users
    ADD CONSTRAINT admin_users_pkey PRIMARY KEY (id);


--
-- Name: aircraft aircraft_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.aircraft
    ADD CONSTRAINT aircraft_pkey PRIMARY KEY (id);


--
-- Name: ar_internal_metadata ar_internal_metadata_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ar_internal_metadata
    ADD CONSTRAINT ar_internal_metadata_pkey PRIMARY KEY (key);


--
-- Name: articles_magazines articles_magazines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles_magazines
    ADD CONSTRAINT articles_magazines_pkey PRIMARY KEY (id);


--
-- Name: articles articles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles
    ADD CONSTRAINT articles_pkey PRIMARY KEY (id);


--
-- Name: articles_tags articles_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.articles_tags
    ADD CONSTRAINT articles_tags_pkey PRIMARY KEY (id);


--
-- Name: attachments attachments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attachments
    ADD CONSTRAINT attachments_pkey PRIMARY KEY (id);


--
-- Name: audit_logs audit_logs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_logs
    ADD CONSTRAINT audit_logs_pkey PRIMARY KEY (id);


--
-- Name: author_addresses author_addresses_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.author_addresses
    ADD CONSTRAINT author_addresses_pkey PRIMARY KEY (id);


--
-- Name: author_favorites author_favorites_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.author_favorites
    ADD CONSTRAINT author_favorites_pkey PRIMARY KEY (id);


--
-- Name: authors authors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.authors
    ADD CONSTRAINT authors_pkey PRIMARY KEY (id);


--
-- Name: auto_id_tests auto_id_tests_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.auto_id_tests
    ADD CONSTRAINT auto_id_tests_pkey PRIMARY KEY (auto_id);


--
-- Name: bigint_array bigint_array_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bigint_array
    ADD CONSTRAINT bigint_array_pkey PRIMARY KEY (id);


--
-- Name: binaries binaries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.binaries
    ADD CONSTRAINT binaries_pkey PRIMARY KEY (id);


--
-- Name: birds birds_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.birds
    ADD CONSTRAINT birds_pkey PRIMARY KEY (id);


--
-- Name: book_identifiers book_identifiers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.book_identifiers
    ADD CONSTRAINT book_identifiers_pkey PRIMARY KEY (id);


--
-- Name: books books_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.books
    ADD CONSTRAINT books_pkey PRIMARY KEY (id);


--
-- Name: booleans booleans_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.booleans
    ADD CONSTRAINT booleans_pkey PRIMARY KEY (id);


--
-- Name: branches branches_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.branches
    ADD CONSTRAINT branches_pkey PRIMARY KEY (id);


--
-- Name: bulbs bulbs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bulbs
    ADD CONSTRAINT bulbs_pkey PRIMARY KEY ("ID");


--
-- Name: cake_designers cake_designers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cake_designers
    ADD CONSTRAINT cake_designers_pkey PRIMARY KEY (id);


--
-- Name: carriers carriers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.carriers
    ADD CONSTRAINT carriers_pkey PRIMARY KEY (id);


--
-- Name: cars cars_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cars
    ADD CONSTRAINT cars_pkey PRIMARY KEY (id);


--
-- Name: carts carts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.carts
    ADD CONSTRAINT carts_pkey PRIMARY KEY (shop_id, id);


--
-- Name: categories categories_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categories
    ADD CONSTRAINT categories_pkey PRIMARY KEY (id);


--
-- Name: categories_posts categories_posts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categories_posts
    ADD CONSTRAINT categories_posts_pkey PRIMARY KEY (id);


--
-- Name: categorizations categorizations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.categorizations
    ADD CONSTRAINT categorizations_pkey PRIMARY KEY (id);


--
-- Name: chat_messages_custom_pk chat_messages_custom_pk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.chat_messages_custom_pk
    ADD CONSTRAINT chat_messages_custom_pk_pkey PRIMARY KEY (message_id);


--
-- Name: chat_messages chat_messages_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.chat_messages
    ADD CONSTRAINT chat_messages_pkey PRIMARY KEY (id);


--
-- Name: chefs chefs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.chefs
    ADD CONSTRAINT chefs_pkey PRIMARY KEY (id);


--
-- Name: circles circles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.circles
    ADD CONSTRAINT circles_pkey PRIMARY KEY (id);


--
-- Name: citations citations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.citations
    ADD CONSTRAINT citations_pkey PRIMARY KEY (id);


--
-- Name: clothing_items clothing_items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clothing_items
    ADD CONSTRAINT clothing_items_pkey PRIMARY KEY (id);


--
-- Name: clubs clubs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clubs
    ADD CONSTRAINT clubs_pkey PRIMARY KEY (id);


--
-- Name: cold_jokes cold_jokes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cold_jokes
    ADD CONSTRAINT cold_jokes_pkey PRIMARY KEY (id);


--
-- Name: collections collections_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.collections
    ADD CONSTRAINT collections_pkey PRIMARY KEY (id);


--
-- Name: colnametests colnametests_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.colnametests
    ADD CONSTRAINT colnametests_pkey PRIMARY KEY (id);


--
-- Name: columns columns_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.columns
    ADD CONSTRAINT columns_pkey PRIMARY KEY (id);


--
-- Name: comment_overlapping_counter_caches comment_overlapping_counter_caches_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comment_overlapping_counter_caches
    ADD CONSTRAINT comment_overlapping_counter_caches_pkey PRIMARY KEY (id);


--
-- Name: comments comments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comments
    ADD CONSTRAINT comments_pkey PRIMARY KEY (id);


--
-- Name: companies companies_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.companies
    ADD CONSTRAINT companies_pkey PRIMARY KEY (id);


--
-- Name: computers computers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.computers
    ADD CONSTRAINT computers_pkey PRIMARY KEY (id);


--
-- Name: content content_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.content
    ADD CONSTRAINT content_pkey PRIMARY KEY (id);


--
-- Name: content_positions content_positions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.content_positions
    ADD CONSTRAINT content_positions_pkey PRIMARY KEY (id);


--
-- Name: contracts contracts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_pkey PRIMARY KEY (id);


--
-- Name: countries countries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.countries
    ADD CONSTRAINT countries_pkey PRIMARY KEY (country_id);


--
-- Name: countries_treaties countries_treaties_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.countries_treaties
    ADD CONSTRAINT countries_treaties_pkey PRIMARY KEY (country_id, treaty_id);


--
-- Name: cpk_authors cpk_authors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_authors
    ADD CONSTRAINT cpk_authors_pkey PRIMARY KEY (id);


--
-- Name: cpk_books cpk_books_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_books
    ADD CONSTRAINT cpk_books_pkey PRIMARY KEY (author_id, id);


--
-- Name: cpk_car_reviews cpk_car_reviews_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_car_reviews
    ADD CONSTRAINT cpk_car_reviews_pkey PRIMARY KEY (id);


--
-- Name: cpk_cars cpk_cars_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_cars
    ADD CONSTRAINT cpk_cars_pkey PRIMARY KEY (make, model);


--
-- Name: cpk_chapters cpk_chapters_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_chapters
    ADD CONSTRAINT cpk_chapters_pkey PRIMARY KEY (author_id, id);


--
-- Name: cpk_comments cpk_comments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_comments
    ADD CONSTRAINT cpk_comments_pkey PRIMARY KEY (id);


--
-- Name: cpk_order_agreements cpk_order_agreements_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_order_agreements
    ADD CONSTRAINT cpk_order_agreements_pkey PRIMARY KEY (id);


--
-- Name: cpk_order_tags cpk_order_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_order_tags
    ADD CONSTRAINT cpk_order_tags_pkey PRIMARY KEY (order_id, tag_id);


--
-- Name: cpk_orders cpk_orders_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_orders
    ADD CONSTRAINT cpk_orders_pkey PRIMARY KEY (id);


--
-- Name: cpk_postgresql_identity_table cpk_postgresql_identity_table_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_postgresql_identity_table
    ADD CONSTRAINT cpk_postgresql_identity_table_pkey PRIMARY KEY (another_id, id);


--
-- Name: cpk_posts cpk_posts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_posts
    ADD CONSTRAINT cpk_posts_pkey PRIMARY KEY (title, author);


--
-- Name: cpk_posts_tags cpk_posts_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_posts_tags
    ADD CONSTRAINT cpk_posts_tags_pkey PRIMARY KEY (id);


--
-- Name: cpk_reviews cpk_reviews_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_reviews
    ADD CONSTRAINT cpk_reviews_pkey PRIMARY KEY (id);


--
-- Name: cpk_tags cpk_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cpk_tags
    ADD CONSTRAINT cpk_tags_pkey PRIMARY KEY (id);


--
-- Name: customer_carriers customer_carriers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.customer_carriers
    ADD CONSTRAINT customer_carriers_pkey PRIMARY KEY (id);


--
-- Name: customers customers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.customers
    ADD CONSTRAINT customers_pkey PRIMARY KEY (id);


--
-- Name: defaults defaults_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.defaults
    ADD CONSTRAINT defaults_pkey PRIMARY KEY (id);


--
-- Name: departments departments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.departments
    ADD CONSTRAINT departments_pkey PRIMARY KEY (id);


--
-- Name: destroy_async_parent_soft_deletes destroy_async_parent_soft_deletes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.destroy_async_parent_soft_deletes
    ADD CONSTRAINT destroy_async_parent_soft_deletes_pkey PRIMARY KEY (id);


--
-- Name: destroy_async_parents destroy_async_parents_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.destroy_async_parents
    ADD CONSTRAINT destroy_async_parents_pkey PRIMARY KEY (parent_id);


--
-- Name: developers developers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.developers
    ADD CONSTRAINT developers_pkey PRIMARY KEY (id);


--
-- Name: discounts discounts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.discounts
    ADD CONSTRAINT discounts_pkey PRIMARY KEY (id);


--
-- Name: dl_keyed_belongs_to_soft_deletes dl_keyed_belongs_to_soft_deletes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_belongs_to_soft_deletes
    ADD CONSTRAINT dl_keyed_belongs_to_soft_deletes_pkey PRIMARY KEY (id);


--
-- Name: dl_keyed_belongs_tos dl_keyed_belongs_tos_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_belongs_tos
    ADD CONSTRAINT dl_keyed_belongs_tos_pkey PRIMARY KEY (belongs_key);


--
-- Name: dl_keyed_has_manies dl_keyed_has_manies_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_manies
    ADD CONSTRAINT dl_keyed_has_manies_pkey PRIMARY KEY (many_key);


--
-- Name: dl_keyed_has_many_throughs dl_keyed_has_many_throughs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_many_throughs
    ADD CONSTRAINT dl_keyed_has_many_throughs_pkey PRIMARY KEY (through_key);


--
-- Name: dl_keyed_has_ones dl_keyed_has_ones_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_has_ones
    ADD CONSTRAINT dl_keyed_has_ones_pkey PRIMARY KEY (has_one_key);


--
-- Name: dl_keyed_joins dl_keyed_joins_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dl_keyed_joins
    ADD CONSTRAINT dl_keyed_joins_pkey PRIMARY KEY (joins_key);


--
-- Name: dog_lovers dog_lovers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dog_lovers
    ADD CONSTRAINT dog_lovers_pkey PRIMARY KEY (id);


--
-- Name: dogs dogs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.dogs
    ADD CONSTRAINT dogs_pkey PRIMARY KEY (id);


--
-- Name: doubloons doubloons_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.doubloons
    ADD CONSTRAINT doubloons_pkey PRIMARY KEY (id);


--
-- Name: drink_designers drink_designers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.drink_designers
    ADD CONSTRAINT drink_designers_pkey PRIMARY KEY (id);


--
-- Name: editors editors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.editors
    ADD CONSTRAINT editors_pkey PRIMARY KEY (id);


--
-- Name: editorships editorships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.editorships
    ADD CONSTRAINT editorships_pkey PRIMARY KEY (id);


--
-- Name: electrons electrons_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.electrons
    ADD CONSTRAINT electrons_pkey PRIMARY KEY (id);


--
-- Name: encrypted_books encrypted_books_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.encrypted_books
    ADD CONSTRAINT encrypted_books_pkey PRIMARY KEY (id);


--
-- Name: engines engines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.engines
    ADD CONSTRAINT engines_pkey PRIMARY KEY (id);


--
-- Name: enrollments enrollments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.enrollments
    ADD CONSTRAINT enrollments_pkey PRIMARY KEY (id);


--
-- Name: entrants entrants_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.entrants
    ADD CONSTRAINT entrants_pkey PRIMARY KEY (id);


--
-- Name: entries entries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.entries
    ADD CONSTRAINT entries_pkey PRIMARY KEY (id);


--
-- Name: essays essays_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.essays
    ADD CONSTRAINT essays_pkey PRIMARY KEY (id);


--
-- Name: events events_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.events
    ADD CONSTRAINT events_pkey PRIMARY KEY (id);


--
-- Name: eyes eyes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.eyes
    ADD CONSTRAINT eyes_pkey PRIMARY KEY (id);


--
-- Name: faces faces_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.faces
    ADD CONSTRAINT faces_pkey PRIMARY KEY (id);


--
-- Name: families families_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.families
    ADD CONSTRAINT families_pkey PRIMARY KEY (id);


--
-- Name: family_trees family_trees_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.family_trees
    ADD CONSTRAINT family_trees_pkey PRIMARY KEY (id);


--
-- Name: fk_object_to_point_tos fk_object_to_point_tos_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_object_to_point_tos
    ADD CONSTRAINT fk_object_to_point_tos_pkey PRIMARY KEY (id);


--
-- Name: fk_pointing_to_non_existent_objects fk_pointing_to_non_existent_objects_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_pointing_to_non_existent_objects
    ADD CONSTRAINT fk_pointing_to_non_existent_objects_pkey PRIMARY KEY (id);


--
-- Name: fk_test_has_fk fk_test_has_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_test_has_fk
    ADD CONSTRAINT fk_test_has_fk_pkey PRIMARY KEY (id);


--
-- Name: fk_test_has_pk fk_test_has_pk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_test_has_pk
    ADD CONSTRAINT fk_test_has_pk_pkey PRIMARY KEY (pk_id);


--
-- Name: friendships friendships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.friendships
    ADD CONSTRAINT friendships_pkey PRIMARY KEY (id);


--
-- Name: frogs frogs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.frogs
    ADD CONSTRAINT frogs_pkey PRIMARY KEY (id);


--
-- Name: funny_jokes funny_jokes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.funny_jokes
    ADD CONSTRAINT funny_jokes_pkey PRIMARY KEY (id);


--
-- Name: guids guids_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.guids
    ADD CONSTRAINT guids_pkey PRIMARY KEY (id);


--
-- Name: guitars guitars_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.guitars
    ADD CONSTRAINT guitars_pkey PRIMARY KEY (id);


--
-- Name: hardbacks hardbacks_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.hardbacks
    ADD CONSTRAINT hardbacks_pkey PRIMARY KEY (id);


--
-- Name: having having_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."having"
    ADD CONSTRAINT having_pkey PRIMARY KEY (id);


--
-- Name: hotels hotels_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.hotels
    ADD CONSTRAINT hotels_pkey PRIMARY KEY (id);


--
-- Name: humans humans_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.humans
    ADD CONSTRAINT humans_pkey PRIMARY KEY (id);


--
-- Name: images images_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.images
    ADD CONSTRAINT images_pkey PRIMARY KEY (id);


--
-- Name: inept_wizards inept_wizards_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.inept_wizards
    ADD CONSTRAINT inept_wizards_pkey PRIMARY KEY (id);


--
-- Name: integer_limits integer_limits_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.integer_limits
    ADD CONSTRAINT integer_limits_pkey PRIMARY KEY (id);


--
-- Name: interests interests_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.interests
    ADD CONSTRAINT interests_pkey PRIMARY KEY (id);


--
-- Name: invoices invoices_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.invoices
    ADD CONSTRAINT invoices_pkey PRIMARY KEY (id);


--
-- Name: iris iris_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.iris
    ADD CONSTRAINT iris_pkey PRIMARY KEY (id);


--
-- Name: items items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.items
    ADD CONSTRAINT items_pkey PRIMARY KEY (id);


--
-- Name: jobs jobs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.jobs
    ADD CONSTRAINT jobs_pkey PRIMARY KEY (id);


--
-- Name: keyboards keyboards_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.keyboards
    ADD CONSTRAINT keyboards_pkey PRIMARY KEY (key_number);


--
-- Name: kitchens kitchens_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.kitchens
    ADD CONSTRAINT kitchens_pkey PRIMARY KEY (id);


--
-- Name: legacy_things legacy_things_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.legacy_things
    ADD CONSTRAINT legacy_things_pkey PRIMARY KEY (id);


--
-- Name: lessons lessons_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lessons
    ADD CONSTRAINT lessons_pkey PRIMARY KEY (id);


--
-- Name: limitless_fields limitless_fields_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.limitless_fields
    ADD CONSTRAINT limitless_fields_pkey PRIMARY KEY (id);


--
-- Name: line_item_discount_applications line_item_discount_applications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.line_item_discount_applications
    ADD CONSTRAINT line_item_discount_applications_pkey PRIMARY KEY (id);


--
-- Name: line_items line_items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.line_items
    ADD CONSTRAINT line_items_pkey PRIMARY KEY (id);


--
-- Name: lint_models lint_models_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lint_models
    ADD CONSTRAINT lint_models_pkey PRIMARY KEY (id);


--
-- Name: lions lions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lions
    ADD CONSTRAINT lions_pkey PRIMARY KEY (id);


--
-- Name: liquid liquid_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.liquid
    ADD CONSTRAINT liquid_pkey PRIMARY KEY (id);


--
-- Name: lock_without_defaults_cust lock_without_defaults_cust_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lock_without_defaults_cust
    ADD CONSTRAINT lock_without_defaults_cust_pkey PRIMARY KEY (id);


--
-- Name: lock_without_defaults lock_without_defaults_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lock_without_defaults
    ADD CONSTRAINT lock_without_defaults_pkey PRIMARY KEY (id);


--
-- Name: magazines magazines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.magazines
    ADD CONSTRAINT magazines_pkey PRIMARY KEY (id);


--
-- Name: member_details member_details_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.member_details
    ADD CONSTRAINT member_details_pkey PRIMARY KEY (id);


--
-- Name: member_types member_types_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.member_types
    ADD CONSTRAINT member_types_pkey PRIMARY KEY (id);


--
-- Name: members members_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.members
    ADD CONSTRAINT members_pkey PRIMARY KEY (id);


--
-- Name: memberships memberships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.memberships
    ADD CONSTRAINT memberships_pkey PRIMARY KEY (id);


--
-- Name: mentors mentors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mentors
    ADD CONSTRAINT mentors_pkey PRIMARY KEY (id);


--
-- Name: messages messages_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.messages
    ADD CONSTRAINT messages_pkey PRIMARY KEY (id);


--
-- Name: mice mice_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mice
    ADD CONSTRAINT mice_pkey PRIMARY KEY (id);


--
-- Name: minimalistics minimalistics_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.minimalistics
    ADD CONSTRAINT minimalistics_pkey PRIMARY KEY (id);


--
-- Name: mixed_case_monkeys mixed_case_monkeys_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mixed_case_monkeys
    ADD CONSTRAINT mixed_case_monkeys_pkey PRIMARY KEY ("monkeyID");


--
-- Name: mixins mixins_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mixins
    ADD CONSTRAINT mixins_pkey PRIMARY KEY (id);


--
-- Name: molecules molecules_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.molecules
    ADD CONSTRAINT molecules_pkey PRIMARY KEY (id);


--
-- Name: movies movies_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.movies
    ADD CONSTRAINT movies_pkey PRIMARY KEY (movieid);


--
-- Name: nodes nodes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.nodes
    ADD CONSTRAINT nodes_pkey PRIMARY KEY (id);


--
-- Name: non_poly_ones non_poly_ones_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.non_poly_ones
    ADD CONSTRAINT non_poly_ones_pkey PRIMARY KEY (id);


--
-- Name: non_poly_twos non_poly_twos_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.non_poly_twos
    ADD CONSTRAINT non_poly_twos_pkey PRIMARY KEY (id);


--
-- Name: notifications notifications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notifications
    ADD CONSTRAINT notifications_pkey PRIMARY KEY (id);


--
-- Name: numeric_data numeric_data_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.numeric_data
    ADD CONSTRAINT numeric_data_pkey PRIMARY KEY (id);


--
-- Name: old_cars old_cars_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.old_cars
    ADD CONSTRAINT old_cars_pkey PRIMARY KEY (id);


--
-- Name: orders orders_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_pkey PRIMARY KEY (id);


--
-- Name: organizations organizations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organizations
    ADD CONSTRAINT organizations_pkey PRIMARY KEY (id);


--
-- Name: overloaded_types overloaded_types_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overloaded_types
    ADD CONSTRAINT overloaded_types_pkey PRIMARY KEY (id);


--
-- Name: owners owners_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.owners
    ADD CONSTRAINT owners_pkey PRIMARY KEY (owner_id);


--
-- Name: paint_colors paint_colors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paint_colors
    ADD CONSTRAINT paint_colors_pkey PRIMARY KEY (id);


--
-- Name: paint_textures paint_textures_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paint_textures
    ADD CONSTRAINT paint_textures_pkey PRIMARY KEY (id);


--
-- Name: paragraphs paragraphs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.paragraphs
    ADD CONSTRAINT paragraphs_pkey PRIMARY KEY (id);


--
-- Name: parrots parrots_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots
    ADD CONSTRAINT parrots_pkey PRIMARY KEY (id);


--
-- Name: people people_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.people
    ADD CONSTRAINT people_pkey PRIMARY KEY (id);


--
-- Name: personal_legacy_things personal_legacy_things_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.personal_legacy_things
    ADD CONSTRAINT personal_legacy_things_pkey PRIMARY KEY (id);


--
-- Name: pets pets_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pets
    ADD CONSTRAINT pets_pkey PRIMARY KEY (pet_id);


--
-- Name: pets_treasures pets_treasures_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pets_treasures
    ADD CONSTRAINT pets_treasures_pkey PRIMARY KEY (id);


--
-- Name: pirates pirates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pirates
    ADD CONSTRAINT pirates_pkey PRIMARY KEY (id);


--
-- Name: post_comments_counts post_comments_counts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.post_comments_counts
    ADD CONSTRAINT post_comments_counts_pkey PRIMARY KEY (id);


--
-- Name: postesques postesques_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postesques
    ADD CONSTRAINT postesques_pkey PRIMARY KEY (id);


--
-- Name: postgresql_identity_table postgresql_identity_table_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_identity_table
    ADD CONSTRAINT postgresql_identity_table_pkey PRIMARY KEY (id);


--
-- Name: postgresql_oids postgresql_oids_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_oids
    ADD CONSTRAINT postgresql_oids_pkey PRIMARY KEY (id);


--
-- Name: postgresql_partitioned_table_parent postgresql_partitioned_table_parent_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_partitioned_table_parent
    ADD CONSTRAINT postgresql_partitioned_table_parent_pkey PRIMARY KEY (id);


--
-- Name: postgresql_times postgresql_times_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_times
    ADD CONSTRAINT postgresql_times_pkey PRIMARY KEY (id);


--
-- Name: postgresql_timestamp_with_zones postgresql_timestamp_with_zones_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.postgresql_timestamp_with_zones
    ADD CONSTRAINT postgresql_timestamp_with_zones_pkey PRIMARY KEY (id);


--
-- Name: posts posts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.posts
    ADD CONSTRAINT posts_pkey PRIMARY KEY (id);


--
-- Name: price_estimates price_estimates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.price_estimates
    ADD CONSTRAINT price_estimates_pkey PRIMARY KEY (id);


--
-- Name: prisoners prisoners_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.prisoners
    ADD CONSTRAINT prisoners_pkey PRIMARY KEY (id);


--
-- Name: product_types product_types_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.product_types
    ADD CONSTRAINT product_types_pkey PRIMARY KEY (id);


--
-- Name: products products_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.products
    ADD CONSTRAINT products_pkey PRIMARY KEY (id);


--
-- Name: program_offerings program_offerings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.program_offerings
    ADD CONSTRAINT program_offerings_pkey PRIMARY KEY (id);


--
-- Name: programs programs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.programs
    ADD CONSTRAINT programs_pkey PRIMARY KEY (id);


--
-- Name: projects projects_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.projects
    ADD CONSTRAINT projects_pkey PRIMARY KEY (id);


--
-- Name: publications publications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.publications
    ADD CONSTRAINT publications_pkey PRIMARY KEY (id);


--
-- Name: randomly_named_table1 randomly_named_table1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table1
    ADD CONSTRAINT randomly_named_table1_pkey PRIMARY KEY (id);


--
-- Name: randomly_named_table2 randomly_named_table2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table2
    ADD CONSTRAINT randomly_named_table2_pkey PRIMARY KEY (id);


--
-- Name: randomly_named_table3 randomly_named_table3_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.randomly_named_table3
    ADD CONSTRAINT randomly_named_table3_pkey PRIMARY KEY (id);


--
-- Name: ratings ratings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ratings
    ADD CONSTRAINT ratings_pkey PRIMARY KEY (id);


--
-- Name: readers readers_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.readers
    ADD CONSTRAINT readers_pkey PRIMARY KEY (id);


--
-- Name: recipes recipes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.recipes
    ADD CONSTRAINT recipes_pkey PRIMARY KEY (id);


--
-- Name: recipients recipients_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.recipients
    ADD CONSTRAINT recipients_pkey PRIMARY KEY (id);


--
-- Name: records records_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.records
    ADD CONSTRAINT records_pkey PRIMARY KEY (id);


--
-- Name: references references_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."references"
    ADD CONSTRAINT references_pkey PRIMARY KEY (id);


--
-- Name: rooms rooms_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rooms
    ADD CONSTRAINT rooms_pkey PRIMARY KEY (id);


--
-- Name: schema_migrations schema_migrations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.schema_migrations
    ADD CONSTRAINT schema_migrations_pkey PRIMARY KEY (version);


--
-- Name: sections sections_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sections
    ADD CONSTRAINT sections_pkey PRIMARY KEY (id);


--
-- Name: seminars seminars_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.seminars
    ADD CONSTRAINT seminars_pkey PRIMARY KEY (id);


--
-- Name: serialized_posts serialized_posts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.serialized_posts
    ADD CONSTRAINT serialized_posts_pkey PRIMARY KEY (id);


--
-- Name: sessions sessions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sessions
    ADD CONSTRAINT sessions_pkey PRIMARY KEY (id);


--
-- Name: shape_expressions shape_expressions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shape_expressions
    ADD CONSTRAINT shape_expressions_pkey PRIMARY KEY (id);


--
-- Name: sharded_blog_posts sharded_blog_posts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blog_posts
    ADD CONSTRAINT sharded_blog_posts_pkey PRIMARY KEY (id);


--
-- Name: sharded_blog_posts_tags sharded_blog_posts_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blog_posts_tags
    ADD CONSTRAINT sharded_blog_posts_tags_pkey PRIMARY KEY (id);


--
-- Name: sharded_blogs sharded_blogs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_blogs
    ADD CONSTRAINT sharded_blogs_pkey PRIMARY KEY (id);


--
-- Name: sharded_comments sharded_comments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_comments
    ADD CONSTRAINT sharded_comments_pkey PRIMARY KEY (id);


--
-- Name: sharded_tags sharded_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sharded_tags
    ADD CONSTRAINT sharded_tags_pkey PRIMARY KEY (id);


--
-- Name: ship_parts ship_parts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ship_parts
    ADD CONSTRAINT ship_parts_pkey PRIMARY KEY (id);


--
-- Name: shipping_line_discount_applications shipping_line_discount_applications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shipping_line_discount_applications
    ADD CONSTRAINT shipping_line_discount_applications_pkey PRIMARY KEY (id);


--
-- Name: shipping_lines shipping_lines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shipping_lines
    ADD CONSTRAINT shipping_lines_pkey PRIMARY KEY (id);


--
-- Name: ships ships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ships
    ADD CONSTRAINT ships_pkey PRIMARY KEY (id);


--
-- Name: shop_accounts shop_accounts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shop_accounts
    ADD CONSTRAINT shop_accounts_pkey PRIMARY KEY (id);


--
-- Name: sinks sinks_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sinks
    ADD CONSTRAINT sinks_pkey PRIMARY KEY (id);


--
-- Name: sponsors sponsors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sponsors
    ADD CONSTRAINT sponsors_pkey PRIMARY KEY (id);


--
-- Name: squares squares_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.squares
    ADD CONSTRAINT squares_pkey PRIMARY KEY (id);


--
-- Name: squeaks squeaks_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.squeaks
    ADD CONSTRAINT squeaks_pkey PRIMARY KEY (id);


--
-- Name: strict_zines strict_zines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.strict_zines
    ADD CONSTRAINT strict_zines_pkey PRIMARY KEY (id);


--
-- Name: students students_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.students
    ADD CONSTRAINT students_pkey PRIMARY KEY (id);


--
-- Name: subscriptions subscriptions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.subscriptions
    ADD CONSTRAINT subscriptions_pkey PRIMARY KEY (id);


--
-- Name: taggings taggings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.taggings
    ADD CONSTRAINT taggings_pkey PRIMARY KEY (id);


--
-- Name: tags tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tags
    ADD CONSTRAINT tags_pkey PRIMARY KEY (id);


--
-- Name: tasks tasks_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tasks
    ADD CONSTRAINT tasks_pkey PRIMARY KEY (id);


--
-- Name: test_exclusion_constraints test_exclusion_constraints_date_overlap; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_exclusion_constraints
    ADD CONSTRAINT test_exclusion_constraints_date_overlap EXCLUDE USING gist (daterange(start_date, end_date) WITH &&) WHERE (((start_date IS NOT NULL) AND (end_date IS NOT NULL)));


--
-- Name: test_exclusion_constraints test_exclusion_constraints_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_exclusion_constraints
    ADD CONSTRAINT test_exclusion_constraints_pkey PRIMARY KEY (id);


--
-- Name: test_exclusion_constraints test_exclusion_constraints_transaction_overlap; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_exclusion_constraints
    ADD CONSTRAINT test_exclusion_constraints_transaction_overlap EXCLUDE USING gist (daterange(transaction_from, transaction_to) WITH &&) WHERE (((transaction_from IS NOT NULL) AND (transaction_to IS NOT NULL))) DEFERRABLE INITIALLY DEFERRED;


--
-- Name: test_exclusion_constraints test_exclusion_constraints_valid_overlap; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_exclusion_constraints
    ADD CONSTRAINT test_exclusion_constraints_valid_overlap EXCLUDE USING gist (daterange(valid_from, valid_to) WITH &&) WHERE (((valid_from IS NOT NULL) AND (valid_to IS NOT NULL))) DEFERRABLE;


--
-- Name: test_unique_constraints test_unique_constraints_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints
    ADD CONSTRAINT test_unique_constraints_pkey PRIMARY KEY (id);


--
-- Name: test_unique_constraints test_unique_constraints_position_deferrable_deferred; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints
    ADD CONSTRAINT test_unique_constraints_position_deferrable_deferred UNIQUE (position_3) DEFERRABLE INITIALLY DEFERRED;


--
-- Name: test_unique_constraints test_unique_constraints_position_deferrable_false; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints
    ADD CONSTRAINT test_unique_constraints_position_deferrable_false UNIQUE (position_1);


--
-- Name: test_unique_constraints test_unique_constraints_position_deferrable_immediate; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints
    ADD CONSTRAINT test_unique_constraints_position_deferrable_immediate UNIQUE (position_2) DEFERRABLE;


--
-- Name: test_unique_constraints test_unique_constraints_position_nulls_not_distinct; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_unique_constraints
    ADD CONSTRAINT test_unique_constraints_position_nulls_not_distinct UNIQUE NULLS NOT DISTINCT (position_4);


--
-- Name: test_with_keyword_column_name test_with_keyword_column_name_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_with_keyword_column_name
    ADD CONSTRAINT test_with_keyword_column_name_pkey PRIMARY KEY (id);


--
-- Name: tires tires_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tires
    ADD CONSTRAINT tires_pkey PRIMARY KEY (id);


--
-- Name: toooooooooooooooooooooooooooooooooo_long_table_names toooooooooooooooooooooooooooooooooo_long_table_names_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.toooooooooooooooooooooooooooooooooo_long_table_names
    ADD CONSTRAINT toooooooooooooooooooooooooooooooooo_long_table_names_pkey PRIMARY KEY (id);


--
-- Name: topics topics_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.topics
    ADD CONSTRAINT topics_pkey PRIMARY KEY (id);


--
-- Name: toys toys_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.toys
    ADD CONSTRAINT toys_pkey PRIMARY KEY (toy_id);


--
-- Name: traffic_lights traffic_lights_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.traffic_lights
    ADD CONSTRAINT traffic_lights_pkey PRIMARY KEY (id);


--
-- Name: translations translations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.translations
    ADD CONSTRAINT translations_pkey PRIMARY KEY (id);


--
-- Name: treasures treasures_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.treasures
    ADD CONSTRAINT treasures_pkey PRIMARY KEY (id);


--
-- Name: treaties treaties_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.treaties
    ADD CONSTRAINT treaties_pkey PRIMARY KEY (treaty_id);


--
-- Name: trees trees_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trees
    ADD CONSTRAINT trees_pkey PRIMARY KEY (id);


--
-- Name: triangles triangles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.triangles
    ADD CONSTRAINT triangles_pkey PRIMARY KEY (id);


--
-- Name: tuning_pegs tuning_pegs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tuning_pegs
    ADD CONSTRAINT tuning_pegs_pkey PRIMARY KEY (id);


--
-- Name: unused_belongs_to unused_belongs_to_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.unused_belongs_to
    ADD CONSTRAINT unused_belongs_to_pkey PRIMARY KEY (id);


--
-- Name: unused_destroy_asyncs unused_destroy_asyncs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.unused_destroy_asyncs
    ADD CONSTRAINT unused_destroy_asyncs_pkey PRIMARY KEY (id);


--
-- Name: user_comments_counts user_comments_counts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_comments_counts
    ADD CONSTRAINT user_comments_counts_pkey PRIMARY KEY (id);


--
-- Name: users users_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);


--
-- Name: uuid_children uuid_children_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_children
    ADD CONSTRAINT uuid_children_pkey PRIMARY KEY (id);


--
-- Name: uuid_comments uuid_comments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_comments
    ADD CONSTRAINT uuid_comments_pkey PRIMARY KEY (uuid);


--
-- Name: uuid_entries uuid_entries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_entries
    ADD CONSTRAINT uuid_entries_pkey PRIMARY KEY (uuid);


--
-- Name: uuid_items uuid_items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_items
    ADD CONSTRAINT uuid_items_pkey PRIMARY KEY (uuid);


--
-- Name: uuid_messages uuid_messages_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_messages
    ADD CONSTRAINT uuid_messages_pkey PRIMARY KEY (uuid);


--
-- Name: uuid_parents uuid_parents_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uuid_parents
    ADD CONSTRAINT uuid_parents_pkey PRIMARY KEY (id);


--
-- Name: variants variants_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.variants
    ADD CONSTRAINT variants_pkey PRIMARY KEY (id);


--
-- Name: vegetables vegetables_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.vegetables
    ADD CONSTRAINT vegetables_pkey PRIMARY KEY (id);


--
-- Name: vertices vertices_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.vertices
    ADD CONSTRAINT vertices_pkey PRIMARY KEY (id);


--
-- Name: warehouse-things warehouse-things_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public."warehouse-things"
    ADD CONSTRAINT "warehouse-things_pkey" PRIMARY KEY (id);


--
-- Name: weirds weirds_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.weirds
    ADD CONSTRAINT weirds_pkey PRIMARY KEY (id);


--
-- Name: wheels wheels_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.wheels
    ADD CONSTRAINT wheels_pkey PRIMARY KEY (id);


--
-- Name: zines zines_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.zines
    ADD CONSTRAINT zines_pkey PRIMARY KEY (id);


--
-- Name: company_expression_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_expression_index ON public.companies USING btree ((
CASE
    WHEN (rating > 0) THEN lower((name)::text)
    ELSE NULL::text
END) DESC);


--
-- Name: company_include_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_include_index ON public.companies USING btree (firm_id, type) INCLUDE (name, account_id);


--
-- Name: company_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_index ON public.companies USING btree (firm_id, type, rating DESC);


--
-- Name: company_name_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_name_index ON public.companies USING btree (name);


--
-- Name: company_nulls_not_distinct; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_nulls_not_distinct ON public.companies USING btree (firm_id) NULLS NOT DISTINCT;


--
-- Name: company_partial_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX company_partial_index ON public.companies USING btree (firm_id, type) WHERE (rating > 10);


--
-- Name: index_admin_user_jsons_on_account_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_admin_user_jsons_on_account_id ON public.admin_user_jsons USING btree (account_id);


--
-- Name: index_admin_users_on_account_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_admin_users_on_account_id ON public.admin_users USING btree (account_id);


--
-- Name: index_articles_magazines_on_article_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_articles_magazines_on_article_id ON public.articles_magazines USING btree (article_id);


--
-- Name: index_articles_magazines_on_magazine_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_articles_magazines_on_magazine_id ON public.articles_magazines USING btree (magazine_id);


--
-- Name: index_articles_tags_on_article_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_articles_tags_on_article_id ON public.articles_tags USING btree (article_id);


--
-- Name: index_articles_tags_on_tag_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_articles_tags_on_tag_id ON public.articles_tags USING btree (tag_id);


--
-- Name: index_attachments_on_record; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_attachments_on_record ON public.attachments USING btree (record_type, record_id);


--
-- Name: index_authors_on_author_address_extra_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_authors_on_author_address_extra_id ON public.authors USING btree (author_address_extra_id);


--
-- Name: index_authors_on_author_address_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_authors_on_author_address_id ON public.authors USING btree (author_address_id);


--
-- Name: index_book_identifiers_on_book_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_book_identifiers_on_book_id ON public.book_identifiers USING btree (book_id);


--
-- Name: index_books_on_author_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_books_on_author_id ON public.books USING btree (author_id);


--
-- Name: index_books_on_author_id_and_name; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_books_on_author_id_and_name ON public.books USING btree (author_id, name);


--
-- Name: index_books_on_isbn; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_books_on_isbn ON public.books USING btree (isbn) WHERE (published_on IS NOT NULL);


--
-- Name: index_books_on_lower_external_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_books_on_lower_external_id ON public.books USING btree (lower((external_id)::text));


--
-- Name: index_branches_on_branch_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_branches_on_branch_id ON public.branches USING btree (branch_id);


--
-- Name: index_cars_on_person_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_cars_on_person_id ON public.cars USING btree (person_id);


--
-- Name: index_carts_on_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_carts_on_id ON public.carts USING btree (id);


--
-- Name: index_citations_on_book1_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_citations_on_book1_id ON public.citations USING btree (book1_id);


--
-- Name: index_citations_on_book2_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_citations_on_book2_id ON public.citations USING btree (book2_id);


--
-- Name: index_citations_on_citation_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_citations_on_citation_id ON public.citations USING btree (citation_id);


--
-- Name: index_clothing_items_on_clothing_type_and_color; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clothing_items_on_clothing_type_and_color ON public.clothing_items USING btree (clothing_type, color);


--
-- Name: index_columns_on_record_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_columns_on_record_id ON public.columns USING btree (record_id);


--
-- Name: index_comments_on_author; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_comments_on_author ON public.comments USING btree (author_type, author_id);


--
-- Name: index_companies_on_name_and_description; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_companies_on_name_and_description ON public.companies USING btree (name, description);


--
-- Name: index_companies_on_name_and_rating; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_companies_on_name_and_rating ON public.companies USING btree (name DESC, rating DESC);


--
-- Name: index_computers_developers_on_computer_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_computers_developers_on_computer_id ON public.computers_developers USING btree (computer_id);


--
-- Name: index_computers_developers_on_developer_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_computers_developers_on_developer_id ON public.computers_developers USING btree (developer_id);


--
-- Name: index_content_on_book_destroy_async_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_content_on_book_destroy_async_id ON public.content USING btree (book_destroy_async_id);


--
-- Name: index_content_on_book_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_content_on_book_id ON public.content USING btree (book_id);


--
-- Name: index_cpk_order_agreements_on_order_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_cpk_order_agreements_on_order_id ON public.cpk_order_agreements USING btree (order_id);


--
-- Name: index_customer_carriers_on_carrier_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_customer_carriers_on_carrier_id ON public.customer_carriers USING btree (carrier_id);


--
-- Name: index_customer_carriers_on_customer_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_customer_carriers_on_customer_id ON public.customer_carriers USING btree (customer_id);


--
-- Name: index_dl_keyed_belongs_tos_on_destroy_async_parent_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_belongs_tos_on_destroy_async_parent_id ON public.dl_keyed_belongs_tos USING btree (destroy_async_parent_id);


--
-- Name: index_dl_keyed_has_manies_on_destroy_async_parent_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_has_manies_on_destroy_async_parent_id ON public.dl_keyed_has_manies USING btree (destroy_async_parent_id);


--
-- Name: index_dl_keyed_has_ones_on_destroy_async_parent_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_has_ones_on_destroy_async_parent_id ON public.dl_keyed_has_ones USING btree (destroy_async_parent_id);


--
-- Name: index_dl_keyed_has_ones_on_destroy_async_parent_soft_delete_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_has_ones_on_destroy_async_parent_soft_delete_id ON public.dl_keyed_has_ones USING btree (destroy_async_parent_soft_delete_id);


--
-- Name: index_dl_keyed_joins_on_destroy_async_parent_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_joins_on_destroy_async_parent_id ON public.dl_keyed_joins USING btree (destroy_async_parent_id);


--
-- Name: index_dl_keyed_joins_on_dl_keyed_has_many_through_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_dl_keyed_joins_on_dl_keyed_has_many_through_id ON public.dl_keyed_joins USING btree (dl_keyed_has_many_through_id);


--
-- Name: index_encrypted_books_on_author_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_encrypted_books_on_author_id ON public.encrypted_books USING btree (author_id);


--
-- Name: index_essays_on_book_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_essays_on_book_id ON public.essays USING btree (book_id);


--
-- Name: index_family_trees_on_family_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_family_trees_on_family_id ON public.family_trees USING btree (family_id);


--
-- Name: index_family_trees_on_member_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_family_trees_on_member_id ON public.family_trees USING btree (member_id);


--
-- Name: index_fk_test_has_fk_on_fk_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_fk_test_has_fk_on_fk_id ON public.fk_test_has_fk USING btree (fk_id);


--
-- Name: index_iris_on_eye_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_iris_on_eye_id ON public.iris USING btree (eye_id);


--
-- Name: index_jobs_pool_on_job_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_jobs_pool_on_job_id ON public.jobs_pool USING btree (job_id);


--
-- Name: index_jobs_pool_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_jobs_pool_on_user_id ON public.jobs_pool USING btree (user_id);


--
-- Name: index_lessons_students_on_lesson_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_lessons_students_on_lesson_id ON public.lessons_students USING btree (lesson_id);


--
-- Name: index_lessons_students_on_student_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_lessons_students_on_student_id ON public.lessons_students USING btree (student_id);


--
-- Name: index_measurements_on_logdate_and_city_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_measurements_on_logdate_and_city_id ON ONLY public.measurements USING btree (logdate, city_id);


--
-- Name: index_paragraphs_on_book_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_paragraphs_on_book_id ON public.paragraphs USING btree (book_id);


--
-- Name: index_parrot_treasures_on_parrot_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrot_treasures_on_parrot_id ON public.parrot_treasures USING btree (parrot_id);


--
-- Name: index_parrot_treasures_on_treasure_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrot_treasures_on_treasure_id ON public.parrot_treasures USING btree (treasure_id);


--
-- Name: index_parrots_pirates_on_parrot_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrots_pirates_on_parrot_id ON public.parrots_pirates USING btree (parrot_id);


--
-- Name: index_parrots_pirates_on_pirate_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrots_pirates_on_pirate_id ON public.parrots_pirates USING btree (pirate_id);


--
-- Name: index_parrots_treasures_on_parrot_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrots_treasures_on_parrot_id ON public.parrots_treasures USING btree (parrot_id);


--
-- Name: index_parrots_treasures_on_treasure_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_parrots_treasures_on_treasure_id ON public.parrots_treasures USING btree (treasure_id);


--
-- Name: index_people_on_best_friend_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_people_on_best_friend_id ON public.people USING btree (best_friend_id);


--
-- Name: index_people_on_best_friend_of_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_people_on_best_friend_of_id ON public.people USING btree (best_friend_of_id);


--
-- Name: index_people_on_number1_fan_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_people_on_number1_fan_id ON public.people USING btree (number1_fan_id);


--
-- Name: index_people_on_primary_contact_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_people_on_primary_contact_id ON public.people USING btree (primary_contact_id);


--
-- Name: index_posts_on_author_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_posts_on_author_id ON public.posts USING btree (author_id);


--
-- Name: index_prisoners_on_ship_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_prisoners_on_ship_id ON public.prisoners USING btree (ship_id);


--
-- Name: index_products_on_collection_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_products_on_collection_id ON public.products USING btree (collection_id);


--
-- Name: index_products_on_type_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_products_on_type_id ON public.products USING btree (type_id);


--
-- Name: index_rooms_on_landlord_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_rooms_on_landlord_id ON public.rooms USING btree (landlord_id);


--
-- Name: index_rooms_on_owner_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_rooms_on_owner_id ON public.rooms USING btree (owner_id);


--
-- Name: index_rooms_on_tenant_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_rooms_on_tenant_id ON public.rooms USING btree (tenant_id);


--
-- Name: index_rooms_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_rooms_on_user_id ON public.rooms USING btree (user_id);


--
-- Name: index_sections_on_seminar_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_sections_on_seminar_id ON public.sections USING btree (seminar_id);


--
-- Name: index_sections_on_session_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_sections_on_session_id ON public.sections USING btree (session_id);


--
-- Name: index_sharded_blog_posts_on_parent; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_sharded_blog_posts_on_parent ON public.sharded_blog_posts USING btree (parent_type, parent_id);


--
-- Name: index_ships_on_developer_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_ships_on_developer_id ON public.ships USING btree (developer_id);


--
-- Name: index_shop_accounts_on_customer_carrier_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_shop_accounts_on_customer_carrier_id ON public.shop_accounts USING btree (customer_carrier_id);


--
-- Name: index_shop_accounts_on_customer_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_shop_accounts_on_customer_id ON public.shop_accounts USING btree (customer_id);


--
-- Name: index_sinks_on_kitchen_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_sinks_on_kitchen_id ON public.sinks USING btree (kitchen_id);


--
-- Name: index_string_key_objects_on_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_string_key_objects_on_id ON public.string_key_objects USING btree (id);


--
-- Name: index_subscribers_on_nick; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_subscribers_on_nick ON public.subscribers USING btree (nick);


--
-- Name: index_topics_on_author_name_and_title; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_topics_on_author_name_and_title ON public.topics USING btree (author_name, title);


--
-- Name: index_translations_on_attachment_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_translations_on_attachment_id ON public.translations USING btree (attachment_id);


--
-- Name: index_treasures_on_looter; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_treasures_on_looter ON public.treasures USING btree (looter_type, looter_id);


--
-- Name: index_treasures_on_ship_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_treasures_on_ship_id ON public.treasures USING btree (ship_id);


--
-- Name: index_unused_belongs_to_on_unused_destroy_async_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_unused_belongs_to_on_unused_destroy_async_id ON public.unused_belongs_to USING btree (unused_destroy_async_id);


--
-- Name: index_variants_on_product_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_variants_on_product_id ON public.variants USING btree (product_id);


--
-- Name: index_wheels_on_wheelable; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_wheels_on_wheelable ON public.wheels USING btree (wheelable_type, wheelable_id);


--
-- Name: measurements_concepcion_logdate_city_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX measurements_concepcion_logdate_city_id_idx ON public.measurements_concepcion USING btree (logdate, city_id);


--
-- Name: measurements_toronto_logdate_city_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX measurements_toronto_logdate_city_id_idx ON public.measurements_toronto USING btree (logdate, city_id);


--
-- Name: soft_del_parent; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX soft_del_parent ON public.dl_keyed_belongs_to_soft_deletes USING btree (destroy_async_parent_soft_delete_id);


--
-- Name: unique_edge_index; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX unique_edge_index ON public.edges USING btree (source_id, sink_id);


--
-- Name: measurements_concepcion_logdate_city_id_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.index_measurements_on_logdate_and_city_id ATTACH PARTITION public.measurements_concepcion_logdate_city_id_idx;


--
-- Name: measurements_toronto_logdate_city_id_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.index_measurements_on_logdate_and_city_id ATTACH PARTITION public.measurements_toronto_logdate_city_id_idx;


--
-- Name: pk_autopopulated_by_a_trigger_records before_insert_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER before_insert_trigger BEFORE INSERT ON public.pk_autopopulated_by_a_trigger_records FOR EACH ROW EXECUTE FUNCTION public.populate_column();


--
-- Name: postgresql_partitioned_table_parent insert_partitioning_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER insert_partitioning_trigger BEFORE INSERT ON public.postgresql_partitioned_table_parent FOR EACH ROW EXECUTE FUNCTION public.partitioned_insert_trigger();


--
-- Name: fk_test_has_fk fk_name; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_test_has_fk
    ADD CONSTRAINT fk_name FOREIGN KEY (fk_id) REFERENCES public.fk_test_has_pk(pk_id);


--
-- Name: parrots_treasures fk_rails_2a549fd937; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots_treasures
    ADD CONSTRAINT fk_rails_2a549fd937 FOREIGN KEY (parrot_id) REFERENCES public.parrots(id);


--
-- Name: lessons_students fk_rails_2d8a694165; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lessons_students
    ADD CONSTRAINT fk_rails_2d8a694165 FOREIGN KEY (student_id) REFERENCES public.students(id) ON DELETE CASCADE DEFERRABLE;


--
-- Name: sections fk_rails_51f4a0fcd0; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sections
    ADD CONSTRAINT fk_rails_51f4a0fcd0 FOREIGN KEY (session_id) REFERENCES public.sessions(id);


--
-- Name: parrots_pirates fk_rails_65e99344dc; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots_pirates
    ADD CONSTRAINT fk_rails_65e99344dc FOREIGN KEY (parrot_id) REFERENCES public.parrots(id);


--
-- Name: parrot_treasures fk_rails_87c3e18ca5; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrot_treasures
    ADD CONSTRAINT fk_rails_87c3e18ca5 FOREIGN KEY (parrot_id) REFERENCES public.parrots(id);


--
-- Name: parrots_pirates fk_rails_8c00c26daf; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots_pirates
    ADD CONSTRAINT fk_rails_8c00c26daf FOREIGN KEY (pirate_id) REFERENCES public.pirates(id);


--
-- Name: authors fk_rails_94423a17a3; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.authors
    ADD CONSTRAINT fk_rails_94423a17a3 FOREIGN KEY (author_address_id) REFERENCES public.author_addresses(id) DEFERRABLE;


--
-- Name: sections fk_rails_ae38e823dc; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sections
    ADD CONSTRAINT fk_rails_ae38e823dc FOREIGN KEY (seminar_id) REFERENCES public.seminars(id);


--
-- Name: parrot_treasures fk_rails_d572a66a2d; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrot_treasures
    ADD CONSTRAINT fk_rails_d572a66a2d FOREIGN KEY (treasure_id) REFERENCES public.treasures(id);


--
-- Name: parrots_treasures fk_rails_df7e5cc9cf; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parrots_treasures
    ADD CONSTRAINT fk_rails_df7e5cc9cf FOREIGN KEY (treasure_id) REFERENCES public.treasures(id);


--
-- Name: fk_pointing_to_non_existent_objects fk_that_will_be_broken; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_pointing_to_non_existent_objects
    ADD CONSTRAINT fk_that_will_be_broken FOREIGN KEY (fk_object_to_point_to_id) REFERENCES public.fk_object_to_point_tos(id);


--
-- PostgreSQL database dump complete
--

SET search_path TO "$user", public;

-- arunit2 tables (Rails' second test database; `dogs` omitted: it clashes with the main `dogs`)

--
-- Name: colleges; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.colleges (
    id bigint NOT NULL,
    name character varying NOT NULL
);


--
-- Name: colleges_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.colleges_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: colleges_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.colleges_id_seq OWNED BY public.colleges.id;


--
-- Name: courses; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.courses (
    id bigint NOT NULL,
    name character varying NOT NULL,
    college_id integer
);


--
-- Name: courses_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.courses_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: courses_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.courses_id_seq OWNED BY public.courses.id;


--
-- Name: courses_professors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.courses_professors (
    course_id bigint,
    professor_id bigint
);


--
-- Name: professors; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professors (
    id bigint NOT NULL,
    name character varying NOT NULL
);


--
-- Name: professors_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.professors_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: professors_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.professors_id_seq OWNED BY public.professors.id;


--
-- Name: colleges id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.colleges ALTER COLUMN id SET DEFAULT nextval('public.colleges_id_seq'::regclass);


--
-- Name: courses id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.courses ALTER COLUMN id SET DEFAULT nextval('public.courses_id_seq'::regclass);


--
-- Name: professors id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professors ALTER COLUMN id SET DEFAULT nextval('public.professors_id_seq'::regclass);


--
-- Name: colleges colleges_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.colleges
    ADD CONSTRAINT colleges_pkey PRIMARY KEY (id);


--
-- Name: courses courses_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.courses
    ADD CONSTRAINT courses_pkey PRIMARY KEY (id);


--
-- Name: professors professors_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professors
    ADD CONSTRAINT professors_pkey PRIMARY KEY (id);


--
-- Name: index_courses_on_college_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_courses_on_college_id ON public.courses USING btree (college_id);


--
-- Name: index_courses_professors_on_course_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_courses_professors_on_course_id ON public.courses_professors USING btree (course_id);


--
-- Name: index_courses_professors_on_professor_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_courses_professors_on_professor_id ON public.courses_professors USING btree (professor_id);
