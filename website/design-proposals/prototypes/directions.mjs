// Page templates for the three directions. Markup is shared where the
// directions agree and diverges where the design argument differs.

const VERSION = '1.4.0';
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const inlineCode = (s) => esc(s).replace(/`([^`]+)`/g, '<code>$1</code>');

const ICON = {
  sun: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
  search: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>',
  menu: '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h16M4 12h16M4 17h16"/></svg>',
  gh: '<svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor"><path d="M12 2a10 10 0 0 0-3.2 19.5c.5.1.7-.2.7-.5v-1.8c-2.8.6-3.4-1.2-3.4-1.2-.5-1.2-1.1-1.5-1.1-1.5-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.5 2.4 1.1 2.9.8.1-.7.4-1.1.6-1.3-2.2-.3-4.6-1.1-4.6-5a3.9 3.9 0 0 1 1-2.7c-.1-.3-.5-1.3.1-2.7 0 0 .8-.3 2.8 1a9.6 9.6 0 0 1 5 0c1.9-1.3 2.8-1 2.8-1 .5 1.4.2 2.4.1 2.7a3.9 3.9 0 0 1 1 2.7c0 3.9-2.4 4.7-4.6 5 .4.3.7.9.7 1.9V21c0 .3.2.6.7.5A10 10 0 0 0 12 2Z"/></svg>',
};

const MARK = '<img class="mark" src="../shared/loco-mark.svg" alt="" width="26" height="26">';

function sidebarHtml(sidebar, current, { numbered = false, collapseOthers = false } = {}) {
  const link = (it) =>
    `<li><a href="#"${it.slug === current ? ' aria-current="page"' : ''}>${esc(it.title)}</a></li>`;
  return sidebar
    .map((sec, si) => {
      const has = (sec.items ?? []).some((i) => i.slug === current);
      const open = !collapseOthers || has || si === 0;
      const label = `<span class="sb-label">${numbered ? `<span class="sb-num">${['I', 'II', 'III', 'IV', 'V', 'VI'][si]}</span>` : ''}${esc(sec.label)}</span>`;
      if (sec.groups) {
        const inner = sec.groups
          .map((g) => `<details class="sb-group"${collapseOthers ? '' : ''}><summary>${esc(g.label)}</summary><ul>${g.items.map(link).join('')}</ul></details>`)
          .join('');
        return `<section class="sb-sec">${label}<div class="sb-groups">${inner}</div></section>`;
      }
      return `<section class="sb-sec${open ? '' : ' is-collapsed'}">${label}<ul>${sec.items.map(link).join('')}</ul></section>`;
    })
    .join('');
}

const tocHtml = (toc, title = 'On this page') =>
  `<nav class="toc" aria-label="On this page"><p class="toc-title">${title}</p><ul>${toc
    .map((t, i) => `<li class="d${t.depth}"><a href="#${t.id}"${i === 0 ? ' class="is-active"' : ''}>${inlineCode(t.text)}</a></li>`)
    .join('')}</ul></nav>`;

const pager = (p) =>
  `<nav class="pager">${p.prev ? `<a class="prev" href="#"><span>← Previous</span><b>${esc(p.prev.title)}</b></a>` : '<span></span>'}${
    p.next ? `<a class="next" href="#"><span>Next →</span><b>${esc(p.next.title)}</b></a>` : ''
  }</nav>`;

const themeBtn = '<button class="icon-btn" type="button" data-toggle-theme aria-label="Toggle dark mode">' + ICON.sun + '</button>';
const menuBtn = '<button class="icon-btn menu-btn" type="button" data-toggle-menu aria-label="Open navigation">' + ICON.menu + '</button>';

// =====================================================================
// A — Book
// =====================================================================
const A = {
  id: 'a-book',
  name: 'A · Book',
  params: false,
  header: (active) => `<header class="top">
  <div class="top-in">
    ${menuBtn}
    <a class="brand" href="index.html">${MARK}<span>Loco</span></a>
    <nav class="top-nav"><a href="guide.html"${active === 'docs' ? ' aria-current="page"' : ''}>Guides</a><a href="reference.html">Reference</a><a href="#">Blog</a><a href="#">Screencasts</a></nav>
    <span class="grow"></span>
    <button class="search" type="button">${ICON.search}<span>Search the guides</span><kbd>/</kbd></button>
    <a class="icon-btn" href="#" aria-label="GitHub">${ICON.gh}</a>
    ${themeBtn}
  </div>
</header>`,
  docsPage(p) {
    const { doc } = p;
    return `${this.header('docs')}
