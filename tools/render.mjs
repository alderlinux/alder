// Renders design/mockups/src/<name>.html to design/mockups/<name>.png with headless Chromium (playwright-core):
// 1728x1080 logical pixels at 2x (3456x2160), or the size a page asks for in <meta name="alder-size" content="WxH">.
//
//   CHROME=/path/to/chrome-headless-shell PW_REQUIRE_FROM=/dir/with/node_modules node tools/render.mjs [--lint] [--diagrams] [name ...]
//
// --lint also reports text that is clipped without an ellipsis and elements that stick out of the page.
// --diagrams also renders design/diagrams/<name>.svg to a PNG beside it, with Alder's fonts, for checking by eye (the PNGs are not committed).
// Pages are NN-name.html and the milestone sets p0-*, m1-*, m2-*, m3-*. The compare pages embed other PNGs, so they are rendered last.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createRequire } from 'node:module';

const here = path.dirname(fileURLToPath(import.meta.url));
const design = path.join(here, '../design/mockups');
const diaDir = path.join(here, '../design/diagrams');
const fontsUrl = pathToFileURL(path.join(here, '../design/fonts')).href;
const require = createRequire(process.env.PW_REQUIRE_FROM ? process.env.PW_REQUIRE_FROM + '/' : import.meta.url);
const { chromium } = require('playwright-core');
const args = process.argv.slice(2);
const lint = args.includes('--lint');
const diagrams = args.includes('--diagrams');
const pick = (dir, ext) => fs.readdirSync(dir).filter(f => f.endsWith(ext) && !f.startsWith('.')).map(f => f.slice(0, -ext.length)).sort();
const want = args.filter(a => !a.startsWith('--'));
const browser = await chromium.launch({ executablePath: process.env.CHROME, args: ['--no-sandbox', '--font-render-hinting=none', '--allow-file-access-from-files'] });
const names = fs.readdirSync(path.join(design, 'src')).filter(f => /^(\d\d[a-z]?|p0|m[123])-.*\.html$/.test(f)).map(f => f.slice(0, -5))
  .filter(n => !want.length || want.includes(n)).sort((a, b) => (/compare/.test(a) - /compare/.test(b)) || a.localeCompare(b));
let problems = 0;
for (const name of names) {
  const page = await browser.newPage({ viewport: { width: 1728, height: 1080 }, deviceScaleFactor: 2 });
  page.on('console', m => { if (m.type() === 'error') { problems++; console.error(`[${name}]`, m.text()); } });
  page.on('pageerror', e => { problems++; console.error(`[${name}]`, e.message); });
  await page.goto(pathToFileURL(path.join(design, 'src', name + '.html')).href);
  const size = await page.evaluate(() => {
    const m = document.querySelector('meta[name="alder-size"]');
    return m ? m.content.split('x').map(Number) : null;
  });
  if (size) await page.setViewportSize({ width: size[0], height: size[1] });
  await page.evaluate(() => Promise.all([document.fonts.ready, ...[...document.images].map(i => i.decode().catch(() => {}))]));
  await page.waitForTimeout(200);
  if (lint) {
    const found = await page.evaluate(() => {
      const out = [];
      const W = innerWidth, H = innerHeight;
      const label = e => `${e.tagName.toLowerCase()}.${String(e.className.baseVal ?? e.className).trim().split(/\s+/).join('.')} "${(e.textContent || '').trim().slice(0, 40)}"`;
      const scaled = e => { for (let p = e; p; p = p.parentElement) { const t = getComputedStyle(p).transform; if (t && t !== 'none' && !/^matrix\(1, 0, 0, 1,/.test(t)) return true; } return false; };
      for (const e of document.body.querySelectorAll('*')) {
        if (e.closest('svg') || scaled(e)) continue;
        const cs = getComputedStyle(e);
        if (!e.children.length && e.textContent.trim() && cs.overflow !== 'visible' && cs.textOverflow !== 'ellipsis' && e.scrollWidth > e.clientWidth + 1)
          out.push('clipped text: ' + label(e));
        if (cs.whiteSpace === 'nowrap' && !e.children.length && e.textContent.trim() && e.parentElement) {
          const r = e.getBoundingClientRect(), pr = e.parentElement.getBoundingClientRect();
          if (r.width > 0 && r.right > pr.right + 1.5 && getComputedStyle(e.parentElement).overflow === 'visible' && cs.textOverflow !== 'ellipsis' && cs.position === 'static') out.push('text overflows its parent: ' + label(e));
        }
        // A split button can lose just its icon to the next pane without clipping any text.
        if (e.matches('.fl-proj .btn')) {
          const row = e.closest('.fl-proj').getBoundingClientRect(), r = e.getBoundingClientRect();
          if (r.left < row.left - 0.5 || r.right > row.right + 0.5 || r.top < row.top - 0.5 || r.bottom > row.bottom + 0.5)
            out.push('outside the project row: ' + label(e));
        }
        if (e.classList.contains('panel') || e.classList.contains('nc') || e.classList.contains('preview') || e.classList.contains('win') || e.classList.contains('tp')) {
          const r = e.getBoundingClientRect();
          if (r.left < -0.5 || r.top < -0.5 || r.right > W + 0.5 || r.bottom > H + 0.5) out.push('off the page: ' + label(e) + ` [${r.left | 0},${r.top | 0},${r.right | 0},${r.bottom | 0}]`);
        }
      }
      return [...new Set(out)];
    });
    for (const f of found) { problems++; console.error(`[${name}] ${f}`); }
  }
  await page.screenshot({ path: path.join(design, name + '.png'), fullPage: !!size });
  console.log('render', name);
  await page.close();
}
if (diagrams) for (const name of pick(diaDir, '.svg')) {
  const svg = fs.readFileSync(path.join(diaDir, name + '.svg'), 'utf8');
  const m = svg.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/);
  const [w, h] = [Math.ceil(+m[1]), Math.ceil(+m[2])];
  const page = await browser.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: 2 });
  const html = `<!doctype html><meta charset="utf-8"><style>
    @font-face { font-family: Inter; src: url("${fontsUrl}/Inter-Variable.ttf"); font-weight: 100 900; }
    @font-face { font-family: Fraunces; src: url("${fontsUrl}/Fraunces-Variable.ttf"); font-weight: 100 900; }
    @font-face { font-family: "JetBrains Mono"; src: url("${fontsUrl}/JetBrainsMono-Variable.ttf"); font-weight: 100 800; }
    html, body { margin: 0; } svg { display: block; width: ${w}px; height: ${h}px; }</style>${svg.replace(/<\?xml[^>]*\?>/, '')}`;
  const tmp = path.join(diaDir, `.${name}.render.html`);
  fs.writeFileSync(tmp, html);
  await page.goto(pathToFileURL(tmp).href);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(diaDir, name + '.png') });
  fs.unlinkSync(tmp);
  console.log('diagram', name);
  await page.close();
}
await browser.close();
if (problems) console.error(`${problems} problem(s) reported`);
