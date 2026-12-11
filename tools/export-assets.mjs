// Exports standalone SVG assets from the mockup kit: wallpapers, app icons, the Alder mark and the
// symbolic icons used by the Rust spike. Usage: node export-assets.mjs
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const src = path.join(here, '../design/mockups/src');
const ctx = { window: { ALDER_GRAIN: true }, console };
ctx.window.window = ctx.window;
vm.createContext(ctx);
for (const f of ['icons.js', 'kit.js']) vm.runInContext(fs.readFileSync(path.join(src, f), 'utf8'), ctx);
const { Alder, ICONS } = ctx.window;

const out = path.join(here, '../design/assets');
for (const d of ['wallpapers', 'app-icons', 'symbolic']) fs.mkdirSync(path.join(out, d), { recursive: true });
for (const mood of ['dawn', 'dusk', 'night']) fs.writeFileSync(path.join(out, 'wallpapers', `fen-${mood}.svg`), Alder.wallpaper(mood, 3840, 2400, 11) + '\n');
for (const k of Object.keys(Alder.APPS)) {
  // Stand-ins for other people's apps are not Alder's artwork, and an alias is a second name for one drawing.
  if (Alder.APPS[k].placeholder || Alder.APPS[k].alias) continue;
  const svg = Alder.appIcon(k, 256).replace('<svg class="app-icon"', '<svg xmlns="http://www.w3.org/2000/svg"');
  fs.writeFileSync(path.join(out, 'app-icons', `${k}.svg`), svg.replace(/\n\s+/g, '\n') + '\n');
}
const markSvg = (c, a) => Alder.mark(256, c, a).replace('<svg class="i mark"', '<svg xmlns="http://www.w3.org/2000/svg"');
fs.writeFileSync(path.join(out, 'alder-mark.svg'), markSvg('#1F3A2E', '#B85C2A') + '\n');
fs.writeFileSync(path.join(out, 'alder-mark-light.svg'), markSvg('#F4EEDF', '#E08A52') + '\n');
for (const n of ['search', 'wifi', 'volume-2', 'battery-medium', 'plus', 'chevron-right', 'file-text', 'monitor', 'terminal', 'layout-grid', 'file', 'settings', 'app-window', 'zap', 'corner-down-left']) {
  fs.writeFileSync(path.join(out, 'symbolic', `${n}.svg`),
    `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#1D2320" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[n]}</svg>\n`);
}
console.log('exported assets to', out);