<div class="layout">
  <aside class="sidebar">${sidebarHtml(p.sidebar, p.slug, { numbered: true, collapseOthers: true })}</aside>
  <main class="main">
    <article class="prose">
      <header class="chapter">
        <p class="kicker">${p.section}${p.key === 'guide' ? ' · Chapter 1' : ''}</p>
        <h1>${esc(doc.title)}</h1>
        <p class="lede">${inlineCode(doc.description)}</p>
        <p class="meta">${p.minutes} min read · Loco ${VERSION}</p>
      </header>
      ${doc.html}
      ${pager(p)}
      <footer class="page-foot"><a href="#">Edit this page</a><span>Last updated December 2026</span></footer>
    </article>
  </main>
  <aside class="margin">${tocHtml(doc.toc, 'In this chapter')}</aside>
</div>`;
  },
  homePage() {
    return `${this.header('home')}
<main class="home">
  <section class="h-hero">
    <p class="kicker">Batteries-included Rust · v${VERSION}</p>
    <h1>The <em>one-person</em> framework for Rust.</h1>
    <p class="h-lede">Everything you need to take a side-project or startup from an idea to production — models, controllers, jobs, mailers, auth — generated and wired together.</p>
    <div class="h-cta">
      <a class="btn" href="guide.html">Start reading →</a>
      <code class="install"><span>$</span> cargo install loco</code>
    </div>
    <figure class="h-plate">
      <img src="../shared/loco-illustration.png" alt="Loco illustration">
      <figcaption>Plate I — all aboard.</figcaption>
    </figure>
  </section>

  <section class="h-contents">
    <h2>Contents</h2>
    <ol class="contents">
      <li><a href="guide.html"><span class="n">I</span><span class="t">Tutorials</span><span class="d">Your first app, the tour, a SaaS with auth. Start here.</span></a></li>
      <li><a href="#"><span class="n">II</span><span class="t">How-to guides</span><span class="d">Forty-two recipes: models, controllers, jobs, mailers, deploys.</span></a></li>
      <li><a href="reference.html"><span class="n">III</span><span class="t">Reference</span><span class="d">The CLI, configuration, AppContext, the schema DSL — every knob.</span></a></li>
      <li><a href="#"><span class="n">IV</span><span class="t">Explanation</span><span class="d">Why Loco follows Rails, and where Rust made it diverge.</span></a></li>
    </ol>
  </section>

  <section class="h-principles">
    <h2>Six principles</h2>
    <div class="principles">
      <div><h3>Batteries included</h3><p>Service, data, emails, background jobs, tasks, and a CLI to drive it all — in the box from day one.</p></div>
      <div><h3>Rails is great</h3><p>Loco follows Rails. There, we said it — its concepts, carefully adapted to idiomatic Rust.</p></div>
      <div><h3>Deliver with confidence</h3><p>Unapologetically optimized for the solo developer. Complexity and heavy lifting tucked away.</p></div>
      <div><h3>Scale when needed</h3><p>Split, reconfigure, or use only the parts of Loco you need. Grow without a rewrite.</p></div>
      <div><h3>Build incrementally</h3><p>Just a service. Or with a database. Or a background worker. Or a task. Use what you need.</p></div>
      <div><h3>Test-driven everything</h3><p>Models, controllers, jobs — test the whole app with very little effort. Ship fast, stay safe.</p></div>
    </div>
  </section>

  <section class="h-sample">
    <h2>One feature, a few small files.</h2>
    <p>A controller parses, calls the model, and renders. That is the whole shape of a Loco handler.</p>
    ${CONTROLLER_SAMPLE}
  </section>
</main>
${FOOTER}`;
  },
};

// =====================================================================
// B — Product docs
// =====================================================================
const B = {
  id: 'b-product',
  name: 'B · Product',
  params: true,
  header: (active) => `<header class="top">
  <div class="top-in">
    ${menuBtn}
    <a class="brand" href="index.html">${MARK}<span>Loco</span><span class="ver">v${VERSION}</span></a>
    <nav class="top-nav"><a href="guide.html"${active === 'guide' ? ' aria-current="page"' : ''}>Docs</a><a href="reference.html"${active === 'reference' ? ' aria-current="page"' : ''}>Reference</a><a href="#">Blog</a><a href="#">Screencasts</a></nav>
    <span class="grow"></span>
    <button class="search" type="button">${ICON.search}<span>Search docs…</span><kbd>⌘K</kbd></button>
    <a class="icon-btn" href="#" aria-label="GitHub">${ICON.gh}<span class="stars">9.8k</span></a>
    ${themeBtn}
    <a class="btn btn-sm" href="guide.html">Get started</a>
  </div>
</header>`,
  docsPage(p) {
    const { doc } = p;
    return `${this.header(p.key)}
