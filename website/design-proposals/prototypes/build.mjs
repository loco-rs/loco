// Builds three static design prototypes from the real Loco docs content.
//
//   cd website/design-proposals/prototypes && npm install && npm run build
//
// Output: a-book/, b-product/, c-brand/ — each with index.html (homepage),
// guide.html (a long tutorial) and reference.html (a reference page).
// Nothing here is used by the live site.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import yaml from 'js-yaml';
import { unified } from 'unified';
import remarkParse from 'remark-parse';
import remarkGfm from 'remark-gfm';
import remarkRehype from 'remark-rehype';
import rehypeStringify from 'rehype-stringify';
import { createHighlighter, createCssVariablesTheme } from 'shiki';

import { DIRECTIONS, setSample } from './directions.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const DOCS = path.resolve(HERE, '../../src/content/docs/docs');

const theme = createCssVariablesTheme({ name: 'css-variables', variablePrefix: '--shiki-', fontStyle: true });
const hl = await createHighlighter({ themes: [theme], langs: ['rust', 'sh', 'yaml', 'toml', 'json'] });

// ---------- content loading ----------
function readDoc(rel) {
  const raw = fs.readFileSync(path.join(DOCS, rel), 'utf8');
  const m = raw.match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  return { fm: yaml.load(m[1]), body: m[2] };
}

function listDir(dir) {
  return fs
    .readdirSync(path.join(DOCS, dir))
    .filter((f) => f.endsWith('.md') || f.endsWith('.mdx'))
    .map((f) => {
      const { fm } = readDoc(path.join(dir, f));
      const slug = f.replace(/\.mdx?$/, '');
      return { slug: `${dir}/${slug}`, title: fm.sidebar?.label ?? fm.title, order: fm.sidebar?.order ?? 999 };
    })
    .filter((d) => !d.slug.endsWith('/index'))
    .sort((a, b) => a.order - b.order || a.title.localeCompare(b.title));
}

function titleOf(slug) {
  for (const ext of ['.md', '.mdx']) {
    const p = path.join(DOCS, slug + ext);
    if (fs.existsSync(p)) return readDoc(slug + ext).fm.title;
  }
  return slug;
}

const HOWTO = [
  ['Data & models', ['add-a-database', 'add-model', 'query-data', 'paginate', 'seed-data', 'load-data', 'multi-database', 'multi-tenancy']],
  ['Web layer', ['add-controller', 'validate-requests', 'respond-formats', 'render-views', 'handle-errors', 'add-middleware', 'serve-assets', 'build-a-spa', 'websockets']],
  ['Background work', ['add-worker', 'choose-queue-backend', 'schedule-jobs', 'write-task', 'send-email']],
  ['Auth & security', ['jwt-auth', 'api-key-auth', 'jwt-locations', 'hash-passwords']],
  ['Testing', ['request-tests', 'model-tests', 'fixtures-snapshots']],
  ['Ops & configuration', ['configure-storage', 'use-cache', 'run-sqlite-in-production', 'configure-logging', 'connect-over-tls', 'deploy']],
  ['Generators & tooling', ['use-generators', 'override-templates', 'run-doctor']],
];

export const SIDEBAR = [
  { label: 'Tutorials', items: listDir('tutorials') },
  {
    label: 'How-to guides',
    groups: HOWTO.map(([label, slugs]) => ({
      label,
      items: slugs.map((s) => ({ slug: `how-to/${s}`, title: titleOf(`how-to/${s}`) })),
    })),
  },
  { label: 'Reference', items: listDir('reference') },
  { label: 'Explanation', items: listDir('explanation') },
  { label: 'Extras', items: listDir('extras') },
  { label: 'Resources', items: listDir('resources') },
];

// ---------- markdown -> html ----------
const slugify = (s) =>
  s.toLowerCase().replace(/<[^>]+>/g, '').replace(/[^\w\s-]/g, '').trim().replace(/\s+/g, '-');

const textOf = (n) => (n.type === 'text' ? n.value : (n.children ?? []).map(textOf).join(''));

function walk(node, fn, parent = null, idx = 0) {
  fn(node, parent, idx);
  if (node.children) node.children.forEach((c, i) => walk(c, fn, node, i));
}

const LANG_LABEL = { sh: 'Terminal', rust: 'Rust', yaml: 'YAML', toml: 'TOML', json: 'JSON', text: 'Text' };

function codeFigure(code, lang) {
  const known = ['rust', 'sh', 'yaml', 'toml', 'json'].includes(lang);
  const inner = hl.codeToHtml(code, { lang: known ? lang : 'text', theme: 'css-variables' });
  // first comment line `// src/...` becomes the filename when present
  const fileMatch = code.match(/^\/\/\s*(\S+\.\w+)\s*$/m);
  const file = lang === 'rust' && fileMatch && code.startsWith('//') ? fileMatch[1] : '';
  const label = file || LANG_LABEL[known ? lang : 'text'];
  return `<figure class="code" data-lang="${known ? lang : 'text'}"><figcaption><span class="code-label">${label}</span><button class="code-copy" type="button">Copy</button></figcaption>${inner}</figure>`;
}

