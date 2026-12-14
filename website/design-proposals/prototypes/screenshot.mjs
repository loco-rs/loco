// Screenshots every prototype page at desktop + mobile, light + dark.
//   node screenshot.mjs [direction-id ...]   (default: all three)
// Writes JPEGs to ../img/<direction>/<page>-<device>-<theme>.jpg
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
// The machine-wide Playwright is resolvable through require(), not ESM import.
const { chromium, devices } = createRequire(import.meta.url)('playwright');
const dirs = process.argv.slice(2).length ? process.argv.slice(2) : ['a-book', 'b-product', 'c-brand'];
const pages = ['index', 'guide', 'reference'];
const full = process.env.FULL === '1';

const browser = await chromium.launch();
const ctxs = {
  desktop: await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 }),
  mobile: await browser.newContext({ ...devices['iPhone 13'] }),
};
for (const d of dirs) {
  const out = path.join(HERE, '..', 'img', d);
  fs.mkdirSync(out, { recursive: true });
  for (const p of pages) {
    for (const [dev, ctx] of Object.entries(ctxs)) {
      for (const theme of ['light', 'dark']) {
        const page = await ctx.newPage();
        await page.goto(`file://${path.join(HERE, d, p + '.html')}?theme=${theme}`);
        await page.evaluate(() => document.fonts.ready);
        await page.waitForTimeout(150);
        const file = path.join(out, `${p}-${dev}-${theme}.jpg`);
        await page.screenshot({ path: file, type: 'jpeg', quality: 78, fullPage: full });
        await page.close();
      }
    }
  }
  console.log('shots', d);
}
await browser.close();
