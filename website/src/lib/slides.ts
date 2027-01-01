export interface Slide {
  k: string;
  title: string;
  bullets: string[];
}

export interface CodeEntry {
  file: string;
  html: string;
}

export const SLIDES: Slide[] = [
  {k:'controller', title:'Handle the request.', bullets:[
    '<b>No macros, no magic.</b> Plain <code>async fn</code> returning <code>Result&lt;Response&gt;</code>.',
    '<b>Drawn in one file.</b> Every route is in <code>src/routes.rs</code>, and queries find the database by themselves.',
    '<b>Typed both ways.</b> Extractors in, serialized responses out.']},
  {k:'model', title:'Your data and its logic.', bullets:[
    '<b>Fields plus your methods.</b> Queries and rules live next to the data.',
    '<b>No boilerplate.</b> No stringly-typed SQL, no repository layer.',
    '<b>Typed end to end.</b> The compiler checks your columns and relations.']},
  {k:'worker', title:'Move slow work off the request path.', bullets:[
    '<b>Typed arguments.</b> Jobs run out of band, not on the request.',
    '<b>Enqueue with <code>perform_later</code>.</b> Fire and forget from a controller.',
    '<b>Any queue.</b> Postgres, SQLite, or Redis — same code, no rewrite.']},
  {k:'view', title:'Shape what leaves the API.', bullets:[
    '<b>Decide the wire format.</b> A view struct chooses exactly what ships.',
    '<b>Decoupled from the schema.</b> Your API shape is not your table shape.',
    '<b>Evolve independently.</b> Change one without breaking the other.']},
  {k:'task', title:'Run ops from the CLI, or on a schedule.', bullets:[
    '<b>Typed commands.</b> Run with <code>cargo loco task</code> — backfills, seeds, maintenance.',
    '<b>On a schedule.</b> The built-in scheduler runs them on cron.',
    '<b>Part of the app.</b> Registered and typed — no stray scripts.']},
  {k:'mailer', title:'Transactional email, templated.', bullets:[
    '<b>Templated.</b> Text and HTML rendered from templates, with typed values.',
    '<b>Sends over SMTP.</b> A dev mailer catches messages locally.',
    '<b>In the box.</b> No third-party email service to wire up.']}
];