// Turn a "Field | Type | … | Purpose" table into a parameter list (used by direction B).
function tableToParams(table) {
  const rows = [];
  walk(table, (n) => {
    if (n.type === 'element' && n.tagName === 'tr') rows.push(n.children.filter((c) => c.type === 'element'));
  });
  const head = rows.shift().map(textOf);
  if (!/^(field|key|option|method|name)/i.test(head[0]) || head.length < 3) return null;
  const items = rows.map((cells) => {
    const name = cells[0];
    const desc = cells[cells.length - 1];
    const metas = cells.slice(1, -1);
    return {
      type: 'element', tagName: 'div', properties: { className: ['param'] },
      children: [
        { type: 'element', tagName: 'div', properties: { className: ['param-head'] }, children: [
          { type: 'element', tagName: 'span', properties: { className: ['param-name'] }, children: name.children },
          ...metas.map((m, i) => ({
            type: 'element', tagName: 'span',
            properties: { className: ['param-meta'], title: head[i + 1] },
            children: textOf(m).trim() === 'none' ? [] : m.children,
          })).filter((m) => m.children.length),
        ] },
        { type: 'element', tagName: 'div', properties: { className: ['param-desc'] }, children: desc.children },
      ],
    };
  });
  return { type: 'element', tagName: 'div', properties: { className: ['params'] }, children: items };
}

export function renderDoc(rel, { params = false } = {}) {
  const { fm, body } = readDoc(rel);
  const toc = [];
  const tree = unified().use(remarkParse).use(remarkGfm).use(remarkRehype, { allowDangerousHtml: true })
    .runSync(unified().use(remarkParse).use(remarkGfm).parse(body));
  walk(tree, (n, parent, i) => {
    if (n.type !== 'element') return;
    if (n.tagName === 'h2' || n.tagName === 'h3') {
      const t = textOf(n);
      const id = slugify(t);
      n.properties.id = id;
      toc.push({ depth: Number(n.tagName[1]), text: t, id });
    }
    if (n.tagName === 'a' && String(n.properties.href ?? '').startsWith('/')) n.properties.href = '#';
    if (n.tagName === 'pre' && n.children[0]?.tagName === 'code') {
      const c = n.children[0];
      const lang = (c.properties.className ?? []).find((x) => String(x).startsWith('language-'))?.slice(9) ?? 'text';
      parent.children[i] = { type: 'raw', value: codeFigure(textOf(c).replace(/\n$/, ''), lang) };
    }
    if (n.tagName === 'table') {
      const p = params ? tableToParams(n) : null;
      parent.children[i] = p ?? { type: 'element', tagName: 'div', properties: { className: ['table-wrap'] }, children: [n] };
    }
  });
  let html = unified().use(rehypeStringify, { allowDangerousHtml: true }).stringify(tree);
  html = html.replace(/<div class="infobox">/g, '<div class="aside">');
  return { title: fm.title, description: fm.description, html, toc };
}

// ---------- page building ----------
const PAGES = {
  guide: { rel: 'tutorials/your-first-app.md', slug: 'tutorials/your-first-app', section: 'Tutorials', kind: 'Tutorial', minutes: 10,
    prev: null, next: { title: 'The Tour', section: 'Tutorials' } },
  reference: { rel: 'reference/app-context.md', slug: 'reference/app-context', section: 'Reference', kind: 'Reference', minutes: 6,
    prev: { title: titleOf('reference/hooks') ?? 'Hooks', section: 'Reference' }, next: { title: titleOf('reference/configuration'), section: 'Reference' } },
};

const THEME_SCRIPT = `<script>(function(){try{var q=new URLSearchParams(location.search).get('theme');var t=q||localStorage.getItem('proto-theme');if(t)document.documentElement.dataset.theme=t;}catch(e){}})();</script>`;
const UI_SCRIPT = `<script>
document.addEventListener('click',function(e){
  var t=e.target.closest('[data-toggle-theme]');
  if(t){var r=document.documentElement;var cur=r.dataset.theme||(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');var n=cur==='dark'?'light':'dark';r.dataset.theme=n;try{localStorage.setItem('proto-theme',n)}catch(_){}}
  var m=e.target.closest('[data-toggle-menu]');
  if(m){document.body.classList.toggle('menu-open')}
  var c=e.target.closest('.code-copy');
  if(c){var pre=c.closest('figure').querySelector('pre');try{navigator.clipboard.writeText(pre.innerText)}catch(_){}c.textContent='Copied';setTimeout(function(){c.textContent='Copy'},1200)}
});
</script>`;

export function shell({ title, css, body, bodyClass = '' }) {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
${THEME_SCRIPT}
<link rel="stylesheet" href="../shared/base.css">
<link rel="stylesheet" href="${css}">
</head>
<body class="${bodyClass}">
${body}
${UI_SCRIPT}
</body>
</html>
`;
}

setSample(codeFigure(`// src/controllers/articles.rs
use loco_rs::prelude::*;
use crate::models::_entities::articles;
use crate::views::article::ArticleResponse;

pub async fn list(State(ctx): State<AppContext>) -> Result<Response> {
    let items = articles::Model::latest(&ctx.db).await?;
    let res: Vec<_> = items.iter().map(ArticleResponse::new).collect();
    format::json(res)
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("articles")
        .add("/", get(list))
}`, 'rust'));

for (const dir of DIRECTIONS) {
  const out = path.join(HERE, dir.id);
  fs.mkdirSync(out, { recursive: true });
  for (const [key, page] of Object.entries(PAGES)) {
    const doc = renderDoc(page.rel, { params: dir.params && key === 'reference' });
    const html = shell({
      title: `${doc.title} — Loco docs (${dir.name})`,
      css: 'style.css',
      bodyClass: `docs page-${key}`,
      body: dir.docsPage({ ...page, key, doc, sidebar: SIDEBAR }),
    });
    fs.writeFileSync(path.join(out, `${key}.html`), html);
  }
  fs.writeFileSync(
    path.join(out, 'index.html'),
    shell({ title: `Loco — the one-person framework for Rust (${dir.name})`, css: 'style.css', bodyClass: 'home', body: dir.homePage() }),
  );
  console.log('built', dir.id);
}