<div class="layout">
  <aside class="sidebar">
    <div class="sb-search">${ICON.search}<span>Filter</span></div>
    ${sidebarHtml(p.sidebar, p.slug)}
  </aside>
  <main class="main">
    <article class="prose">
      <div class="crumbs"><span>Docs</span><span>/</span><span>${p.section}</span></div>
      <header class="page-head">
        <p class="eyebrow">${p.kind}</p>
        <h1>${esc(doc.title)}</h1>
        <p class="lede">${inlineCode(doc.description)}</p>
        <div class="page-actions"><button type="button">Copy as Markdown</button><button type="button">View .md</button><span class="grow"></span><span class="meta">${p.minutes} min</span></div>
      </header>
      ${doc.html}
      ${pager(p)}
      <footer class="page-foot"><a href="#">Edit this page on GitHub</a><span>Was this page helpful? <button type="button">Yes</button><button type="button">No</button></span></footer>
    </article>
  </main>
  <aside class="margin">${tocHtml(doc.toc)}</aside>
</div>`;
  },
  homePage() {
    return `${this.header('home')}
<main class="home">
  <section class="h-hero wrap">
    <div class="h-copy">
      <p class="eyebrow"><span class="dot"></span>Batteries-included Rust · v${VERSION}</p>
      <h1>The one-person framework for Rust.</h1>
      <p class="h-lede">Everything you need to take a side-project or startup from an idea to production — models, controllers, jobs, mailers, auth — generated and wired together.</p>
      <div class="h-cta">
        <a class="btn" href="guide.html">Start building →</a>
        <code class="install"><span>$</span> cargo install loco<span class="cp">Copy</span></code>
      </div>
      <dl class="h-trust"><div><dt>${VERSION}</dt><dd>Sea-ORM 2.0 · edition 2024</dd></div><div><dt>9.8k ★</dt><dd>on GitHub</dd></div><div><dt>0 → prod</dt><dd>in one command</dd></div></dl>
    </div>
    <figure class="h-art"><img src="../shared/loco-illustration.png" alt="Loco illustration"></figure>
  </section>

  <section class="h-paths wrap">
    <a href="guide.html"><span class="eyebrow">Tutorials</span><b>Your first app</b><span>Install, generate, scaffold a CRUD resource, hit it with curl.</span></a>
    <a href="#"><span class="eyebrow">How-to guides</span><b>Recipes for real work</b><span>Models, controllers, workers, mailers, auth, deploys.</span></a>
    <a href="reference.html"><span class="eyebrow">Reference</span><b>Every knob</b><span>CLI, configuration, AppContext, generators, schema DSL.</span></a>
    <a href="#"><span class="eyebrow">Explanation</span><b>Why it works this way</b><span>Rails conventions, and the seven places Rust diverges.</span></a>
  </section>

  <section class="h-grid wrap">
    <h2>Empower the one-person team.</h2>
    <div class="grid">
      <div><p class="eyebrow">01</p><h3>Batteries included</h3><p>Service, data, emails, background jobs, tasks, and a CLI to drive it all — in the box from day one.</p></div>
      <div><p class="eyebrow">02</p><h3>Rails is great</h3><p>Loco follows Rails. There, we said it — its concepts, carefully adapted to idiomatic Rust.</p></div>
      <div><p class="eyebrow">03</p><h3>Deliver with confidence</h3><p>Unapologetically optimized for the solo developer. Complexity and heavy lifting tucked away.</p></div>
      <div><p class="eyebrow">04</p><h3>Scale when needed</h3><p>Split, reconfigure, or use only the parts of Loco you need. Grow without a rewrite.</p></div>
      <div><p class="eyebrow">05</p><h3>Build incrementally</h3><p>Just a service. Or with a database. Or a background worker. Or a task. Use what you need.</p></div>
      <div><p class="eyebrow">06</p><h3>Test-driven everything</h3><p>Models, controllers, jobs — test the whole app with very little effort. Ship fast, stay safe.</p></div>
    </div>
  </section>

  <section class="h-sample wrap">
    <div><p class="eyebrow">Controller</p><h2>One feature, a few small files.</h2><p>A controller parses, calls the model, and renders. Generated, registered and tested by one command.</p></div>
    ${CONTROLLER_SAMPLE}
  </section>
</main>
${FOOTER}`;
  },
};

// =====================================================================
// C — Brand-led
// =====================================================================
const C = {
  id: 'c-brand',
  name: 'C · Brand',
  params: false,
  header: (active) => `<header class="top">
  <div class="top-in">
    ${menuBtn}
    <a class="brand" href="index.html">${MARK}<span>Loco</span></a>
    <nav class="top-nav"><a href="guide.html"${active === 'docs' ? ' aria-current="page"' : ''}>Docs</a><a href="#">Blog</a><a href="#">Screencasts</a></nav>
    <span class="grow"></span>
    <button class="search" type="button">${ICON.search}<span>Search</span><kbd>⌘K</kbd></button>
    <a class="gh" href="#">${ICON.gh}<b>9.8k</b></a>
    ${themeBtn}
    <a class="btn btn-sm" href="guide.html">Get started</a>
  </div>
