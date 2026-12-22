// Writes Alder's icon theme from design/icons.toml (issue 1301): the symbolic set, drawn with Lucide
// (ISC licence; the paths are design/mockups/src/icons.js) and its one index.theme.
// The image ships image/rootfs/usr/share/icons/Alder, and development runs read the same folder
// (alder_ui::widgets::register_dev_icons). The folder icons in scalable/places are drawn by
// tools/build-folder-icons.mjs; this script only lists their directory in index.theme.
//
//   node tools/build-icon-theme.mjs               rewrite the files (commit them)
//   node tools/build-icon-theme.mjs --check       fail if the committed files differ (CI)
//   node tools/build-icon-theme.mjs --self-check  fail unless the validator refuses broken SVGs (CI)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');
const theme = 'image/rootfs/usr/share/icons/Alder';
const contexts = {
  actions: 'Actions', apps: 'Applications', categories: 'Categories', devices: 'Devices',
  mimetypes: 'MimeTypes', places: 'Places', status: 'Status',
};
const STROKE = '1.75';
// What a renderer that does not read gpa (librsvg, Qt, GTK before 4.20) strokes with: without it
// an icon another app asks for by the same name (folder-symbolic) draws nothing.
const FALLBACK = '#222222';
// The Alder mark is not a Lucide glyph: it keeps the weight the mockups draw it with (kit.js `mark`).
const STROKES = { 'alder-mark': '2.4' };

function fail(message) {
  console.error(`build-icon-theme: ${message}`);
  process.exit(1);
}

