// Draws the Alder icon theme's folder icons (issues 238, 1306, 1543):
// warm linen stone folders with a tone-on-tone emblem (reserving copper strictly for selection),
// plus the teal Groves folder.
// Usage: node tools/build-folder-icons.mjs        (rewrites the files; the output is committed)
//        node tools/build-folder-icons.mjs --check (fails if the committed files differ)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const tokens = JSON.parse(fs.readFileSync(path.join(root, 'design/tokens.json'), 'utf8'));
const copper = tokens.color.accent.copper[0];

// The geometry, gradients and emblem placement are folder() in design/mockups/src/files.js, on the
// same 64-unit box. Its gradient stops are drawing colours with no token. The Groves front is the
// app gradient mixed with white at 62% and 86%, resolved here because SVG icon loaders need not
// support color-mix.
const LINEN = { back: ['#C4BA9F', '#AEA48E'], front: ['#DDD5C2', '#CBC1AC'], ink: '#6F6657' };
const GROVE = { back: ['#5F9A94', '#245258'], front: ['#9CC0BD', '#75A8A3'], ink: '#245258' };

const backPath = 'M5 15a5 5 0 0 1 5-5h13.6a5 5 0 0 1 3.7 1.64l2.7 2.96A5 5 0 0 0 33.7 16.24H54a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z';
const frontClosed = 'M5 25.5a5 5 0 0 1 5-5h44a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z';
const frontOpen = 'M13.6 27a4 4 0 0 1 3.9-3H58a2.6 2.6 0 0 1 2.5 3.3L57.2 50a4 4 0 0 1-3.9 3H5Z';
const lightClosed = 'M5.5 25.5A4.5 4.5 0 0 1 10 21h44a4.5 4.5 0 0 1 4.5 4.5';
const lightOpen = 'M17.5 24.5h40.5';

// Lucide glyphs, from the same artwork the mockups draw with.
const src = fs.readFileSync(path.join(root, 'design/mockups/src/icons.js'), 'utf8');
const lucide = JSON.parse(src.slice(src.indexOf('{', src.indexOf('window.ICONS')), src.lastIndexOf('}') + 1));

// Icon name to Lucide glyph. Desktop, Public and Templates are plain, as the mockup draws them.
const icons = {
  folder: null,
  'inode-directory': null,
  'folder-documents': 'file-text',
  'folder-download': 'download',
  'folder-music': 'music',
  'folder-pictures': 'image',
  'folder-videos': 'video',
  'folder-projects': 'folder-git-2',
  'folder-publicshare': null,
  'folder-templates': null,
  'folder-remote': 'globe',
  'user-home': 'house',
  'user-desktop': null,
};

function svg(id, glyph, { colors = LINEN, open = false } = {}) {
  if (glyph && !lucide[glyph]) throw new Error(`Missing Lucide artwork: ${glyph}`);
  const emblem = glyph
    ? `<g transform="translate(23.5 28.5) scale(.71)" stroke="${colors.ink}" stroke-opacity=".62" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">${lucide[glyph]}</g>\n`
    : '';
  const stops = ([a, b]) => `<stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 64 64">
<defs><linearGradient id="${id}b" x1="0" y1="0" x2="0" y2="1">${stops(colors.back)}</linearGradient>
<linearGradient id="${id}f" x1="0" y1="0" x2="0" y2="1">${stops(colors.front)}</linearGradient></defs>
<path d="${backPath}" fill="url(#${id}b)"/>
<path d="${open ? frontOpen : frontClosed}" fill="url(#${id}f)"/>
<path d="${open ? lightOpen : lightClosed}" fill="none" stroke="#fff" stroke-opacity=".55"/>
${emblem}</svg>
`;
}

const files = new Map();
const places = 'image/rootfs/usr/share/icons/Alder/scalable/places';
let n = 0;
for (const [name, glyph] of Object.entries(icons)) files.set(`${places}/${name}.svg`, svg(`f${n++}`, glyph));
files.set(`${places}/folder-open.svg`, svg('fo', null, { open: true }));
files.set(`${places}/folder-groves.svg`, svg('groves', 'boxes', { colors: GROVE }));

// The sheet shown in the pull request: every icon at 64 and 32 on paper, and on warm charcoal.
function sheet() {
  const names = [...files.keys()].map((f) => path.basename(f, '.svg'));
  const cell = 120;
  const cols = 7;
  const rows = Math.ceil(names.length / cols);
  const panel = (bg, fg, y0) =>
    names
      .map((nm, i) => {
        const x = 20 + (i % cols) * cell;
        const y = y0 + Math.floor(i / cols) * 128;
        const body = files.get(`${places}/${nm}.svg`).replace(/<svg[^>]*>/, '').replace('</svg>', '').replace(/id="(\w+)([bf])"/g, `id="$1$2${y0}"`).replace(/url\(#(\w+)([bf])\)/g, `url(#$1$2${y0})`);
        return `<g transform="translate(${x} ${y})"><g transform="scale(1.125)">${body}</g><g transform="translate(78 4) scale(.375)">${body}</g><text x="36" y="96" font-family="Inter, sans-serif" font-size="10" text-anchor="middle" fill="${fg}">${nm}</text></g>`;
      })
      .join('\n');
  const h = rows * 128 + 20;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${cols * cell + 40}" height="${h * 2 + 20}" viewBox="0 0 ${cols * cell + 40} ${h * 2 + 20}">
<rect width="100%" height="${h}" fill="${tokens.color.light.paper}"/>
<rect y="${h}" width="100%" height="${h + 20}" fill="${tokens.color.dark.paper}"/>
${panel(null, tokens.color.light.ink, 20)}
${panel(null, tokens.color.dark.ink, h + 20)}
</svg>
`;
}
files.set('docs/evidence/icons/alder-folders.svg', sheet());

let bad = 0;
for (const [f, text] of files) {
  const p = path.join(root, f);
  if (process.argv.includes('--check')) {
    if (!fs.existsSync(p) || fs.readFileSync(p, 'utf8') !== text) { console.error(`differs: ${f}`); bad++; }
  } else {
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, text);
  }
}
if (bad) process.exit(1);
console.log(`${files.size} files ${process.argv.includes('--check') ? 'match' : 'written'} (copper ${copper})`);