</header>`,
  docsPage(p) {
    const { doc } = p;
    return `${this.header('docs')}
<div class="layout">
  <aside class="sidebar">${sidebarHtml(p.sidebar, p.slug, { collapseOthers: true })}</aside>
  <main class="main">
    <article class="prose">
      <header class="chapter">
        <p class="kicker"><span class="dot"></span>${p.kind}${p.key === 'guide' ? ' · 01' : ''}</p>
        <h1>${esc(doc.title)}</h1>
        <p class="lede">${inlineCode(doc.description)}</p>
        <p class="meta"><span>${p.minutes} min</span><span>Loco ${VERSION}</span><a href="#">Copy as Markdown</a></p>
      </header>
      ${doc.html}
      ${pager(p)}
    </article>
  </main>
  <aside class="margin">${tocHtml(doc.toc)}</aside>
</div>
${FOOTER}`;
  },
  homePage() {
    return `${this.header('home')}
<main class="home">
  <section class="h-hero wrap">
    <div>
      <p class="kicker"><span class="dot"></span>Batteries-included Rust · v${VERSION} <span class="hand">and AI agents</span></p>
      <h1>The <span class="u">one-person</span><br>framework for Rust.</h1>
      <p class="h-lede">Everything you need to take a side-project or startup from an idea to production — models, controllers, jobs, mailers, auth — generated and wired together.</p>
      <div class="h-cta">
        <a class="btn" href="guide.html">Start building →</a>
        <code class="install"><span>$</span> cargo install loco <span class="cp">⧉ copy</span></code>
      </div>
      <div class="h-trust"><div><b>${VERSION}</b> Sea-ORM 2.0 · edition 2024</div><div><b>9.8k ★</b> on GitHub</div><div><b>0 → prod</b> in one command</div></div>
    </div>
    <figure class="postcard"><img src="../shared/loco-illustration.png" alt="Loco illustration"><figcaption>// all aboard</figcaption></figure>
  </section>
  <div class="strip"><div class="wrap"><span>batteries-included</span>·<span>Rails, in Rust</span>·<span>SeaORM</span>·<span>Axum</span>·<span>background jobs</span>·<span>test-driven</span></div></div>

  <section class="h-grid wrap">
    <h2>Empower the one-person team.</h2>
    <div class="grid">
      <div class="pc"><h3>Batteries included</h3><p>Service, data, emails, background jobs, tasks, and a CLI to drive it all — in the box from day one.</p></div>
      <div class="pc"><h3>Rails is great</h3><p>Loco follows Rails. There, we said it — its concepts, carefully adapted to idiomatic Rust.</p></div>
      <div class="pc"><h3>Deliver with confidence</h3><p>Unapologetically optimized for the solo developer. Complexity and heavy lifting tucked away.</p></div>
      <div class="pc"><h3>Scale when needed</h3><p>Split, reconfigure, or use only the parts of Loco you need. Grow without a rewrite.</p></div>
      <div class="pc"><h3>Build incrementally</h3><p>Just a service. Or with a database. Or a background worker. Or a task. Use what you need.</p></div>
      <div class="pc"><h3>Test-driven everything</h3><p>Models, controllers, jobs — test the whole app with very little effort. Ship fast, stay safe.</p></div>
    </div>
  </section>

  <section class="h-docs wrap">
    <h2>Read the docs like a book, or jump to a page.</h2>
    <div class="cards">
      <a href="guide.html"><span class="kicker"><span class="dot"></span>Tutorial · 01</span><b>Your First App</b><span>Install Loco, generate an app, scaffold a CRUD resource.</span></a>
      <a href="#"><span class="kicker"><span class="dot"></span>How-to</span><b>Add a background worker</b><span>Move slow work off the request path.</span></a>
      <a href="reference.html"><span class="kicker"><span class="dot"></span>Reference</span><b>AppContext &amp; prelude</b><span>Every shared resource, field by field.</span></a>
    </div>
  </section>
</main>
${FOOTER}`;
  },
};

let CONTROLLER_SAMPLE = '';
export const setSample = (html) => { CONTROLLER_SAMPLE = html; };

const FOOTER = `<footer class="site-foot"><div class="foot-in"><span>© Loco — the one-person framework for Rust</span><nav><a href="#">Docs</a><a href="#">GitHub</a><a href="#">Discord</a><a href="#">Blog</a></nav></div></footer>`;

export const DIRECTIONS = [A, B, C];
