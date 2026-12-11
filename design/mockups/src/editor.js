// Editor (dev.alderlinux.Editor): Alder's everyday text editor, GTK 4 + libadwaita, after 1.0. It replaces GNOME Text
// Editor and takes its taskbar pin. Not an IDE: notes, config files, quick code edits and Markdown, opened in a blink.
// VS Code, attached to a grove, stays the IDE; Editor hands a folder over to it in one click.
// One story across the pages: Rowan keeps notes in ~/Notes, works in the "rust" grove (~/Groves/rust on the host) and
// now and then touches a system file in /etc.
(function () {
  const { icon, appIcon, win, winControls } = Alder, { gchip } = Shell;
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const CH = 7.8;  // JetBrains Mono at 13 px advances 0.6 em

  // ---------- highlighters: [regex, class] in order; the first alternative that matches wins ----------
  function lex(src, rules) {
    const re = new RegExp(rules.map(r => `(${r[0]})`).join('|'), 'g');
    let out = '', last = 0, m;
    while ((m = re.exec(src))) {
      if (!m[0].length) { re.lastIndex++; continue; }
      const k = m.slice(1).findIndex(g => g !== undefined);
      out += esc(src.slice(last, m.index)) + (rules[k][1] ? `<span class="${rules[k][1]}">${esc(m[0])}</span>` : esc(m[0]));
      last = m.index + m[0].length;
    }
    return out + esc(src.slice(last));
  }
  const RUST = [
    ['\\/\\/.*$', 'x-c'], ['"(?:[^"\\\\]|\\\\.)*"', 'x-s'], ['#!?\\[[^\\]]*\\]', 'x-m'], ['\\b[a-z_][a-z0-9_]*!', 'x-m'],
    ['\\b(?:pub|fn|impl|struct|enum|mod|use|let|mut|match|if|else|for|in|return|self|crate|super|where|const|static|as|ref|move)\\b', 'x-k'],
    ['\\b(?:true|false)\\b', 'x-n'], ['\\b[A-Z][A-Za-z0-9_]*\\b', 'x-t'], ['\\b\\d[\\d_]*\\b', 'x-n'],
    ['\\b[a-z_][a-z0-9_]*(?=\\()', 'x-f'], ["'[a-z]+\\b", 'x-m'], ['[{}()\\[\\];,]|=>|::', 'x-p'],
  ];
  const TOML = [
    ['#.*$', 'x-c'], ['^\\s*\\[\\[?[^\\]]+\\]\\]?', 'x-k'], ['"(?:[^"\\\\]|\\\\.)*"', 'x-s'], ['^\\s*[A-Za-z0-9_.-]+(?=\\s*=)', 'x-t'],
    ['\\b(?:true|false)\\b', 'x-n'], ['\\b\\d[\\d.]*\\b', 'x-n'], ['[{}\\[\\],=]', 'x-p'],
  ];
  const HOSTS = [['#.*$', 'x-c'], ['^[0-9a-f.:]+(?=\\s)', 'x-n']];
  // Markdown: the markup stays, in quiet colours; the words carry the weight.
  function md(src) {
    let h;
    if ((h = src.match(/^(#{1,6} )(.*)$/))) return `<span class="x-mh">${h[1]}</span><span class="x-mht">${inline(h[2])}</span>`;
    if ((h = src.match(/^> (.*)$/))) return `<span class="x-mh">&gt; </span><span class="x-mq">${inline(h[1])}</span>`;
    if ((h = src.match(/^(\s*)([-*]|\d+\.) (\[[ x]\] )?(.*)$/))) {
      const box = h[3] ? `<span class="${h[3].includes('x') ? 'x-mx' : 'x-mo'}">${h[3]}</span>` : '';
      return `${h[1]}<span class="x-mo">${h[2]}</span> ${box}${h[3] && h[3].includes('x') ? `<span class="x-mo">${inline(h[4])}</span>` : inline(h[4])}`;
    }
    if (src.startsWith('|')) return src.replace(/\|/g, '<span class="x-mo">|</span>').replace(/(-{3,})/g, '<span class="x-mo">$1</span>');
    return inline(src);
  }
  function inline(s) {
    return lex(s, [['\\*\\*[^*]+\\*\\*', 'B'], ['`[^`]+`', 'x-mc'], ['\\[[^\\]]+\\]\\([^)]+\\)', 'L']])
      .replace(/<span class="B">\*\*(.*?)\*\*<\/span>/g, '<span class="x-mm">**</span><span class="x-mb">$1</span><span class="x-mm">**</span>')
      .replace(/<span class="L">\[(.*?)\]\((.*?)\)<\/span>/g, '<span class="x-mm">[</span><span class="x-ml">$1</span><span class="x-mm">](</span><span class="x-mu">$2</span><span class="x-mm">)</span>');
  }
  const LANG = { rust: s => lex(s, RUST), toml: s => lex(s, TOML), hosts: s => lex(s, HOSTS), md, plain: esc };

  // ---------- the text view ----------
  // code(lines, o): lines are strings or { t, cls, w: [from, to] (a word to mark) }.
  // o: lang, start (first line number), cur (index of the caret's line), col (caret column), guides (indent guides),
  //    sel: [line, from, to], hits: [[line, from, to, now]], marks: { index: 'add' | 'mod' }, bracket: [[line, col]...]
  function code(lines, o = {}) {
    const hl = LANG[o.lang || 'plain'];
    const at = c => `left:${(c * CH).toFixed(1)}px`;
    return `<div class="ed-code" style="${o.style || ''}">${lines.map((l, i) => {
      const L = typeof l === 'string' ? { t: l } : l;
      if (L.fold) return `<div class="ln fold"><span class="no"></span><span class="tx">${icon('chevrons-up-down', 13, 2)}${L.fold}</span></div>`;
      if (typeof L.w === 'string') { const k = L.t.indexOf(L.w); L.w = [k, k + L.w.length]; }
      const lead = o.guides ? (L.t.match(/^ */)[0].length / 4) | 0 : 0;
      let body = L.t.slice(lead * 4);
      body = L.w ? hl(body.slice(0, L.w[0] - lead * 4)) + `<span class="w">${hl(body.slice(L.w[0] - lead * 4, L.w[1] - lead * 4))}</span>` + hl(body.slice(L.w[1] - lead * 4)) : hl(body);
      const guides = Array.from({ length: lead }, (_, g) => `<i class="ig ${o.guideOn && o.guideOn[0] <= i && i <= o.guideOn[1] && g === o.guideOn[2] ? 'on' : ''}"></i>`).join('');
      const over = [
        ...(o.sel && o.sel[0] === i ? [`<i class="sel" style="${at(o.sel[1])};width:${((o.sel[2] - o.sel[1]) * CH).toFixed(1)}px"></i>`] : []),
        ...(o.hits || []).filter(h => h[0] === i).map(h => `<i class="hit ${h[3] ? 'now' : ''}" style="${at(h[1])};width:${((h[2] - h[1]) * CH).toFixed(1)}px"></i>`),
        ...(o.bracket || []).filter(b => b[0] === i).map(b => `<i class="hit br" style="${at(b[1])};width:${CH}px;background:none"></i>`),
        ...(o.cur === i && o.col !== undefined && !o.noCaret ? [`<i class="caret" style="left:${(o.col * CH - 1).toFixed(1)}px"></i>`] : []),
      ].join('');
      const n = L.no === undefined ? (o.start || 1) + i : L.no;
      return `<div class="ln ${o.cur === i ? 'cur' : ''} ${(o.marks || {})[i] || ''} ${L.cls || ''}"><span class="no">${n}</span><span class="tx">${over}${guides}${body}</span></div>`;
    }).join('')}</div>`;
  }

  // ---------- the window ----------
  // o: geometry, active; p: { side, tabs, actions, crumb, banner, body, overlay, noSideToggle }
  // A tab: { name, ic, on, dot (unsaved), grove, admin }
  const tab = t => `<div class="ed-tab ${t.on ? 'on' : ''}">${t.admin ? `<span class="admin">${icon('shield', 15)}</span>` : icon(t.ic || 'file-text', 15)}<span>${t.name}</span>${t.grove ? gchip(t.grove) : ''}${t.dot ? '<i class="dot"></i>' : t.on ? `<i class="x">${icon('x', 13, 2)}</i>` : ''}</div>`;
  function app(o, p) {
    const head = `<div class="head ed-top" style="padding:0 8px 0 ${p.side ? 10 : 8}px;gap:6px">
      ${p.side ? '' : `<span class="tool">${icon('panel-left', 17)}</span>`}
      <div class="ed-tabs">${(p.tabs || []).map(tab).join('')}<span class="tool" style="width:30px;height:30px">${icon('plus', 16, 2)}</span></div>
      ${p.actions ?? actions()}
      <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>`;
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false, cls: 'ed' }, `
      <div class="split">
        ${p.side ? `<aside class="side">${p.side}</aside>` : ''}
        <div class="main">${head}${p.banner || ''}${p.crumb || ''}<div class="ed-body">${p.body}</div></div>
      </div>${p.overlay || ''}`);
  }
  // The header's own actions: the Markdown preview toggle when it applies, search, the main menu.
  const actions = (o = {}) => `${o.preview ? `<span class="tool ${o.preview === 'on' ? 'on' : ''}">${icon('columns-2', 17)}</span>` : ''}<span class="tool ${o.find ? 'on' : ''}">${icon('search', 17)}</span><span class="tool">${icon('menu', 17)}</span>`;

  // The sidebar's header: what the sidebar shows, and the button that hides it.
  const sideHead = (on = 'Outline') => `<div class="ed-shead"><span class="tool on">${icon('panel-left', 17)}</span><span class="seg">${['Outline', 'Folder'].map(s => `<span class="${s === on ? 'on' : ''}">${s}</span>`).join('')}</span></div>`;
  // crumb({ grove, host, path: [...], meta: [...], save: 'saved' | 'mod' | html, extra })
  function crumb(c) {
    const where = c.grove ? gchip(c.grove) : c.host ? `<span class="gchip host">${icon(c.hostIcon || 'house', 12)}${c.host}</span>` : '';
    const p = c.path.map((s, i) => i === c.path.length - 1 ? `<b>${s}</b>` : `<span>${s}</span>`).join('<em>/</em>');
    const st = c.save === 'saved' ? `<span class="st">${icon('check', 14, 2.2)}Saved</span>` : c.save === 'mod' ? `<span class="st mod">${icon('pencil', 13)}Edited · kept safe</span>` : (c.save || '');
    return `<div class="ed-crumb">${where}<span class="p">${p}</span><span class="meta">${(c.meta || []).map(m => `<span>${m}</span>`).join('')}${st}${c.extra || ''}</span></div>`;
  }

  // ---------- 17: a Markdown note with its preview ----------
  const NOTE = [
    '# Lisbon in March',
    '',
    'A long weekend, **13–16 March**. Flights are booked;',
    'the rest is loose.',
    '',
    '## Getting there',
    '- Out Fri 13, 07:40 → 10:05, seats 14A and 14B',
    '- Back Mon 16, 18:20 → 22:45',
    '- The red Aerobus to Rossio, about 25 min',
    '',
    '## Where we stay',
    'A flat in Alfama: three flights of stairs, a terrace',
    'over the river. Check-in from 15:00; the door code',
    'comes by text the day before.',
    '[The listing](https://example.org/alfama)',
    '',
    '## Days',
    '- [x] Tram 28 early, before the queues',
    '- [x] Ask Inês about the fado place in Mouraria',
    '- [ ] Sintra on Saturday, train from Rossio',
    '- [ ] Feira da Ladra on Sunday morning',
    '',
    '## Food to try',
    '| Where             | What                 | Price |',
    '|-------------------|----------------------|-------|',
    '| Manteigaria       | `pastéis de nata`    | €1.40 |',
    '| Cervejaria Ramiro | prawns, a steak roll | €€    |',
    '| A Provinciana     | the lunch of the day | €12   |',
    '',
    '> Pack a jacket: evenings by the river are cold.',
    '',
  ];
  function outline(items, o = {}) {
    return `<div class="ed-side-h"><span class="label">${o.title || 'Outline'}</span><small>${o.count || ''}</small></div><div class="ed-ol">${items.map(it => {
      const [kind, name, depth, cls, tail] = it;
      const k = typeof kind === 'string' && kind.startsWith('h') ? `<span class="ed-hl">${'#'.repeat(+kind[1])}</span>` : `<span class="ed-kind" style="--k:var(--syntax-${{ kw: 'keyword', ty: 'type', ma: 'macro' }[kind[1]]})">${kind[0]}</span>`;
      return `<div class="row ${cls || ''} ${kind === 'h1' ? 'h1' : ''}" style="padding-left:${10 + depth * 16}px">${k}<b>${name}</b>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
    }).join('')}</div>`;
  }
  function note(o = {}) {
    const side = `${sideHead()}${outline([['h1', 'Lisbon in March', 0], ['h2', 'Getting there', 1], ['h2', 'Where we stay', 1], ['h2', 'Days', 1, 'on'], ['h2', 'Food to try', 1]], { count: '5 headings' })}
      <div class="ed-side-foot"><b>152 words</b> · 1 min read<br>Saved as you type</div>`;
    const tabs = [{ name: 'Lisbon in March.md', on: true }, { name: 'Groceries.md' }, { name: 'Untitled 1', ic: 'file', dot: true }];
    const ed = code(NOTE, { lang: 'md', cur: 19, col: 24 });
    const pv = `<div class="ed-pv"><div class="wrap">
      <h1>Lisbon in March</h1>
      <p class="lede">A long weekend, <b>13–16 March</b>. Flights are booked; the rest is loose.</p>
      <h2>Getting there</h2>
      <ul><li>Out Fri 13, 07:40 → 10:05, seats 14A and 14B</li><li>Back Mon 16, 18:20 → 22:45</li><li>The red Aerobus to Rossio, about 25 min</li></ul>
      <h2>Where we stay</h2>
      <p style="margin-top:0">A flat in Alfama: three flights of stairs, a terrace over the river. Check-in from 15:00; the door code comes by text the day before. <a>The listing</a></p>
      <h2 class="on">Days</h2>
      <ul class="tasks">
        <li class="done"><i>${icon('check', 12, 3)}</i><span>Tram 28 early, before the queues</span></li>
        <li class="done"><i>${icon('check', 12, 3)}</i><span>Ask Inês about the fado place in Mouraria</span></li>
        <li><i></i>Sintra on Saturday, train from Rossio</li>
        <li><i></i>Feira da Ladra on Sunday morning</li></ul>
      <h2>Food to try</h2>
      <table><tr><th>Where</th><th>What</th><th>Price</th></tr>
        <tr><td>Manteigaria</td><td><code>pastéis de nata</code></td><td>€1.40</td></tr>
        <tr><td>Cervejaria Ramiro</td><td>prawns, a steak roll</td><td>€€</td></tr>
        <tr><td>A Provinciana</td><td>the lunch of the day</td><td>€12</td></tr></table>
      <blockquote>Pack a jacket: evenings by the river are cold.</blockquote>
    </div></div>`;
    return { side, tabs, actions: actions({ preview: 'on' }),
      crumb: crumb({ host: 'Notes', hostIcon: 'notebook-pen', path: ['Lisbon in March.md'], meta: ['Markdown', 'Ln 20, Col 25'], save: 'saved' }),
      body: `${ed}<div class="ed-split"></div>${pv}` };
  }

  // ---------- 17b: Rust inside the rust grove ----------
  const MODEL = [
    'use crate::event::{CompositorEvent, Snapshot};',
    'use std::collections::BTreeMap;',
    '',
    '/// What the taskbar shows, rebuilt from events alone.',
    '#[derive(Debug, Clone, PartialEq, Eq)]',
    'pub struct BarModel {',
    '    windows: BTreeMap<WindowId, Window>,',
    '    focused: Option<WindowId>,',
    '    pinned: Vec<AppId>,',
    '}',
    '',
    'impl BarModel {',
    '    /// Applies one compositor event. Handles the model has never seen are',
    '    /// ignored, so a stale event after a reset cannot corrupt the bar.',
    '    pub fn apply(&mut self, event: CompositorEvent) {',
    '        match event {',
    '            CompositorEvent::Opened { id, app, title, workspace } => {',
    '                self.windows.insert(id, Window { app, title, workspace });',
    '            }',
    '            CompositorEvent::Closed { id } => {',
    '                self.windows.remove(&id);',
    '                if self.focused == Some(id) {',
    '                    self.focused = None;',
    '                }',
    '            }',
    '            CompositorEvent::Focused { id } => {',
    '                self.focused = id.filter(|id| self.windows.contains_key(id));',
    '            }',
    '            CompositorEvent::Snapshot(snapshot) => {',
    '                *self = Self::from_snapshot(snapshot, &self.pinned);',
    '            }',
    '        }',
  ];
  function rust(o = {}) {
    const R = (k) => ({ struct: ['struct', 'ty'], impl: ['impl', 'kw'], fn: ['fn', 'kw'], enum: ['enum', 'ty'], mod: ['mod', 'kw'], test: ['test', 'ma'] })[k];
    const side = `${sideHead()}${outline([
      [R('struct'), 'BarModel', 0, '', '6'], [R('impl'), 'BarModel', 0, '', '12'], [R('fn'), 'apply', 1, 'on', '15'], [R('fn'), 'from_snapshot', 1, '', '36'],
      [R('fn'), 'visible', 1, '', '52'], [R('fn'), 'group_by_app', 1, '', '67'], [R('enum'), 'Slot', 0, '', '88'], [R('mod'), 'tests', 0, '', '104'],
      [R('test'), 'focus_survives_resync', 1, 'dim', '109'], [R('test'), 'stale_handle_after_reset', 1, 'dim', '121']], { count: 'model.rs' })}
      <div class="ed-side-foot"><div class="gnote">${icon('boxes', 15)}<span>In the <b>rust</b> grove. Saved straight to <span class="mono">~/Groves/rust</span>; the grove sees each save at once.</span></div></div>`;
    const tabs = [{ name: 'model.rs', ic: 'file-code', on: true }, { name: 'event.rs', ic: 'file-code' }, { name: 'Cargo.toml', ic: 'file', dot: true }];
    const vs = `<span class="btn sm">${appIcon('vscode', 16)}Open folder in VS Code</span>`;
    return { side, tabs, actions: actions(),
      crumb: crumb({ grove: 'rust', path: ['Projects', 'alder', 'crates', 'alder-shell-model', 'src', 'model.rs'], meta: ['Rust', 'Ln 27, Col 77', 'Spaces: 4'], save: 'saved', extra: vs }),
      body: code(MODEL, { lang: 'rust', guides: true, start: 1, cur: 26, col: 76, bracket: [[26, 40], [26, 75]], guideOn: [15, 31, 1] }) };
  }

  // ---------- 17c: quick open, over the note ----------
  function palette(o = {}) {
    const hi = (s, q) => s.replace(new RegExp(`(${q})`, 'i'), '<u>$1</u>');
    const res = (ic, name, sub, r, on) => `<div class="pr ${on ? 'on' : ''}"><span class="fi">${icon(ic, 15)}</span><span class="tt"><b>${hi(name, 'cargo')}</b><small>${sub}</small></span><span class="r">${r || ''}</span></div>`;
    const sec = (l, s) => `<div class="sec"><span class="label">${l}</span>${s ? `<small>${s}</small>` : ''}</div>`;
    return `<div class="ed-pal">
      <div class="q">${icon('search', 19)}<span>cargo</span><i class="caret" style="display:block;width:2px;background:var(--accent);border-radius:1px"></i>
        <span class="scope"><span><span class="kbd">@</span>symbols</span><span><span class="kbd">:</span>line</span><span><span class="kbd">&gt;</span>commands</span></span></div>
      ${sec('Files in groves', 'rust and work are running')}
      ${res('file', 'Cargo.toml', 'Projects/alder', `${gchip('rust')}<span class="kbd">↵</span>`, true)}
      ${res('file', 'Cargo.toml', 'Projects/alder/crates/alder-shell-model', gchip('rust'))}
      ${res('file', 'config.toml', '.cargo · the grove’s own Cargo settings', gchip('rust'))}
      ${res('file', 'Cargo.lock', 'Projects/alder', gchip('rust'))}
      ${sec('Recent', '')}
      ${res('file-text', 'cargo-cheatsheet.md', '~/Notes · opened yesterday', '<span>Notes</span>')}
      ${sec('Commands', '')}
      <div class="pr"><span class="fi">${icon('folder-open', 15)}</span><span class="tt"><b>Open a folder from a grove…</b></span><span class="r"><span class="kbd">Ctrl</span><span class="kbd">⇧</span><span class="kbd">O</span></span></div>
      <div class="foot"><span><span class="kbd">↑</span><span class="kbd">↓</span>move</span><span><span class="kbd">↵</span>open</span><span><span class="kbd">Ctrl</span><span class="kbd">↵</span>open beside</span><span style="margin-left:auto">File names in your home and in running groves</span></div>
    </div>`;
  }

  // ---------- 17d: changed on disk while edited ----------
  // The base is the text Editor last loaded or saved; it compares mine and the disk's against it, as git would.
  function changed(o = {}) {
    const tabs = [{ name: 'Cargo.toml', ic: 'file', on: true, dot: true }, { name: 'model.rs', ic: 'file-code' }, { name: 'README.md' }];
    const banner = `<div class="ed-ban info"><span class="gico">${icon('refresh-ccw', 16)}</span>
      <div class="tt"><b>Cargo.toml changed on disk while you were editing it</b><small><span class="mono">git pull</span> in the rust grove changed 2 lines, 40 seconds ago. Your 3 unsaved lines are elsewhere: nothing overlaps.</small></div>
      <div class="acts"><span class="btn sm">Use the disk’s version</span><span class="btn sm primary">Keep both</span></div></div>`;
    const TOP = [
      { t: '[workspace]', no: 1 }, { t: 'members = ["crates/*"]', no: 2 }, { t: 'resolver = "3"', no: 3 }, { t: '', no: 4 },
      { t: '[workspace.package]', no: 5 }, { t: 'edition = "2024"', no: 6 }, { t: 'rust-version = "1.98"', no: 7 }, { t: 'license = "MIT OR Apache-2.0"', no: 8 },
      { fold: '12 lines the same' },
    ];
    const DISK = [...TOP,
      { t: '[workspace.dependencies]', no: 21 },
      { t: 'gtk4 = { version = "0.11", features = ["v4_18"] }', no: 22, cls: 'd-add', w: '0.11' },
      { t: 'relm4 = "0.10"', no: 23, cls: 'd-add', w: '0.10' },
      { t: 'zbus = { version = "5", default-features = false }', no: 24 },
      { t: '', no: '', cls: 'd-gap' },
      { t: '', no: '', cls: 'd-gap' },
      { t: 'serde = { version = "1", features = ["derive"] }', no: 25 },
      { t: '', no: 26 },
      { fold: '12 lines the same' },
      { t: '[profile.release]', no: 39 },
      { t: 'lto = "thin"', no: 40 },
      { t: '', no: '', cls: 'd-gap' },
      { t: 'strip = true', no: 41 },
      { t: '', no: 42 },
      { t: '[workspace.lints.rust]', no: 43 },
      { t: 'unsafe_code = "forbid"', no: 44 },
    ];
    const MINE = [...TOP,
      { t: '[workspace.dependencies]', no: 21 },
      { t: 'gtk4 = { version = "0.10", features = ["v4_18"] }', no: 22 },
      { t: 'relm4 = "0.9"', no: 23 },
      { t: 'zbus = { version = "5", default-features = false }', no: 24 },
      { t: 'sourceview5 = "0.10"', no: 25, cls: 'd-mine' },
      { t: 'pulldown-cmark = "0.13"', no: 26, cls: 'd-mine' },
      { t: 'serde = { version = "1", features = ["derive"] }', no: 27 },
      { t: '', no: 28 },
      { fold: '12 lines the same' },
      { t: '[profile.release]', no: 41 },
      { t: 'lto = "thin"', no: 42 },
      { t: 'codegen-units = 1', no: 43, cls: 'd-mine' },
      { t: 'strip = true', no: 44 },
      { t: '', no: 45 },
      { t: '[workspace.lints.rust]', no: 46 },
      { t: 'unsafe_code = "forbid"', no: 47 },
    ];
    const col = (sw, title, sub, lines) => `<div class="col"><div class="ch"><i class="sw" style="background:${sw}"></i><b>${title}</b><small>${sub}</small></div>${code(lines, { lang: 'toml' })}</div>`;
    const body = `<div style="flex:1;min-width:0;display:flex;flex-direction:column">
      <div class="ed-cmp">${col('var(--ed-add)', 'On disk', 'changed by git pull, 40 s ago', DISK)}<i class="rule"></i>${col('var(--syntax-type)', 'Yours', '3 lines not saved yet', MINE)}</div>
      <div class="ed-cmp-foot"><div class="sum"><span><i style="background:var(--ed-add)"></i>2 lines from the disk</span><span><i style="background:var(--syntax-type)"></i>3 lines of yours</span><span>${icon('circle-check', 15)}No conflicts</span></div>
        <div style="flex:1"></div><span class="faint" style="font-size:12px;margin-right:4px">Keep both saves the file with all five</span></div></div>`;
    return { tabs, banner, actions: actions(),
      crumb: crumb({ grove: 'rust', path: ['Projects', 'alder', 'Cargo.toml'], meta: ['Comparing with the disk'], save: '' }), body };
  }

  // ---------- 17e: a system file ----------
  const HOSTS_TXT = [
    '# /etc/hosts: names this computer knows without asking DNS.',
    '# One line each: an address, then the names for it.',
    '',
    '127.0.0.1   localhost localhost.localdomain',
    '::1         localhost localhost.localdomain',
    '',
    '# The printer and the NAS on the home network',
    '192.168.1.20  printer.home',
    '192.168.1.40  nas.home',
    '',
  ];
  function system(o = {}) {
    const tabs = [{ name: 'hosts', admin: true, on: true, dot: true }, { name: 'Lisbon in March.md' }];
    const banner = `<div class="ed-ban warn"><span class="gico">${icon('shield', 16)}</span>
      <div class="tt"><b>Editing a system file as administrator</b><small>Changes to <span class="mono">/etc</span> stay through Alder updates. Saving asks for your password.</small></div>
      <div class="acts"><span class="btn sm">Stop editing</span></div></div>`;
    const lines = [...HOSTS_TXT, '192.168.1.41  backup.home'];
    const body = code(lines, { lang: 'hosts', cur: 10, col: 25, marks: { 10: 'add' } });
    const dlg = `<div class="sheet-scrim"></div><div class="sheet ed-alert">
      <div class="ic">${icon('shield', 24)}</div>
      <h2>Save /etc/hosts as administrator?</h2>
      <p>The file belongs to the system. Editor writes it as root after you confirm with your password, and nothing else.</p>
      <div class="diff"><div class="dh">${icon('file', 13)}hosts<small>1 line added</small></div><div class="l add">+ 192.168.1.41  backup.home</div></div>
      <div class="facts">
        <div>${icon('history', 15)}<span>The version you opened stays in this file’s history in Editor, so you can go back to it.</span></div>
        <div>${icon('refresh-cw', 15)}<span>Changes in <span class="mono">/etc</span> are merged into each Alder update, not lost.</span></div></div>
      <div class="acts"><span class="btn">Cancel</span><span class="btn primary">Save as administrator…</span></div></div>`;
    return { tabs, banner, actions: actions(),
      crumb: crumb({ host: 'System', hostIcon: 'lock', path: ['etc', 'hosts'], meta: ['Plain text', 'Ln 11, Col 26', 'Owner: root'], save: `<span class="st mod">${icon('pencil', 13)}1 line not saved</span>` }),
      body, overlay: dlg };
  }

  // ---------- 17f: find and replace, in the grove's Rust file ----------
  function find(o = {}) {
    const r = rust();
    const lines = MODEL;
    // "focused" on lines 8, 22, 23, 27: four matches; the third is current.
    const q = 'focused', hits = [];
    lines.forEach((l, i) => { let k = -1; while ((k = l.indexOf(q, k + 1)) >= 0) hits.push([i, k, k + q.length, false]); });
    hits[2][3] = true;
    const bar = `<div class="ed-find">
      <div class="r"><div class="field live">${icon('search', 15)}<span>focused</span><i class="caret" style="display:block"></i><span class="cnt">3 of 4</span><span class="opt on">Aa</span><span class="opt">.*</span><span class="opt">ab</span></div>
        <span class="tool">${icon('chevron-up', 17, 2)}</span><span class="tool">${icon('chevron-down', 17, 2)}</span><span class="tool">${icon('x', 16, 2)}</span></div>
      <div class="r"><div class="field" style="color:var(--ink)">${icon('pen-line', 15)}<span>active</span></div><span class="btn sm">Replace</span><span class="btn sm">All 4</span></div></div>`;
    return { ...r, actions: actions({ find: true }),
      crumb: crumb({ grove: 'rust', path: ['Projects', 'alder', 'crates', 'alder-shell-model', 'src', 'model.rs'], meta: ['Rust', 'Ln 23, Col 26', 'Spaces: 4'], save: 'saved' }),
      body: code(lines, { lang: 'rust', guides: true, start: 1, cur: 22, col: 32, noCaret: true, hits }) + bar };
  }

  // ---------- 17g: focus mode ----------
  function focus(o = {}) {
    const body = `<div class="ed-focus"><div class="hud"><span class="tool on">${icon('focus', 17)}</span></div>
      <div class="page">
        <h1><span class="hm">#</span>A slower kind of week</h1>
        <p class="fade">The plan was simple: no laptop after seven, a walk before work, and one evening a week with nothing in it at all. It held for three days, which is three more than last time.</p>
        <h2><span class="hm">##</span>What worked</h2>
        <p class="fade">Leaving the phone in the hall. The first night it felt like forgetting something; by Thursday it was the best part of the evening.</p>
        <p>Reading on paper again. I finished <span class="x-mm">*</span><i>The Remains of the Day</i><span class="x-mm">*</span> in four sittings and kept thinking about Stevens on the long walk to the bakery, about how much of a life can go into doing one thing well<i class="caret"></i></p>
        <p class="fade">The walk itself, mostly. Twenty minutes is enough to arrive at work as a person rather than a list.</p>
        <h2 class="fade"><span class="hm">##</span>What didn’t</h2>
        <p class="fade">The empty evening. By eight on Wednesday I had filled it with the dishes, two emails and a podcast about doing less.</p>
      </div>
      <div class="count"><span class="pillc"><b>186 words</b><em>·</em>Saved<em>·</em><span class="kbd">Esc</span> leaves focus</span></div></div>`;
    return { tabs: null, body };
  }
  // Focus mode has no header at all: only the window's own controls, faint, and the page.
  function bare(o, p) {
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: true, cls: 'ed' }, `<div class="main" style="position:relative">
      <div style="position:absolute;right:8px;top:12px;z-index:3;opacity:.55">${winControls()}</div>${p.body}</div>`);
  }

  const GEOM = { x: 214, y: 76, w: 1300, h: 828 };
  window.Editor = { app, bare, code, crumb, outline, note, rust, palette, changed, system, find, focus, actions, GEOM };
})();
