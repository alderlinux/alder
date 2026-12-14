// Draws the Alder icon theme's folder icons (issue 238) from the Fen palette in design/tokens.json:
// copper folders, plus the teal Groves folder from the Files Home drawing.
// Usage: node tools/build-folder-icons.mjs        (rewrites the files; the output is committed)
//        node tools/build-folder-icons.mjs --check (fails if the committed files differ)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const tokens = JSON.parse(fs.readFileSync(path.join(root, 'design/tokens.json'), 'utf8'));
const accent = (name) => tokens.color.accent[name][0]; // the light-mode accent: it must read on the folder's peach
const copper = accent('copper');

// The folder: a back panel with its tab, a front panel, a thin top light. Values are the app icons'
// copper gradient (design/assets/app-icons) so the folders and the apps are one family.
const BACK = ['#D98A50', '#C97D43'];
const FRONT = ['#F3C698', '#EDB57C'];
const EDGE = '#8F4E22'; // copper's shadow: emblems and the open folder's inner edge

const backPath = 'M6 12a3 3 0 0 1 3-3h9.6a3 3 0 0 1 2.3 1.1l1.9 2.3a3 3 0 0 0 2.3 1.1H39a3 3 0 0 1 3 3V37a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3Z';
const frontClosed = 'M6 20a3 3 0 0 1 3-3h30a3 3 0 0 1 3 3v17a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3Z';
const frontOpen = 'M10.2 20.6a3 3 0 0 1 2.9-2.3h30.4a2 2 0 0 1 1.9 2.6L42.9 37.6a3 3 0 0 1-2.9 2.4H6Z';

const stroke = (color, d, extra = '') =>
  `<path d="${d}" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"${extra}/>`;
const dot = (color, cx, cy, r) =>
  `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${color}" stroke-width="2"/>`;

// Emblems, drawn in the front panel (x 6..42, y 17..40), about 14 units across.
const emblems = {
  'folder-documents': (c) => stroke(c, 'M18 25h12M18 29.5h12M18 34h7'),
  'folder-download': (c) => stroke(c, 'M24 23.5v9.5M19.5 28.8l4.5 4.5 4.5-4.5'),
  'folder-music': (c) => dot(c, 20, 34, 2.4) + dot(c, 29, 32, 2.4) + stroke(c, 'M22.4 34V24l9-2v10'),
  'folder-pictures': (c) => stroke(c, 'M17 35.5l5.6-7.2 4.2 4.8 3-3.6 5.2 6Z') + dot(c, 29.5, 25.5, 1.8),
  'folder-videos': (c) => stroke(c, 'M21 24v10.5l9.5-5.25Z'),
  'folder-publicshare': (c) =>
    dot(c, 30, 24.8, 2.3) + dot(c, 18.5, 29.5, 2.3) + dot(c, 30, 34.2, 2.3) + stroke(c, 'M20.6 28.4l7.3-2.5M20.6 30.6l7.3 2.5'),
  'folder-templates': (c) => stroke(c, 'M18 24h12v11H18Z', ' stroke-dasharray="2.6 2.6"'),
  'folder-remote': (c) => dot(c, 24, 29.3, 6) + stroke(c, 'M18 29.3h12M24 23.3c-3 3.3-3 8.7 0 12M24 23.3c3 3.3 3 8.7 0 12'),
  'user-home': (c) => stroke(c, 'M17 30l7-6.4 7 6.4M19.5 28.5V35h9V28.5'),
  'user-desktop': (c) => stroke(c, 'M17.5 24h13v8h-13ZM21.5 35.5h5'),
};
const tint = {
  'folder-documents': 'ochre', 'folder-download': 'fen', 'folder-music': 'heather', 'folder-pictures': 'moss',
  'folder-videos': 'clay', 'folder-publicshare': 'slate', 'folder-templates': 'ochre', 'folder-remote': 'fen',
  'user-home': 'copper', 'user-desktop': 'slate',
};

function svg(name, id, open, emblem) {
  const front = open ? frontOpen : frontClosed;
  const e = emblem ? emblems[emblem](tint[emblem] === 'copper' ? EDGE : accent(tint[emblem])) : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 48 48">
<defs><linearGradient id="${id}b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${BACK[0]}"/><stop offset="1" stop-color="${BACK[1]}"/></linearGradient>
<linearGradient id="${id}f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${FRONT[0]}"/><stop offset="1" stop-color="${FRONT[1]}"/></linearGradient></defs>
<path d="${backPath}" fill="url(#${id}b)"/>
<path d="${front}" fill="url(#${id}f)"/>
<path d="${open ? 'M13.2 18.8h30.2' : 'M9 17.6h30'}" fill="none" stroke="#fff" stroke-opacity=".55" stroke-width="1"/>
${e}
</svg>
`;
}

// 15-files-home: the Groves app gradient, mixed with white at 62% and 86% for the
// front panel. Resolve the stops here because SVG icon loaders need not support color-mix.
// Keep files.js's 64-unit drawing inside the sheet's usual 48-unit coordinate system.
function grovesFolder() {
  const src = fs.readFileSync(path.join(root, 'design/mockups/src/icons.js'), 'utf8');
  const { boxes } = JSON.parse(src.slice(src.indexOf('{', src.indexOf('window.ICONS')), src.lastIndexOf('}') + 1));
  if (!boxes) throw new Error('Missing Lucide boxes artwork');
  return `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 48 48">
<defs><linearGradient id="grovesb" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5F9A94"/><stop offset="1" stop-color="#245258"/></linearGradient>
<linearGradient id="grovesf" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#9CC0BD"/><stop offset="1" stop-color="#75A8A3"/></linearGradient></defs>
<g transform="scale(.75)">
<path d="M5 15a5 5 0 0 1 5-5h13.6a5 5 0 0 1 3.7 1.64l2.7 2.96A5 5 0 0 0 33.7 16.24H54a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="url(#grovesb)"/>
<path d="M5 25.5a5 5 0 0 1 5-5h44a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="url(#grovesf)"/>
<path d="M5.5 25.5A4.5 4.5 0 0 1 10 21h44a4.5 4.5 0 0 1 4.5 4.5" fill="none" stroke="#fff" stroke-opacity=".55"/>
<g transform="translate(23.5 28.5) scale(.71)" stroke="#245258" stroke-opacity=".62" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">${boxes}</g>
</g>
</svg>
`;
}

const files = new Map();
const places = 'image/rootfs/usr/share/icons/Alder/scalable/places';
files.set(`${places}/folder.svg`, svg('folder', 'f0', false, null));
files.set(`${places}/folder-open.svg`, svg('folder-open', 'f1', true, null));
files.set(`${places}/inode-directory.svg`, svg('inode-directory', 'f2', false, null));
let n = 3;
for (const name of Object.keys(emblems)) files.set(`${places}/${name}.svg`, svg(name, `f${n++}`, false, name));

files.set(`${places}/folder-groves.svg`, grovesFolder());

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
        return `<g transform="translate(${x} ${y})"><g transform="scale(1.5)">${body}</g><g transform="translate(78 4) scale(.5)">${body}</g><text x="36" y="96" font-family="Inter, sans-serif" font-size="10" text-anchor="middle" fill="${fg}">${nm}</text></g>`;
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
