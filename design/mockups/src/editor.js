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

  // ======================= the missing views and states (17h to 17p) =======================

  // ---------- 17h: the Folder view of the sidebar ----------
  // A tree of the folder the open file lives in. Quiet: one weight, copper only on the file you are in.
  // item: [depth, kind ('d' open folder, 'D' closed, 'f' file), name, { on, open, dot, ign, ic }]
  function tree(items) {
    return `<div class="ed-tree">${items.map(([d, k, name, o = {}]) => `<div class="row ${o.on ? 'on' : ''} ${o.open ? 'open' : ''} ${o.ign ? 'ign' : ''}" style="padding-left:${8 + d * 16}px">
      <span class="chev">${k === 'f' ? '' : icon(k === 'd' ? 'chevron-down' : 'chevron-right', 14, 2)}</span>${icon(o.ic || (k === 'f' ? 'file' : k === 'd' ? 'folder-open' : 'folder'), 15)}<b>${name}</b>${o.dot ? '<i class="dot"></i>' : ''}${o.tail ? `<span class="tail">${o.tail}</span>` : ''}</div>`).join('')}</div>`;
  }
  function folder() {
    const r = rust();
    const side = `${sideHead('Folder')}
      <div class="ed-root">${gchip('rust')}<b>alder</b><span class="tool sm" style="margin-left:auto">${icon('ellipsis', 16)}</span></div>
      <div class="field ed-filter">${icon('list-filter', 14)}<span>Filter files</span><span class="kbd" style="margin-left:auto">Ctrl P</span></div>
      ${tree([
        [0, 'd', 'crates'], [1, 'd', 'alder-shell-model'], [2, 'd', 'src'],
        [3, 'f', 'model.rs', { on: true, open: true, ic: 'file-code' }], [3, 'f', 'event.rs', { open: true, ic: 'file-code' }], [3, 'f', 'lib.rs', { ic: 'file-code' }],
        [2, 'f', 'Cargo.toml', { open: true, dot: true }],
        [1, 'D', 'alder-bar'], [1, 'D', 'alder-launcher'], [1, 'D', 'alder-settings'],
        [0, 'D', 'design'], [0, 'D', 'docs'],
        [0, 'D', 'target', { ign: true, tail: 'ignored' }],
        [0, 'f', 'Cargo.toml', { open: true, dot: true }], [0, 'f', 'Cargo.lock', { ic: 'lock' }], [0, 'f', 'README.md', { ic: 'file-text' }], [0, 'f', 'LICENSE'],
      ])}
      <div class="ed-side-foot"><div class="gnote">${icon('boxes', 15)}<span><span class="mono">~/Groves/rust/Projects/alder</span><br>14 folders, 212 files. Hidden files and what <span class="mono">.gitignore</span> names are dimmed, not hidden.</span></div></div>`;
    return { ...r, side };
  }

  // ---------- 17i: the main menu ----------
  function menu() {
    const mi = (ic, t, keys, o = {}) => `<div class="mi ${o.on ? 'on' : ''}">${ic ? icon(ic, 16) : '<span style="width:16px"></span>'}${t}<span class="tail">${(keys || []).map(k => `<span class="kbd">${k}</span>`).join('')}${o.sub ? icon('chevron-right', 14, 2) : ''}${o.check ? icon('check', 15, 2.2) : ''}</span></div>`;
    return `<div class="menu ed-menu">
      ${mi('plus', 'New document', ['Ctrl', 'N'])}${mi('app-window', 'New window', ['Ctrl', 'Shift', 'N'])}
      ${mi('folder-open', 'Open…', ['Ctrl', 'O'])}${mi('folder-tree', 'Open folder…', ['Ctrl', 'Shift', 'O'])}${mi('clock', 'Open recent', [], { sub: true })}
      <hr>
      ${mi('copy', 'Save as…', ['Ctrl', 'Shift', 'S'])}${mi('rotate-ccw', 'Revert to the saved file')}
      <hr>
      ${mi('hash', 'Line numbers', [], { check: true })}${mi('type', 'Wrap long lines', [], { check: true })}${mi('columns-2', 'Preview Markdown', ['Ctrl', 'Shift', 'M'], { check: true })}
      ${mi('panel-right', 'Split view', ['Ctrl', '\\'])}${mi('focus', 'Focus mode', ['F11'])}
      <hr>
      ${mi('settings', 'Preferences', ['Ctrl', ','], { on: true })}${mi('keyboard', 'Keyboard shortcuts', ['Ctrl', '?'])}${mi('info', 'About Editor')}</div>`;
  }
  function menuPage() {
    const n = note();
    return { ...n, actions: `<span class="tool on">${icon('columns-2', 17)}</span><span class="tool">${icon('search', 17)}</span><span class="tool on">${icon('menu', 17)}</span>`, overlay: menu() };
  }

  // ---------- 17j: Preferences ----------
  function prefs(o) {
    const NAV = [['editor', 'pencil', 'Editing'], ['look', 'palette', 'Fonts and colours'], ['files', 'files', 'Files'], ['keys', 'keyboard', 'Keyboard']];
    const row = (t, sub, ctl) => `<div class="ep-row"><div class="t"><b>${t}</b>${sub ? `<small>${sub}</small>` : ''}</div>${ctl}</div>`;
    const drop = h => `<span class="ep-drop">${h}${icon('chevron-down', 14, 2)}</span>`;
    const sw = on => `<span class="switch ${on ? 'on' : ''}"></span>`;
    const step = v => `<span class="ep-step"><span>${icon('minus', 14, 2)}</span><b>${v}</b><span>${icon('plus', 14, 2)}</span></span>`;
    const sample = `<div class="ep-sample"><span class="x-c">// Fonts and colours follow the desk, light or dark</span>
<span class="x-k">pub fn</span> <span class="x-f">scale</span>(card: <span class="x-t">f64</span>, thumb: <span class="x-t">f64</span>) -> <span class="x-t">f64</span> {
    card / thumb <span class="x-c">// 216 / 1728</span>
}</div>`;
    const left = `
      <div class="grp"><span class="label">Text</span><div class="list">
        ${row('Font', '', drop('JetBrains Mono'))}${row('Size', 'Ctrl + and Ctrl − change it for one window', step('13'))}${row('Line height', '', drop('Comfortable'))}${sample}
      </div></div>
      <div class="grp"><span class="label">Colours</span><div class="list">
        ${row('Syntax colours', 'Made from Alder’s palette; follows light and dark', drop('Alder'))}
        ${row('Highlight the current line', '', sw(true))}${row('Show indent guides and matching brackets', '', sw(true))}</div></div>`;
    const right = `
      <div class="grp"><span class="label">Editing</span><div class="list">
        ${row('Line numbers', '', sw(true))}${row('Wrap long lines', 'Markdown and plain text always wrap', sw(false))}
        ${row('Tab width', '', step('4'))}${row('Insert spaces instead of tabs', 'Files that already use tabs keep them', sw(true))}${row('Right margin', 'A faint line at 100 columns', sw(false))}</div></div>
      <div class="grp"><span class="label">Files</span><div class="list">
        ${row('Save as you type', 'A saved file is written a moment after you stop; nothing asks', sw(true))}
        ${row('Keep documents that have no file', 'Until you save or close them on purpose', sw(true))}
        ${row('Strip trailing spaces when saving', '', sw(false))}${row('End files with a newline', '', sw(true))}
        ${row('Open files as', 'When a file is not valid UTF-8, Editor asks', drop('UTF-8'))}</div></div>`;
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: true, cls: 'ed ed-pref' }, `<div class="split">
      <aside class="side" style="width:220px"><div style="height:40px;display:flex;align-items:center;gap:9px;padding:0 6px 0 8px;margin-bottom:4px">${appIcon('editor', 22)}<b style="font-weight:640;font-size:13.5px">Editor</b></div>
        ${NAV.map(n => `<div class="row ${n[0] === 'editor' ? 'on' : ''}">${icon(n[1], 16)}<span>${n[2]}</span></div>`).join('')}</aside>
      <div class="main"><div class="head gv-head"><h2>Editing</h2><div style="flex:1"></div><span class="tool">${icon('search', 17)}</span>
        <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>
        <div class="ep-body"><div>${left}</div><div>${right}</div></div></div></div>`);
  }

  // ---------- 17k: a read-only file of the system ----------
  function readonly() {
    const SSHD = [
      '[Unit]', 'Description=OpenSSH server daemon', 'Documentation=man:sshd(8) man:sshd_config(5)', 'After=network.target sshd-keygen.target', 'Wants=sshd-keygen.target', '',
      '[Service]', 'Type=notify', 'EnvironmentFile=-/etc/sysconfig/sshd', 'ExecStart=/usr/sbin/sshd -D $OPTIONS', 'ExecReload=/bin/kill -HUP $MAINPID', 'KillMode=process', 'Restart=on-failure', 'RestartSec=42s', '',
      '[Install]', 'WantedBy=multi-user.target',
    ];
    const tabs = [{ name: 'sshd.service', ic: 'lock', on: true }, { name: 'Lisbon in March.md' }];
    const banner = `<div class="ed-ban lock"><span class="gico">${icon('lock', 16)}</span>
      <div class="tt"><b>This file is part of Alder and can’t be changed</b><small><span class="mono">/usr</span> is read-only, and each update replaces it. To change how it behaves, put your change in <span class="mono">/etc</span>, which updates keep.</small></div>
      <div class="acts"><span class="btn sm">Save a copy…</span><span class="btn sm primary">${icon('pencil', 14)}Make an override in /etc</span></div></div>`;
    return { tabs, banner, actions: actions(),
      crumb: crumb({ host: 'System', hostIcon: 'lock', path: ['usr', 'lib', 'systemd', 'system', 'sshd.service'], meta: ['systemd unit', 'Ln 1, Col 1', 'Read-only'], save: `<span class="st">${icon('lock', 13)}Can’t be edited</span>` }),
      body: code(SSHD, { lang: 'toml', style: '' }) };
  }

  // ---------- 17l: a very large file ----------
  function large() {
    const L = (t, c) => ({ t, cls: c });
    const base = 18204320;
    const rows = [
      '2026-12-09T22:14:03.118Z INFO  alder-bar: model rebuilt, 41 windows',
      '2026-12-09T22:14:03.121Z DEBUG kwin: focus changed, id=0x4a00012',
      '2026-12-09T22:14:03.121Z DEBUG alder-bar: apply Focused { id: Some(WindowId(74)) }',
      '2026-12-09T22:14:03.402Z INFO  groves: rust cgroup sample, cpu=312ms mem=5.1G',
      '2026-12-09T22:14:03.402Z INFO  groves: work cgroup sample, cpu=3ms mem=0.8G',
      '2026-12-09T22:14:04.017Z WARN  alder-bar: stale handle after reset, id=0x4a00009',
      '2026-12-09T22:14:04.017Z DEBUG alder-bar: ignoring Closed for unknown window',
      '2026-12-09T22:14:04.230Z INFO  alder-launcher: index ready, 2,114 entries',
      '2026-12-09T22:14:05.118Z DEBUG kwin: focus changed, id=0x4a00031',
      '2026-12-09T22:14:05.118Z DEBUG alder-bar: apply Focused { id: Some(WindowId(81)) }',
      '2026-12-09T22:14:05.402Z INFO  groves: rust cgroup sample, cpu=298ms mem=5.1G',
      '2026-12-09T22:14:05.402Z INFO  groves: work cgroup sample, cpu=2ms mem=0.8G',
      '2026-12-09T22:14:06.044Z ERROR zbus: connection reset by peer, retrying in 200ms',
      '2026-12-09T22:14:06.246Z INFO  zbus: reconnected',
      '2026-12-09T22:14:06.247Z DEBUG alder-bar: resync, snapshot of 41 windows',
      '2026-12-09T22:14:06.250Z INFO  alder-bar: model rebuilt, 41 windows',
      '2026-12-09T22:14:07.118Z DEBUG kwin: focus changed, id=0x4a00012',
      '2026-12-09T22:14:07.402Z INFO  groves: rust cgroup sample, cpu=305ms mem=5.2G',
      '2026-12-09T22:14:07.402Z INFO  groves: work cgroup sample, cpu=3ms mem=0.8G',
      '2026-12-09T22:14:08.011Z DEBUG alder-bar: apply Opened { id: WindowId(82), app: "files" }',
      '2026-12-09T22:14:08.019Z DEBUG kwin: window mapped, id=0x4a00044',
      '2026-12-09T22:14:08.402Z INFO  groves: rust cgroup sample, cpu=311ms mem=5.2G',
    ].map((t, i) => ({ t, no: (base + i).toLocaleString('en-US') }));
    const code1 = code(rows, { lang: 'plain', cur: 12, noCaret: true }).replace('class="ed-code"', 'class="ed-code wide"').replace(/(ERROR|WARN)/g, '<span class="lg-$1">$1</span>');
    const banner = `<div class="ed-ban info"><span class="gico">${icon('hourglass', 16)}</span>
      <div class="tt"><b>A large file: 2.4 GB, 31 million lines</b><small>Opened for reading, straight from the disk. Syntax colours, the outline and editing are off so it stays fast; search still covers the whole file.</small></div>
      <div class="acts"><span class="btn sm">Open with…</span><span class="btn sm">Edit anyway</span></div></div>`;
    const tabs = [{ name: 'alder-shell.log', ic: 'scroll-text', on: true }, { name: 'Lisbon in March.md' }];
    const sb = `<div class="ed-sbar"><i style="top:58%"></i></div>`;
    const jump = `<div class="ed-jump"><span>${icon('arrow-down-to-line', 14)}Jump to the end</span><span class="kbd">Ctrl</span><span class="kbd">End</span></div>`;
    return { tabs, banner, actions: actions({ find: false }),
      crumb: crumb({ host: 'Home', hostIcon: 'house', path: ['.local', 'state', 'alder', 'alder-shell.log'], meta: ['Plain text', 'Ln 18,204,332', '2.4 GB'], save: `<span class="st">${icon('eye', 13)}Read only</span>` }),
      body: `${code1}${sb}${jump}` };
  }

  // ---------- 17m: a binary file ----------
  function binary() {
    const bytes = [];
    const put = (at, arr) => arr.forEach((b, i) => bytes[at + i] = b);
    const asc = s => [...s].map(c => c.charCodeAt(0));
    put(0, asc('SQLite format 3\0'));
    put(16, [0x10, 0x00, 0x01, 0x01, 0x00, 0x40, 0x20, 0x20, 0x00, 0x00, 0x00, 0x1A, 0x00, 0x00, 0x00, 0x04]);
    put(32, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 4]);
    put(48, [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    put(64, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x2E, 0x7A]);
    put(0x1000 - 16, asc('\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0'));
    const rowHex = (off) => { const r = []; for (let i = 0; i < 16; i++) r.push(bytes[off + i] ?? 0); return r; };
    const line = (off, r) => `<div class="hx ${r.some(b => b) ? '' : 'z'}"><span class="o">${off.toString(16).padStart(8, '0')}</span><span class="b">${r.map((b, i) => `<i class="${b ? '' : 'nz'} ${i === 8 ? 'gap' : ''}">${b.toString(16).padStart(2, '0')}</i>`).join('')}</span><span class="a">${r.map(b => b >= 32 && b < 127 ? esc(String.fromCharCode(b)) : '<u>·</u>').join('')}</span></div>`;
    const tail = asc('\x0d\x01\x08\x2fCREATE TABLE notes(id INTEGER PRIMARY KEY, title TEXT, body TEXT, edited INT)\0\0\0\0\0\0\0');
    const rows = [];
    for (let o = 0; o < 80; o += 16) rows.push(line(o, rowHex(o)));
    rows.push(`<div class="hx fold"><span>${icon('chevrons-up-down', 13, 2)}4,016 bytes, all zero</span></div>`);
    for (let i = 0; i < 6; i++) { const r = Array.from({ length: 16 }, (_, k) => tail[i * 16 + k] ?? 0); rows.push(line(0xFB0 + 16 * 0 + i * 16 + 0x1000 - 0xFB0, r)); }
    rows.push(line(0x1060, new Array(16).fill(0)));
    rows.push(`<div class="hx fold"><span>${icon('chevrons-up-down', 13, 2)}Up to 0x2000, 8,192 bytes in all</span></div>`);
    const tabs = [{ name: 'notes.db', ic: 'binary', on: true }, { name: 'Lisbon in March.md' }];
    const banner = `<div class="ed-ban info"><span class="gico">${icon('binary', 16)}</span>
      <div class="tt"><b>This isn’t a text file</b><small>It holds bytes that aren’t text (a SQLite database, 8 KB). Editor shows them as they are and won’t change them.</small></div>
      <div class="acts"><span class="btn sm">Open with…</span><span class="btn sm">Read as text anyway</span></div></div>`;
    return { tabs, banner, actions: actions(),
      crumb: crumb({ host: 'Home', hostIcon: 'house', path: ['Documents', 'notes.db'], meta: ['Bytes', '8,192 bytes', 'Offset 0x00000000'], save: `<span class="st">${icon('eye', 13)}Read only</span>` }),
      body: `<div class="ed-hex"><div class="hh"><span class="o">Offset</span><span class="b">${Array.from({ length: 16 }, (_, i) => `<i class="${i === 8 ? 'gap' : ''}">${i.toString(16).toUpperCase().padStart(2, '0')}</i>`).join('')}</span><span class="a">Text</span></div>${rows.join('')}</div>` };
  }

  // ---------- 17n: an encoding that is not UTF-8 ----------
  function encoding() {
    const CSV = [
      'Date;Where;What;Amount', '2026-03-13;Café São Jorge;Lunch;€ 14,20', '2026-03-13;Mercado da Ribeira;Pastéis de nata;€ 6,80', '2026-03-14;Elétrico 28;Day ticket;€ 6,80',
      '2026-03-14;Cervejaria Ramiro;Prawns, steak roll;€ 52,00', '2026-03-15;Livraria Bertrand;Postcards;€ 9,50', '2026-03-15;Pastelaria Alfama;Bica e pão com chouriço;€ 4,60', '2026-03-16;Aerobus;Airport;€ 4,00', '',
    ];
    const tabs = [{ name: 'Lisbon-expenses.csv', ic: 'table', on: true }, { name: 'Lisbon in March.md' }];
    const banner = `<div class="ed-ban warn"><span class="gico">${icon('languages', 16)}</span>
      <div class="tt"><b>This file isn’t UTF-8</b><small>Reading it as UTF-8 would damage <em>é</em>, <em>ã</em> and <em>€</em>. Editor chose Windows-1252 from the bytes. Check the text, or choose another.</small></div>
      <div class="acts"><span class="btn sm primary">Looks right</span></div></div>`;
    const cand = (name, sub, line, o = {}) => `<div class="ec ${o.on ? 'on' : ''}"><span class="rd ${o.on ? 'on' : ''}">${o.on ? icon('check', 10, 3) : ''}</span><div class="t"><b>${name}${o.guess ? '<span class="chip">Guessed</span>' : ''}</b><small>${sub}</small><code class="${o.bad ? 'bad' : ''}">${line}</code></div></div>`;
    const pop = `<div class="menu ed-enc">
      <div class="eh"><b>Read this file as</b><small>The second line of the file, in each</small></div>
      ${cand('Windows-1252', 'Western European, Microsoft', 'Café São Jorge · € 14,20', { on: true, guess: true })}
      ${cand('UTF-8', 'Unicode, the default', 'Caf<u>�</u> S<u>�</u>o Jorge · <u>�</u> 14,20', { bad: true })}
      ${cand('ISO-8859-15', 'Western European, with €', 'Café São Jorge · <u>▯</u> 14,20', { bad: true })}
      ${cand('Mac Roman', 'Western European, Apple', 'Café São Jorge · <u>Ä</u> 14,20', { bad: true })}
      <div class="mi">${icon('search', 15)}More encodings…</div><hr>
      <div class="ef"><div class="t"><b>Save as UTF-8</b><small>Convert the file when saved. Other programs that read it may expect Windows-1252.</small></div><span class="switch"></span></div></div>`;
    return { tabs, banner, actions: actions(),
      crumb: crumb({ host: 'Documents', hostIcon: 'folder', path: ['Lisbon', 'Lisbon-expenses.csv'], meta: ['CSV', 'Ln 2, Col 18', '<span class="encb on">Windows-1252' + icon('chevron-down', 12, 2) + '</span>'], save: 'saved' }),
      body: code(CSV, { lang: 'plain', cur: 1, col: 17 }), overlay: pop };
  }

  // ---------- 17o: split view ----------
  function split() {
    const A = [
      'pub struct BarModel {', '    windows: BTreeMap<WindowId, Window>,', '    focused: Option<WindowId>,', '    pinned: Vec<AppId>,', '}', '',
      'impl BarModel {', '    pub fn apply(&mut self, event: CompositorEvent) {', '        match event {', '            CompositorEvent::Opened { id, app, .. } => {',
      '                self.windows.insert(id, Window::new(app));', '            }', '            CompositorEvent::Closed { id } => {', '                self.windows.remove(&id);', '            }', '            CompositorEvent::Focused { id } => {',
      '                self.focused = id;', '            }', '        }', '    }', '}', '',
    ];
    const B = [
      '/// What KWin tells the bar, one fact at a time.', '#[derive(Debug, Clone)]', 'pub enum CompositorEvent {', '    Opened { id: WindowId, app: AppId, title: String },', '    Closed { id: WindowId },',
      '    Focused { id: Option<WindowId> },', '    Snapshot(Snapshot),', '}', '', 'pub struct Snapshot {', '    pub windows: Vec<(WindowId, Window)>,', '    pub focused: Option<WindowId>,', '}', '', 'impl Snapshot {',
      '    /// Never trust a snapshot older than the last reset.', '    pub fn is_stale(&self, reset: u64) -> bool {', '        self.epoch < reset', '    }', '}', '', '',
    ];
    const pane = (tabN, ic, path, lines, o) => `<div class="ed-pane ${o.on ? 'on' : ''}"><div class="ph">${icon(ic, 14)}<b>${tabN}</b><span>${path}</span>${o.dot ? '<i class="dot"></i>' : ''}<span class="tool sm" style="margin-left:auto">${icon('x', 14, 2)}</span></div>
      ${code(lines, { lang: 'rust', guides: true, cur: o.cur, col: o.col, noCaret: !o.on, hits: o.hits })}</div>`;
    const hits = [];
    A.forEach((l, i) => { const k = l.indexOf('focused'); if (k >= 0 && false) hits.push([i, k, k + 7]); });
    const tabs = [{ name: 'model.rs', ic: 'file-code', on: true, grove: 'rust' }, { name: 'event.rs', ic: 'file-code' }];
    const actionsS = `<span class="tool on">${icon('panel-right', 17)}</span><span class="tool">${icon('search', 17)}</span><span class="tool">${icon('menu', 17)}</span>`;
    return { tabs, actions: actionsS,
      crumb: crumb({ grove: 'rust', path: ['Projects', 'alder', 'crates', 'alder-shell-model', 'src'], meta: ['Two files side by side', 'Rust', 'Spaces: 4'], save: 'saved' }),
      body: `${pane('model.rs', 'file-code', 'Ln 17, Col 26', A, { on: true, cur: 16, col: 25 })}<div class="ed-split"></div>${pane('event.rs', 'file-code', 'Ln 6, Col 1', B, { cur: 5 })}` };
  }

  // ---------- 17p: a save that failed ----------
  function failed() {
    const n = note();
    const tabs = [{ name: 'Lisbon in March.md', on: true, dot: true, ic: 'triangle-alert' }, { name: 'Groceries.md' }, { name: 'Untitled 1', ic: 'file', dot: true }];
    const banner = `<div class="ed-ban err"><span class="gico">${icon('usb', 16)}</span>
      <div class="tt"><b>Couldn’t save Lisbon in March.md</b><small>The drive “Rowan’s stick” was removed. Your 12 unsaved lines are kept safe in Editor and nothing is lost; Editor tries again when the drive is back.</small></div>
      <div class="acts"><span class="btn sm">Save as…</span><span class="btn sm primary">Save a copy in Documents</span></div></div>`;
    return { ...n, tabs, banner, side: undefined, actions: actions({ preview: 'on' }),
      crumb: crumb({ host: 'Rowan’s stick', hostIcon: 'usb', path: ['Trips', 'Lisbon in March.md'], meta: ['Markdown', 'Ln 20, Col 25'], save: `<span class="st fail">${icon('circle-alert', 14)}Not saved</span>` }),
      body: n.body };
  }

  const GEOM = { x: 214, y: 76, w: 1300, h: 828 };
  window.Editor = { app, bare, code, crumb, outline, note, rust, palette, changed, system, find, focus, actions, tree, folder, menu, menuPage, prefs, readonly, large, binary, encoding, split, failed, GEOM };
})();