// The subset of TOML the list uses: [sections], `key = "string"` or 'string', and `names = [ "a", ]`.
function parseList(text) {
  const out = {};
  let section = null;
  const lines = text.split('\n').map((l) => l.replace(/^\s*#.*$/, '').trim());
  for (let i = 0; i < lines.length; i++) {
    let line = lines[i];
    if (!line) continue;
    let m = line.match(/^\[([a-z]+)\]$/);
    if (m) {
      if (out[m[1]]) fail(`[${m[1]}] appears twice in design/icons.toml`);
      section = out[m[1]] = {};
      continue;
    }
    if (line.startsWith('names = [')) {
      while (!line.endsWith(']') && i + 1 < lines.length) line += lines[++i];
      const items = line.slice('names = ['.length, -1).split(',').map((s) => s.trim()).filter(Boolean);
      if (!section || !line.endsWith(']') || !items.every((s) => /^"[a-z0-9-]+"$/.test(s))) fail(`bad names list: ${line}`);
      section.names = items.map((s) => s.slice(1, -1));
      continue;
    }
    m = line.match(/^([a-z0-9-]+) = (?:"([^"\\]*)"|'([^']*)')(?: *#.*)?$/);
    if (!section || !m || m[1] in section) fail(`cannot read this line of design/icons.toml: ${line}`);
    section[m[1]] = m[2] ?? m[3];
  }
  return out;
}

// GTK 4.20+ symbolic SVG: gpa:stroke="foreground" recolours a stroked shape with the widget's text
// colour, gpa:fill the few Lucide shapes that are filled. A shape that names its own gpa:stroke (the
// mark's midrib) keeps it.
function symbolic(body, stroke = STROKE) {
  const marked = body.replace(/<(path|circle|rect|line|polyline|polygon|ellipse) ([^>]*?)\s*\/>/g, (_, tag, attrs) => {
    const filled = attrs.includes('fill="currentColor"') ? ' gpa:fill="foreground"' : '';
    const paint = attrs.includes('gpa:stroke=') ? '' : ' gpa:stroke="foreground"';
    return `<${tag}${paint}${filled} ${attrs} />`;
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" xmlns:gpa="https://www.gtk.org/grappa" gpa:version="1" width="16" height="16" viewBox="0 0 24 24"><g fill="none" stroke="${FALLBACK}" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round">${marked}</g></svg>
`;
}

const SHAPES = new Set(['path', 'circle', 'rect', 'line', 'polyline', 'polygon', 'ellipse']);

// What every generated SVG must be. A strict reader of the little XML these files use: elements and
// quoted attributes only (no text, entities, comments or processing instructions). Returns the faults.
export function faults(svg, stroke = STROKE) {
  const bad = [];
  const tag = /<(\/)?([A-Za-z][\w:-]*)((?:\s+[\w:-]+="[^"<&]*")*)\s*(\/)?>/y;
  const stack = [];
  let at = 0, roots = 0, strokes = 0;
  const source = svg.trimEnd();
  while (at < source.length) {
    if (/\s/.test(source[at])) { at++; continue; }
    tag.lastIndex = at;
    const m = tag.exec(source);
    if (!m) return [...bad, `not well-formed at byte ${at}: ${JSON.stringify(source.slice(at, at + 40))}`];
    at = tag.lastIndex;
    const [, closing, name, attrText, selfClosed] = m;
    if (closing) {
      if (attrText || selfClosed || stack.pop() !== name) return [...bad, `</${name}> closes nothing`];
      continue;
    }
    const attrs = new Map();
    for (const [, k, v] of attrText.matchAll(/([\w:-]+)="([^"]*)"/g)) {
      if (attrs.has(k)) bad.push(`${name} repeats ${k}`);
      attrs.set(k, v);
    }
    if (!stack.length) {
      roots++;
      if (name !== 'svg') bad.push(`the root is <${name}>, not <svg>`);
      if (attrs.get('viewBox') !== '0 0 24 24') bad.push('the viewBox is not "0 0 24 24"');
      if (attrs.get('xmlns') !== 'http://www.w3.org/2000/svg') bad.push('no SVG namespace');
    } else if (name === 'text') bad.push('has <text>');
    else if (name !== 'g' && !SHAPES.has(name)) bad.push(`<${name}> is not an element an icon may use`);
    for (const [k, v] of attrs) {
      if (k === 'href' || k.endsWith(':href') || k === 'style' || /url\(|data:|file:/.test(v)) bad.push(`external reference in ${k}`);
      if (/^https?:/.test(v) && !k.startsWith('xmlns')) bad.push(`external reference in ${k}`);
      if (k === 'stroke-width') {
        strokes++;
        if (v !== stroke) bad.push(`stroke-width ${v}, not ${stroke}`);
      }
    }
    if (!selfClosed) stack.push(name);
  }
  if (stack.length) bad.push(`<${stack.at(-1)}> is not closed`);
  if (roots !== 1) bad.push(`${roots} root elements`);
  if (!strokes) bad.push(`no stroke-width ${stroke}`);
  if (!source.includes(`stroke="${FALLBACK}"`)) bad.push('no stroke for renderers that do not read gpa');
  return bad;
}

function selfCheck() {
  const good = symbolic('<path d="M1 1h2"/>');
  if (faults(good).length) fail(`self-check: a good icon is refused: ${faults(good)}`);
  const planted = {
    'another viewBox': good.replace('0 0 24 24', '0 0 16 16'),
    'another stroke': good.replace('"1.75"', '"2"'),
    'a stroke on one shape': good.replace('<path ', '<path stroke-width="3" '),
    text: good.replace('</g>', '<text>a</text></g>'),
    'an external reference': good.replace('</g>', '<image href="x.png" /></g>'),
    'a url() paint': good.replace('fill="none"', 'fill="url(#a)"'),
    'no fallback stroke': good.replace(` stroke="${FALLBACK}"`, ''),
    'an unclosed element': good.replace('</g>', ''),
    'an unquoted attribute': good.replace('width="16"', 'width=16'),
  };
  for (const [what, svg] of Object.entries(planted)) {
    if (!faults(svg).length) fail(`self-check: ${what} was accepted`);
  }
  console.log(`self-check: ${Object.keys(planted).length} broken icons refused`);
}

// name -> { context, body }, in the list's order.
function iconSet() {
  const list = parseList(read('design/icons.toml'));
  const src = read('design/mockups/src/icons.js');
  const lucide = JSON.parse(src.slice(src.indexOf('{', src.indexOf('window.ICONS')), src.lastIndexOf('}') + 1));
  const { own = {}, alias = {}, ...sections } = list;
  const set = new Map();
  const problems = [];
  for (const [context, { names = [] }] of Object.entries(sections)) {
    if (!contexts[context]) problems.push(`[${context}] is not a context (${Object.keys(contexts).join(', ')})`);
    for (const name of names) {
      const body = own[name] ?? lucide[name];
      if (set.has(name)) problems.push(`${name} is listed twice`);
      else if (!body) problems.push(`${name} is not in design/mockups/src/icons.js: add it to tools/build-icons.mjs and run that, or draw it under [own]`);
      else set.set(name, { context, body });
    }
  }
  for (const name of Object.keys(own)) {
    if (!set.has(name)) problems.push(`[own] ${name} is in no section`);
    if (lucide[name]) problems.push(`[own] ${name} hides a Lucide glyph of the same name`);
  }
  for (const [name, target] of Object.entries(alias)) {
    if (set.has(name)) problems.push(`[alias] ${name} is already an icon`);
    else if (!set.has(target)) problems.push(`[alias] ${name} points at ${target}, which is not listed`);
    else set.set(name, set.get(target));
  }
  if (problems.length) fail(`design/icons.toml:\n  ${problems.join('\n  ')}`);
  return set;
}

function indexTheme(set) {
  const scalable = path.join(root, theme, 'scalable');
  const drawn = fs.existsSync(scalable)
    ? fs.readdirSync(scalable, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort()
    : [];
  for (const d of drawn) if (!contexts[d]) fail(`${theme}/scalable/${d} has no context`);
  const symbolicDirs = [...new Set([...set.values()].map((i) => i.context))].sort();
  const dirs = [
    ...drawn.map((c) => ({ dir: `scalable/${c}`, context: contexts[c], size: 48 })),
    ...symbolicDirs.map((c) => ({ dir: `symbolic/${c}`, context: contexts[c], size: 16 })),
  ];
  return `[Icon Theme]
Name=Alder
Comment=Alder's icons: line glyphs from the Lucide set (ISC licence) and Alder's folders, then Adwaita, Breeze and hicolor for other names and apps. Generated by tools/build-icon-theme.mjs.
Inherits=Adwaita,breeze,hicolor
Directories=${dirs.map((d) => d.dir).join(',')}
${dirs.map((d) => `
[${d.dir}]
Size=${d.size}
Context=${d.context}
Type=Scalable
MinSize=8
MaxSize=512
`).join('')}`;
}

function walk(dir) {
  if (!fs.existsSync(path.join(root, dir))) return [];
  return fs.readdirSync(path.join(root, dir), { withFileTypes: true })
    .flatMap((e) => (e.isDirectory() ? walk(`${dir}/${e.name}`) : [`${dir}/${e.name}`]));
}

function main(args) {
  if (args.includes('--self-check')) return selfCheck();
  const check = args.includes('--check');
  if (args.length && !(args.length === 1 && check)) fail(`unknown arguments: ${args.join(' ')}`);
  const set = iconSet();
  const files = new Map();
  for (const [name, { context, body }] of set) {
    const svg = symbolic(body, STROKES[name]);
    const bad = faults(svg, STROKES[name]);
    if (bad.length) fail(`${name}: ${bad.join('; ')}`);
    files.set(`${theme}/symbolic/${context}/${name}-symbolic.svg`, svg);
  }
  files.set(`${theme}/index.theme`, indexTheme(set));
  // symbolic/ is this script's alone: a file it did not write does not belong there.
  const stray = walk(`${theme}/symbolic`).filter((f) => !files.has(f));
  const differs = [...files].filter(([f, text]) => !fs.existsSync(path.join(root, f)) || read(f) !== text);
  if (check) {
    for (const [f] of differs) console.error(`differs: ${f}`);
    for (const f of stray) console.error(`not in design/icons.toml: ${f}`);
    if (differs.length || stray.length) fail('run `node tools/build-icon-theme.mjs` and commit the result');
    console.log(`${set.size} icons match design/icons.toml`);
    return;
  }
  for (const f of stray) fs.rmSync(path.join(root, f));
  for (const [f, text] of differs) {
    fs.mkdirSync(path.dirname(path.join(root, f)), { recursive: true });
    fs.writeFileSync(path.join(root, f), text);
  }
  console.log(`${set.size} icons; ${differs.length} files written, ${stray.length} removed`);
}

main(process.argv.slice(2));