export const CODE: Record<string, CodeEntry> = {
  controller:{file:'src/controllers/articles.rs', html:`<span class="c">// src/controllers/articles.rs</span>
<span class="k">use</span> loco_rs::prelude::*;
<span class="k">use</span> <span class="k">crate</span>::models::article::<span class="t">Article</span>;
<span class="k">use</span> <span class="k">crate</span>::views::articles::<span class="t">ArticleView</span>;

<span class="k">pub async fn</span> <span class="fn">index</span>() -&gt; <span class="t">Result</span>&lt;Response&gt; {
    <span class="k">let</span> items = <span class="t">Article</span>::latest().<span class="k">await</span>?;
    <span class="k">let</span> res: Vec&lt;_&gt; = items.iter().map(<span class="t">ArticleView</span>::new).collect();
    format::json(res)
}

<span class="c">// src/routes.rs</span>
<span class="k">pub fn</span> <span class="fn">draw</span>(routes: &amp;<span class="k">mut</span> <span class="t">RouteSet</span>) {
    routes.get(<span class="s">"/articles"</span>, controllers::articles::index);
}`},
  model:{file:'src/models/article.rs', html:`<span class="c">// src/models/article.rs</span>
<span class="k">use</span> loco_rs::prelude::*;

<span class="c">#[model(crate = loco_rs::orm, timestamps)]</span>
<span class="k">pub struct</span> <span class="t">Article</span> {
    <span class="k">pub</span> id: Id&lt;<span class="t">Article</span>&gt;,
    <span class="c">#[validate(presence)]</span>
    <span class="k">pub</span> title: <span class="t">String</span>,
    <span class="k">pub</span> content: <span class="t">String</span>,
}

<span class="k">impl</span> <span class="t">Article</span> {
    <span class="c">/// The ten most recent articles, newest first.</span>
    <span class="k">pub async fn</span> <span class="fn">latest</span>() -&gt; orm::<span class="t">Result</span>&lt;Vec&lt;<span class="t">Self</span>&gt;&gt; {
        <span class="k">let</span> newest = <span class="t">Article</span>::query().order(<span class="t">Article</span>::created_at.desc());
        newest.limit(<span class="n">10</span>).all().<span class="k">await</span>
    }
}`},
  worker:{file:'src/jobs/digest_job.rs', html:`<span class="c">// src/jobs/digest_job.rs</span>
<span class="k">use</span> loco_rs::prelude::*;

<span class="k">use</span> <span class="k">crate</span>::{mailers::digest_mailer::<span class="t">DigestMailer</span>, models::user::<span class="t">User</span>};

<span class="k">pub struct</span> <span class="t">DigestJob</span>;

<span class="k">impl</span> <span class="t">Job</span> <span class="k">for</span> <span class="t">DigestJob</span> {
    <span class="k">type</span> <span class="t">Args</span> = <span class="t">User</span>;

    <span class="k">async fn</span> <span class="fn">perform</span>(ctx: &amp;<span class="t">AppContext</span>, user: <span class="t">User</span>) -&gt; <span class="t">Result</span>&lt;()&gt; {
        <span class="c">// runs off the request path</span>
        <span class="t">DigestMailer</span>::daily(&amp;user).deliver_later(ctx).<span class="k">await</span>?;
        <span class="t">Ok</span>(())
    }
}`},
  view:{file:'src/views/articles.rs', html:`<span class="c">// src/views/articles.rs</span>
<span class="k">use</span> serde::Serialize;
<span class="k">use</span> <span class="k">crate</span>::models::article::<span class="t">Article</span>;

<span class="c">#[derive(Debug, Serialize)]</span>
<span class="k">pub struct</span> <span class="t">ArticleView</span> {
    <span class="k">pub</span> id: <span class="t">i64</span>,
    <span class="k">pub</span> title: <span class="t">String</span>,
    <span class="k">pub</span> excerpt: <span class="t">String</span>,
}

<span class="k">impl</span> <span class="t">ArticleView</span> {
    <span class="k">pub fn</span> <span class="fn">new</span>(a: &amp;<span class="t">Article</span>) -&gt; <span class="t">Self</span> {
        <span class="t">Self</span> {
            id: a.id.into_inner(),
            title: a.title.clone(),
            excerpt: a.content.chars().take(<span class="n">140</span>).collect(),
        }
    }
}`},
  task:{file:'src/tasks/remove_article.rs', html:`<span class="c">// src/tasks/remove_article.rs</span>
<span class="k">use</span> loco_rs::prelude::*;
<span class="k">use</span> <span class="k">crate</span>::models::article::<span class="t">Article</span>;

<span class="k">pub struct</span> <span class="t">RemoveArticle</span>;

<span class="k">impl</span> <span class="t">Task</span> <span class="k">for</span> <span class="t">RemoveArticle</span> {
    <span class="k">fn</span> <span class="fn">task</span>(&amp;<span class="k">self</span>) -&gt; <span class="t">TaskInfo</span> {
        <span class="t">TaskInfo</span> { name: <span class="s">"articles:remove"</span>.into(), detail: <span class="s">"Remove an article, id:7"</span>.into() }
    }

    <span class="k">async fn</span> <span class="fn">run</span>(&amp;<span class="k">self</span>, _ctx: &amp;<span class="t">AppContext</span>, vars: &amp;task::Vars) -&gt; <span class="t">Result</span>&lt;()&gt; {
        <span class="k">let</span> id: <span class="t">i64</span> = vars.cli_arg(<span class="s">"id"</span>)?.parse().or_err(<span class="s">"id must be a number"</span>)?;
        <span class="t">Article</span>::find(id).<span class="k">await</span>?.destroy().<span class="k">await</span>?;
        <span class="t">Ok</span>(())
    }
}`},
  mailer:{file:'src/mailers/article_mailer.rs', html:`<span class="c">// src/mailers/article_mailer.rs</span>
<span class="k">use</span> loco_rs::prelude::*;
<span class="k">use</span> serde::Serialize;
<span class="k">use</span> <span class="k">crate</span>::models::user::<span class="t">User</span>;

<span class="k">pub struct</span> <span class="t">ArticleMailer</span>;
<span class="k">impl</span> <span class="t">Mailer</span> <span class="k">for</span> <span class="t">ArticleMailer</span> {}

<span class="c">#[derive(Serialize)]</span>
<span class="k">pub struct</span> <span class="t">Welcome</span> {
    <span class="k">pub</span> name: <span class="t">String</span>,
}

<span class="k">impl</span> <span class="t">ArticleMailer</span> {
    <span class="k">pub fn</span> <span class="fn">welcome</span>(user: &amp;<span class="t">User</span>) -&gt; <span class="t">Mail</span>&lt;<span class="t">Welcome</span>&gt; {
        <span class="k">let</span> locals = <span class="t">Welcome</span> { name: user.name.clone() };
        <span class="t">Self</span>::mail(<span class="s">"welcome"</span>, locals).to(&amp;user.email).subject(<span class="s">"Welcome"</span>)
    }
}`}
};

export function stripTags(html: string): string {
  return html.replace(/<[^>]+>/g, '')
    .replace(/&lt;/g,'<').replace(/&gt;/g,'>').replace(/&amp;/g,'&');
}
