// Close-up shots of a code block + note for each direction, and measured reading metrics.
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright');
const here = path.dirname(fileURLToPath(import.meta.url));
const dirs = ['a-book', 'b-product', 'c-brand'];
const b = await chromium.launch();
const metrics = {};
for (const d of dirs) {
  for (const theme of ['light', 'dark']) {
    const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });
    await p.goto(`file://${here}/${d}/guide.html?theme=${theme}`);
    await p.evaluate(() => document.fonts.ready);
    await p.evaluate(() => { const c = document.querySelectorAll('.prose .code')[1]; window.scrollTo(0, c.getBoundingClientRect().top + scrollY - 260); });
    await p.waitForTimeout(150);
    await p.screenshot({ path: `${here}/../img/${d}/code-desktop-${theme}.jpg`, type: 'jpeg', quality: 78 });
    if (theme === 'light') {
      metrics[d] = await p.evaluate(() => {
        const para = document.querySelector('.prose > p');
        const cs = getComputedStyle(para);
        const ctx = document.createElement('canvas').getContext('2d');
        ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
        const sample = 'The quick brown fox jumps over the lazy dog and keeps running far away';
        const cw = ctx.measureText(sample).width / sample.length;
        const w = para.getBoundingClientRect().width;
        const rgb = s => s.match(/[\d.]+/g).slice(0, 3).map(Number);
        const lum = ([r, g, bb]) => { const f = v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }; return .2126 * f(r) + .7152 * f(g) + .0722 * f(bb); };
        const L1 = lum(rgb(cs.color)), L2 = lum(rgb(getComputedStyle(document.body).backgroundColor));
        const h1 = getComputedStyle(document.querySelector('h1')), h2 = getComputedStyle(document.querySelector('.prose h2'));
        const pre = getComputedStyle(document.querySelector('.code pre'));
        return { font: cs.fontFamily.split(',')[0].replace(/'/g, ''), size: cs.fontSize, lh: (parseFloat(cs.lineHeight) / parseFloat(cs.fontSize)).toFixed(2), width: Math.round(w), cpl: Math.round(w / cw), contrast: ((Math.max(L1, L2) + .05) / (Math.min(L1, L2) + .05)).toFixed(1), h1: `${h1.fontSize}/${h1.fontWeight}`, h2: `${h2.fontSize}/${h2.fontWeight}`, code: pre.fontSize,
          sidebar: Math.round(document.querySelector('.sidebar').getBoundingClientRect().width), toc: Math.round(document.querySelector('.margin').getBoundingClientRect().width) };
      });
    }
    await p.close();
  }
  const m = await b.newPage({ viewport: { width: 390, height: 844 } });
  await m.goto(`file://${here}/${d}/guide.html`);
  await m.evaluate(() => document.fonts.ready);
  metrics[d].mobile = await m.evaluate(() => { const p = document.querySelector('.prose > p'); const cs = getComputedStyle(p); const ctx = document.createElement('canvas').getContext('2d'); ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`; const s='The quick brown fox jumps over the lazy dog and keeps running far away'; return `${cs.fontSize}, ~${Math.round(p.getBoundingClientRect().width / (ctx.measureText(s).width / s.length))} cpl`; });
  await m.close();
}
await b.close();
fs.writeFileSync(`${here}/metrics.json`, JSON.stringify(metrics, null, 2));
console.log(JSON.stringify(metrics, null, 1));
