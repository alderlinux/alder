// Terminal (dev.alderlinux.Terminal): Alder's own terminal, after 1.0. The cell grid is libghostty's (libghostty-vt
// for parsing and state, drawn by Alder's renderer); everything around it is Alder's GTK 4 + libadwaita: the window,
// tabs, splits, the new-tab menu, the command palette, search, settings and the quick terminal.
// One story across the pages: "work" (Ubuntu) is the default grove, so a new window opens there; "rust" (Fedora)
// carries the builds; the host, "Alder (system)", is a read-only image and only one quiet entry away.
(function () {
  const { icon, appIcon, win, winControls, distro, DISTROS, mark } = Alder, { gchip, GROVE } = Shell;
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  // ---------- the grid: colours from the Alder terminal themes ----------
  // A span in one of the sixteen colours: k = g (green), r, b, y, m (magenta), c (cyan), p (copper), d (dim), w (bold ink)
  const s = (k, t, b) => `<span class="c-${k}${b ? ' b' : ''}">${t}</span>`;
  // The prompt of #282: brackets and $ dim, user@grove green, the directory blue. The host says "alder".
  const P = (g, dir) => `${s('d', '[')}${s('g', `rowan@${g === 'host' ? 'alder' : g}`)} ${s('b', dir)}${s('d', ']$')} `;
  const cursor = (o = {}) => `<span class="tm-cur ${o.hollow ? 'hollow' : ''}"></span>`;
  // A link the terminal found (OSC 8, or a path or URL it recognised): underlined only under the pointer.
  const link = (t, hover) => `<span class="tm-link ${hover ? 'hover' : ''}">${t}</span>`;
  const hit = (t, cur) => `<span class="tm-hit ${cur ? 'cur' : ''}">${t}</span>`;

  // One command and its output, as shell integration (OSC 133) marks it: a bar in the gutter from the prompt to the
  // last line of output, moss when it succeeded, brick when it failed, copper while it runs. The prompt line carries
  // the time it took, only when that was over a second or the command failed; the exit status only when it failed.
  // b: { g, dir, cmd, out: [html], st: 'ok'|'err'|'run'|'none', dur, exit, hover, acts }
  function block(b) {
    const meta = b.hover && b.acts !== false ? `<span class="tm-acts">${b.acts || `<span>${icon('copy', 13)}Copy output</span><span>${icon('rotate-ccw', 13)}Run again</span><span class="ic">${icon('ellipsis', 14)}</span>`}</span>`
      : b.st === 'err' ? `<span class="tm-meta err">exit ${b.exit} · ${b.dur}</span>`
      : b.st === 'run' ? `<span class="tm-meta run">${b.dur || 'running'}</span>`
      : b.dur ? `<span class="tm-meta">${b.dur}</span>` : '';
    const lines = (b.out || []).map(l => `<div class="l">${l || ' '}</div>`).join('');
    return `<div class="tm-blk ${b.st || 'ok'} ${b.hover ? 'hover' : ''}"><div class="l pr">${P(b.g, b.dir)}${b.cmd}${meta}</div>${lines}</div>`;
  }
  // The live prompt at the bottom.
  const live = (g, dir, o = {}) => `<div class="tm-blk none"><div class="l pr">${P(g, dir)}${o.typed || ''}${cursor(o)}</div></div>`;

  // ---------- the window ----------
  // A tab: { g: grove or 'host', t: title, on, done (a background command finished), panes (n), run }
  const gcol = g => g === 'host' ? 'var(--ink-3)' : DISTROS[GROVE[g]].c[1];
  const tmark = (g, size = 16) => g === 'host' ? `<span class="tm-host-mark" style="width:${size}px;height:${size}px">${mark(size - 4, 'currentColor', 'currentColor')}</span>` : distro(GROVE[g], size);
  function tab(t) {
    const tail = t.g === 'host' ? `<span class="tlock">${icon('lock', 12, 2.2)}</span>` : t.done ? `<i class="tdone">${icon('check', 11, 3)}</i>` : t.run ? `<i class="trun"></i>` : t.panes ? `<span class="tpanes">${icon('columns-2', 13)}${t.panes}</span>` : '';
    return `<div class="tm-tab ${t.on ? 'on' : ''} ${t.g === 'host' ? 'host' : ''}" style="--gc:${gcol(t.g)}">${tmark(t.g)}<span class="tt">${t.g === 'host' ? '' : `<span class="tg">${t.g}</span>`}${t.t}</span>${tail}${t.on ? `<i class="x">${icon('x', 13, 2)}</i>` : ''}</div>`;
  }
  // o: geometry, active, dark (warm charcoal grid even on a light desk), cls; p: { tabs, body, overlay, newOpen, quiet }
  function app(o, p) {
    const head = `<div class="tm-head">
        <span class="tm-new ${p.newOpen ? 'open' : ''}"><span class="a">${icon('plus', 17, 2)}</span><span class="b">${icon('chevron-down', 14, 2)}</span></span>
        <div class="tm-tabs">${p.tabs.map(tab).join('')}</div>
        <div style="flex:1"></div>
        <span class="tool ${p.searchOn ? 'on' : ''}">${icon('search', 17)}</span><span class="tool">${icon('menu', 17)}</span>
        <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>`;
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false, cls: `tm ${o.cls || ''}` }, `${head}<div class="tm-body">${p.body}</div>${p.overlay || ''}`);
  }
  // A pane: the grid, with the gutter for command blocks and the scroll marks on the right edge.
  // o: { html, focus, dim, label: [grove, dir] (shown in splits), host, marks: [[top%, kind]], search, style, banner }
  function pane(o) {
    const marks = o.marks ? `<div class="tm-scroll"><b style="top:${o.thumb ? o.thumb[0] : 70}%;height:${o.thumb ? o.thumb[1] : 30}%"></b>${o.marks.map(([t, k]) => `<i class="${k}" style="top:${t}%"></i>`).join('')}</div>` : '';
    const label = o.label ? `<span class="tm-plabel" style="--gc:${gcol(o.label[0])}">${o.label[0] === 'host' ? `<span class="tm-host-mark" style="width:14px;height:14px">${mark(10, 'currentColor', 'currentColor')}</span>Alder (system)` : `${distro(GROVE[o.label[0]], 14)}${o.label[0]}`}<span class="faint">${o.label[1]}</span>${o.label[2] ? `<span class="kbd">${o.label[2]}</span>` : ''}</span>` : '';
    const banner = o.host ? `<div class="tm-hostbar">${icon('lock', 13, 2)}<b>Alder (system)</b><span>The read-only host image. Use it for <span class="mono">bootc</span> and updates; install tools in a grove.</span>${o.hostAct || ''}</div>` : '';
    return `<div class="tm-pane ${o.focus ? 'focus' : ''} ${o.dim ? 'dim' : ''} ${o.host ? 'host' : ''}" style="${o.style || ''}">${banner}${label}<div class="tm-grid" style="${o.gridStyle || ''}">${o.html}</div>${marks}${o.search || ''}${o.over || ''}</div>`;
  }
  // The search bar of a pane, in its top-right corner.
  const search = (q, n, of) => `<div class="tm-search">${icon('search', 15)}<span class="q">${q}<i class="caret"></i></span><span class="cnt">${n} of ${of}</span>
    <span class="tool sm">${icon('chevron-up', 15, 2)}</span><span class="tool sm">${icon('chevron-down', 15, 2)}</span><span class="sep"></span>
    <span class="opt on" title="Match case">Aa</span><span class="opt">.*</span><span class="sep"></span><span class="tool sm">${icon('x', 14, 2)}</span></div>`;

  // ---------- the new-tab menu ----------
  // Every grove with its monogram, its state and its key; the default first. The host is last and set apart.
  function newMenu(o = {}) {
    const row = (g, sub, key, x = {}) => `<div class="tm-nrow ${x.hover ? 'hover' : ''}" style="--gc:${gcol(g)}">${distro(GROVE[g], 30)}
      <div class="t"><b>${g}${x.def ? `<span class="chip">${icon('star', 10, 2.2)}Default</span>` : ''}</b><small>${sub}</small></div>
      ${x.hover ? `<span class="tm-nsplit"><span title="Split right">${icon('columns-2', 15)}</span><span title="Split down">${icon('rows-2', 15)}</span></span>` : ''}
      <span class="tail">${key.map(k => `<span class="kbd">${k}</span>`).join('')}</span></div>`;
    return `<div class="menu tm-nmenu" style="${o.style || ''}">
      <div class="field tm-nq">${icon('search', 15)}<span>Open a tab in…</span></div>
      <div class="tm-nh label">Groves</div>
      ${row('work', 'Ubuntu 26.04 · running', ['Ctrl', 'T'], { def: true })}
      ${row('rust', 'Fedora 45 · running', ['Ctrl', 'Alt', '2'], { hover: true })}
      ${row('sandbox', 'Arch Linux · stopped, starts on open', ['Ctrl', 'Alt', '3'])}
      ${row('data', 'Debian 13 · stopped, starts on open', ['Ctrl', 'Alt', '4'])}
      <div class="mi tm-nmore">${icon('plus', 15, 2)}New grove…<span class="tail faint">Opens Groves</span></div>
      <hr>
      <div class="tm-nrow host"><span class="tm-host-mark" style="width:30px;height:30px">${mark(18, 'currentColor', 'currentColor')}</span>
        <div class="t"><b>Alder (system)${icon('lock', 12, 2.2)}</b><small>The read-only host, for bootc and updates</small></div>
        <span class="tail"><span class="kbd">Ctrl</span><span class="kbd">Alt</span><span class="kbd">0</span></span></div>
    </div>`;
  }

  // ---------- the command palette ----------
  // r: [kind ('grove'|'act'|'hist'|'tab'|'set'), icon or grove, title html, sub, keys, on]
  function palette(o) {
    const lead = (k, x) => k === 'grove' || k === 'tab' ? distro(GROVE[x], 22) : `<span class="pico">${icon(x, 15)}</span>`;
    const rows = o.groups.map(([h, rs]) => `<div class="tm-ph label">${h}</div>${rs.map(([k, x, t, sub, keys, on]) => `<div class="tm-prow ${on ? 'on' : ''}">${lead(k, x)}<span class="t">${t}</span>${sub ? `<small>${sub}</small>` : ''}<span class="tail">${(keys || []).map(kk => `<span class="kbd">${kk}</span>`).join('')}${on ? `<span class="ret">${icon('corner-down-left', 13, 2)}</span>` : ''}</span></div>`).join('')}`).join('');
    return `<div class="tm-pal" style="${o.style || ''}"><div class="tm-pq">${icon('command', 17)}<span class="q">${o.q}<i class="caret"></i></span><span class="faint" style="margin-left:auto;font-size:12px">${o.count}</span></div>
      <div class="tm-pl">${rows}</div>
      <div class="tm-pf"><span><span class="kbd">↵</span>Run</span><span><span class="kbd">Alt</span><span class="kbd">↵</span>In a split</span><span><span class="kbd">Tab</span>Groves only</span><span style="margin-left:auto" class="faint">Actions, groves, tabs and the commands you ran</span></div></div>`;
  }

  // ---------- the session on the desk ----------
  const N = (t) => s('g', t, 1);                     // cargo's green, bold verbs
  const session = (o = {}) => [
    block({ g: 'work', dir: 'alder', cmd: 'git pull --rebase', dur: '1.2 s', out: [
      'Updating 9ebf4bf..062df66', 'Fast-forward',
      ` crates/alder-taskbar/src/preview.rs | 48 ${s('g', '+++++++++++++')}${s('r', '------')}`,
      ` design/v3.md                        | 15 ${s('g', '+++++++++++++++')}`,
      ' 2 files changed, 47 insertions(+), 16 deletions(-)'] }),
    block({ g: 'work', dir: 'alder', cmd: 'cargo test -p alder-taskbar', st: 'err', exit: 101, dur: '4.1 s', hover: !o.still, out: [
      `${N('   Compiling')} alder-taskbar v0.3.0 (${link('/home/rowan/Projects/alder/crates/alder-taskbar')})`,
      `${s('r', 'error[E0308]', 1)}${s('w', ': mismatched types', 1)}`,
      `   ${s('b', '-->')} ${link('crates/alder-taskbar/src/preview.rs:112:21', !o.still)}`,
      `    ${s('b', '|')}`,
      `${s('b', '112')} ${s('b', '|')}         let scale = card.width / thumb.width;`,
      `    ${s('b', '|')}                     ${s('r', '^^^^^^^^^^^^^^^^^^^^^^^^^ expected `f64`, found `i32`', 1)}`,
      '',
      `${s('r', 'error', 1)}${s('w', ': could not compile `alder-taskbar` (lib test) due to 1 previous error', 1)}`] }),
    block({ g: 'work', dir: 'alder', cmd: 'cargo test -p alder-taskbar', dur: '6.8 s', out: [
      `${N('   Compiling')} alder-taskbar v0.3.0 (/home/rowan/Projects/alder/crates/alder-taskbar)`,
      `${N('    Finished')} \`test\` profile [unoptimized + debuginfo] target(s) in 6.12s`,
      `${N('     Running')} unittests src/lib.rs`,
      `running 24 tests ${s('d', '… 21 passed')}`,
      `test preview::tests::scale_fits_card ... ${s('g', 'ok')}`,
      `test preview::tests::thumbnail_keeps_aspect ... ${s('g', 'ok')}`,
      '',
      `test result: ${s('g', 'ok')}. 24 passed; 0 failed; 0 ignored; finished in 0.18s`] }),
    block({ g: 'work', dir: 'alder', cmd: 'git commit -qam "Preview: scale thumbnails in f64" && git push', dur: '2.3 s', out: [
      `To ${link('github.com:alderlinux/alder.git')}`, `   062df66..4be1a07  ${s('g', 'preview-scale')} -> ${s('g', 'preview-scale')}`] }),
    block({ g: 'work', dir: 'alder', cmd: 'git log --oneline -4', out: [
      `${s('y', '4be1a07')} ${s('d', '(')}${s('c', 'HEAD -> ', 1)}${s('g', 'preview-scale', 1)}${s('d', ', ')}${s('r', 'origin/preview-scale', 1)}${s('d', ')')} Preview: scale thumbnails in f64`,
      `${s('y', '062df66')} ${s('d', '(')}${s('r', 'origin/main', 1)}${s('d', ')')} Draw Monitor, Alder's own system monitor (#289)`,
      `${s('y', '9ebf4bf')} Notification centre and calendar behind the clock (#177) (#280)`,
      `${s('y', '0aead24')} Default apps: Ghostty in the image; Bazaar, Chrome and VS Code preinstalled`] }),
    live('work', 'alder'),
  ].join('');
  const SESSION = session();

  // What the pointer over the error's path offers: where it will open, and the other place.
  const linkTip = (style) => `<div class="tm-tip" style="${style}">
      <div class="r on">${appIcon('editor', 18)}<span><b>Open in Editor</b><small>preview.rs, line 112, column 21</small></span><span class="tail"><span class="kbd">Ctrl</span><span class="faint" style="font-size:11.5px">click</span></span></div>
      <div class="r">${appIcon('files', 18)}<span><b>Show in Files</b></span></div>
      <div class="r">${icon('copy', 15)}<span><b>Copy path</b></span></div>
    </div>`;

  // The one-line offer under a hovered link, and the pointer itself (a hand, as GTK shows over a link).
  const linkTt = (style, what = 'Open in Editor at line 112') => `<div class="tm-tt" style="${style}">${appIcon('editor', 16)}${what}<span class="kbd">Ctrl</span><span class="faint">click · right-click for more</span></div>`;
  const hand = (style) => `<svg class="tm-ptr" style="${style}" viewBox="0 0 24 24"><path d="M9 11.5V4.8a1.6 1.6 0 0 1 3.2 0v5.4m0-.6V8.4a1.6 1.6 0 0 1 3.2 0v2m0-.4a1.6 1.6 0 0 1 3.2 0v4.6a6.4 6.4 0 0 1-6.4 6.4h-1a6.4 6.4 0 0 1-5.1-2.6l-2.6-3.6a1.6 1.6 0 0 1 2.5-2l1.9 2.1V11.5" fill="#fff" stroke="#1D2320" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"/></svg>`;
  const GEOM = { x: 214, y: 64, w: 1300, h: 852 };
  // The taskbar of these pages: Alder's Terminal pinned where Ghostty is today.
  function bar(o = {}) {
    const list = Shell.TASKS.map(t => t.app === 'ghostty' ? { app: 'terminal', n: o.n ?? 2, focus: o.focus !== false, ...(o.term || {}) } : t);
    return Shell.taskbar({ tasks: Shell.tasks(o.st || {}, list), time: o.time, activeWs: o.activeWs, ws: o.ws });
  }

  // ---------- settings ----------
  // Alder's preferences window: a sidebar of pages, two columns of boxed lists. Everything a developer sets once.
  function settings(o) {
    const NAV = [['general', 'settings', 'General'], ['keys', 'keyboard', 'Keyboard'], ['shell', 'square-terminal', 'Shell integration'], ['adv', 'sliders-horizontal', 'Advanced']];
    const row = (t, sub, ctl) => `<div class="ts-row"><div class="t"><b>${t}</b>${sub ? `<small>${sub}</small>` : ''}</div>${ctl}</div>`;
    const drop = (html, cls = '') => `<span class="ts-drop ${cls}">${html}${icon('chevron-down', 14, 2)}</span>`;
    const sw = on => `<span class="switch ${on ? 'on' : ''}"></span>`;
    const keys = (...k) => `<span class="tail">${k.map(x => `<span class="kbd">${x}</span>`).join('')}</span>`;
    // a theme card: a few lines of a session in that palette
    const pv = (bg, fg, g, b, d, r) => `<div style="background:${bg};color:${fg};height:100%;padding:8px 9px"><span style="color:${d}">[</span><span style="color:${g}">rowan@work</span> <span style="color:${b}">alder</span><span style="color:${d}">]$</span> cargo t
<span style="color:${g};font-weight:700">  Finished</span> test in 6.1s
test result: <span style="color:${g}">ok</span>. 24 passed
<span style="color:${r};font-weight:700">error</span>: 1 warning</div>`;
    const L = ['#FDFBF6', '#1D2320', '#2F6548', '#3B6E8F', '#8B9189', '#B5443A'];
    const C = ['#181715', '#EFEBE3', '#8CCBA6', '#74A9CC', '#7B766E', '#E0736A'];
    const th = (name, sub, body, on, split) => `<div class="ts-th ${on ? 'on' : ''}"><div class="pv ${split ? 'split' : ''}" style="padding:0">${body}</div><div class="cap">${on ? `<span class="radio on">${icon('check', 10, 3)}</span>` : ''}${name}<small>${sub}</small></div></div>`;
    const themes = `<div class="ts-themes">
      ${th('Match the desk', '', `<div style="position:relative;height:100%">${pv(...L)}<div style="position:absolute;inset:0;clip-path:polygon(62% 0,100% 0,100% 100%,38% 100%)">${pv(...C)}</div></div>`, true)}
      ${th('Alder Light', '', pv(...L))}
      ${th('Warm charcoal', '', pv(...C))}
      ${th('Graphite', '', pv('#1C1C1D', '#E6E6E4', '#8FCBA6', '#7FB0D3', '#767675', '#E0736A'))}
      ${th('Blue-black', '', pv('#13171D', '#E2E6EB', '#8FCBA6', '#7FB4E0', '#6E7885', '#E0736A'))}
      ${th('True dark', '', pv('#0A0A0B', '#F1EFEB', '#94D4AE', '#7DB6DC', '#6E6C68', '#EE7B70'))}
    </div>`;
    const left = `
      <div class="grp"><span class="label">New tabs and windows</span><div class="list">
        ${row('Open in', 'New windows and <span class="kbd">Ctrl</span> <span class="kbd">T</span>. The same default as in Groves.', drop(`${distro('ubuntu', 18)}work`, 'live'))}
        ${row('If that grove is stopped', '', drop('Start it'))}
        ${row('If there is no grove', 'Open Alder (system), and offer to make one in Groves', drop('Use the host'))}
        ${row('Colour each tab by its grove', 'The line under the current tab, and the split labels', sw(true))}
      </div></div>
      <div class="grp"><span class="label">Text</span><div class="list">
        ${row('Font', '', drop('JetBrains Mono'))}
        ${row('Size', 'Ctrl + and Ctrl − change it for one window', `<span class="ts-step"><span>${icon('minus', 14, 2)}</span><b>13.5</b><span>${icon('plus', 14, 2)}</span></span>`)}
        ${row('Ligatures', '', sw(true))}
        <div class="ts-font"><span style="color:var(--ink-3)">// JetBrains Mono, 13.5, ligatures on</span>
<span style="color:#9A4A1E">fn</span> <span style="color:#57448A">scale</span>(card: <span style="color:#3B6E8F">f64</span>, thumb: <span style="color:#3B6E8F">f64</span>) -> <span style="color:#3B6E8F">f64</span> { card / thumb }
<span style="color:#9A4A1E">if</span> a != b && c >= d => <span style="color:#2F6548">"0O 1lI |"</span></div>
      </div></div>
      <div class="grp"><span class="label">Cursor</span><div class="list">
        ${row('Shape', '', `<span class="ts-cursors"><span class="on"><i style="width:9px;height:17px;background:var(--ink);display:block;border-radius:1px"></i></span><span><i style="width:2px;height:17px;background:var(--ink-2);display:block"></i></span><span><i style="width:10px;height:2px;background:var(--ink-2);display:block;margin-top:14px"></i></span></span>`)}
        ${row('Blink', 'Stops after 10 seconds without typing', sw(false))}
      </div></div>`;
    const right = `
      <div class="grp"><span class="label">Colours</span><p class="sub" style="margin-top:2px">Alder’s palettes, made into terminal themes. The sixteen colours keep their meaning in each.</p>${themes}</div>
      <div class="grp"><span class="label">Commands</span><div class="list">
        ${row('Mark each command in the gutter', 'Its status, and the time it took when over a second', sw(true))}
        ${row('Tell me when a hidden command finishes', 'A notification, if it ran 10 seconds or longer', sw(true))}
      </div></div>
      <div class="grp"><div class="lh" style="display:flex;align-items:baseline;margin:0 2px 9px"><span class="label">Keys you’ll use most</span><a style="margin-left:auto;font-size:12.5px;font-weight:560;color:var(--ink-2);display:inline-flex;align-items:center;gap:2px">All shortcuts${icon('chevron-right', 13, 2)}</a></div><div class="list ts-keys">
        ${row('New tab in another grove', '', keys('Ctrl', 'Shift', 'T'))}
        ${row('Split right, split down', '', keys('Ctrl', 'Shift', 'D') + '<span class="faint" style="margin:0 2px">·</span>' + keys('Ctrl', 'Shift', 'S'))}
        ${row('Command palette', '', keys('Ctrl', 'Shift', 'P'))}
        ${row('Quick terminal', 'From anywhere', keys('F12'))}
      </div></div>`;
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: true, cls: 'tm-set' }, `
      <div class="split">
        <aside class="side" style="width:220px">
          <div style="height:40px;display:flex;align-items:center;gap:9px;padding:0 6px 0 8px;margin-bottom:4px">${appIcon('terminal', 22)}<b style="font-weight:640;font-size:13.5px">Terminal</b></div>
          ${NAV.map(n => `<div class="row ${n[0] === 'general' ? 'on' : ''}">${icon(n[1], 16)}<span>${n[2]}</span></div>`).join('')}
        </aside>
        <div class="main">
          <div class="head gv-head"><h2>General</h2><div style="flex:1"></div><span class="tool">${icon('search', 17)}</span>
            <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>
          <div class="ts-body"><div>${left}</div><div>${right}</div></div>
        </div>
      </div>`);
  }

  // ---------- quick terminal ----------
  // F12 from anywhere: a terminal that drops from the top edge of the screen, in the default grove, over every window.
  function quick(o, p) {
    return `<div class="tm-quick" style="left:${o.x}px;top:0;width:${o.w}px;height:${o.h}px">
      <div class="qhead"><div class="tm-tabs" style="margin-left:0">${p.tabs.map(tab).join('')}</div><span class="tool sm" style="margin-left:2px">${icon('plus', 16, 2)}</span>
        <div style="flex:1"></div><span class="tool sm" title="Keep it open">${icon('pin', 15)}</span><span class="tool sm">${icon('maximize-2', 15)}</span><span class="tool sm">${icon('menu', 15)}</span></div>
      <div class="tm-body"><div class="tm-pane"><div class="tm-grid">${p.body}</div></div></div>
      <div class="qfoot"><span><span class="kbd">F12</span> hides it</span><span>Stays above every window on this screen</span><span style="margin-left:auto;display:flex;align-items:center;gap:6px">New tabs open in the default grove ${gchip('work')}</span></div>
    </div>`;
  }

  // ---------- first run: no grove yet ----------
  // The window opens on the host, because there is nowhere else; a card offers to make the first grove in Groves.
  function first() {
    const d = (k, sub, on) => `<div class="d ${on ? 'on' : ''}">${distro(k, 32)}<div><b>${DISTROS[k].name} ${DISTROS[k].ver === 'rolling' ? '' : DISTROS[k].ver.replace(' LTS', '')}</b><small>${sub}</small></div>${on ? `<span class="ck">${icon('check', 10, 3)}</span>` : ''}</div>`;
    return `<div class="tm-first">${appIcon('groves', 48)}
      <h1>Make a grove to work in</h1>
      <p>New tabs open in your default grove: a container with a distribution of your choice, where <span class="mono">dnf</span>, <span class="mono">apt</span> and <span class="mono">pip</span> install whatever you need. This tab is Alder itself, a read-only image: fine for <span class="mono">bootc</span> and updates, but what you install here will not stay.</p>
      <div class="dz">${d('fedora', 'Like Alder itself', true)}${d('ubuntu', 'Long-term support')}${d('arch', 'Rolling')}</div>
      <div class="acts"><span class="btn primary">${icon('plus', 15, 2)}Make “work” in Groves</span><span class="btn quiet">Not now</span>
        <span class="faint" style="margin-left:auto;font-size:12px">It becomes your default grove</span></div>
    </div>`;
  }

  window.Terminal = { first, quick, settings, s, P, cursor, link, hit, block, live, tab, app, pane, search, newMenu, palette, SESSION, session, linkTip, linkTt, hand, GEOM, bar, tmark, gcol, esc };
})();
