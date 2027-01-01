// The settled desk (1 January 2027): floating windows over KWin, the palette, the shortcut guide, the question after a
// display change, and the borrowed apps under Alder's theme. Used by pages 22 to 26 only. It sits on the kit, Shell and
// Terminal; functions return HTML strings, like the kit's own. Example data only. Styles: settled.css.
(function () {
  const { icon, appIcon, wallpaper } = Alder, T = Terminal;
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  // v4's flat letters: the distribution decides the dye.
  const flat = h => h.replace(/class="dmark"( style="[^"]*")>(\w)/g, (m, st, l) => `class="dmark g-${l.toLowerCase()}"${st}>${l}`);
  const floor = h => `<div class="kw">${flat(h)}</div>`;
  const desk = (mood, inner) => `<div class="desk theme-${mood === 'dusk' ? 'dark' : 'light'}" data-wallpaper="${mood}"><div class="wall">${wallpaper(mood, 1920, 1080)}</div>${inner}</div>`;
  const moodOf = dark => dark ? 'dusk' : 'dawn';
  const gm = (l, dye) => `<span class="gm" style="--gc:var(--grove-${dye})">${l}</span>`;
  const GR = { rust: ['F', 'fen'], work: ['U', 'ochre'] };
  const chip = g => `<span class="gchip">${gm(...GR[g])}${g}</span>`;

  function bar(o = {}) {
    const pill = o.env ? `<span class="tb-sep"></span><span class="amb" style="--gc:var(--grove-${GR[o.env][1]})">${gm(...GR[o.env])}${o.env}<i class="sdot"></i></span>` : '';
    return Shell.taskbar({ tasks: o.tasks, time: o.time, date: 'Thu 31 Dec', badge: o.badge, launcher: o.pick, ws: [{ name: 'Desk' }, { name: 'Build' }, { name: 'Reading', empty: 1 }] })
      .replace('</span>\n      </div>\n      <div class="tb-center">', `</span>${pill}\n      </div>\n      <div class="tb-center">`);
  }

  // ---------- borrowed windows ----------
  const box = (cls, o, body) => `<section class="tp ${cls} ${o.active ? 'active' : ''}" style="left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px">${body}</section>`;
  const wc = () => `<div class="adw-wc"><span>${icon('minus', 14, 2)}</span><span>${icon('square', 10, 2.4)}</span><span>${icon('x', 14, 2)}</span></div>`;
  const L = (s, c = '') => `<div class="l ${c}">${s || ' '}</div>`;
  const c = (k, s) => `<span class="c-${k}">${s}</span>`;
  function hl(src) {
    return esc(src).replace(/(\/\/.*$)|("[^"]*")|(#\[.*\])|\b([a-z_]+!)|\b(pub|fn|impl|match|if|else|let|mut|self|use|enum|struct|const|mod|crate|super|return|for|in)\b|\b([A-Z][A-Za-z0-9]*)\b|\b(\d+)\b/gm,
      (m, com, str, at, mac, kw, ty) => `<span class="s-${com ? 'c' : str ? 's' : at || mac ? 'm' : kw ? 'k' : ty ? 't' : 'n'}">${m}</span>`);
  }

  // strop, the editor. A full-screen program in a terminal: cells only, in Alder's Terminal.
  const CODE = `//! Which lens may write which file. Pure: no clock, no disk.
//! Spec: docs/spec/lens.md

use crate::ids::Digest;
use crate::overlay::LayerOrigin;

/// What to do with one generated file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensDecision {
    /// Write \`target\`, and keep \`complement\` to undo it.
    Apply { target: Digest, complement: Digest },
    /// The file belongs to the user. Never write it.
    RefuseInput { origin: LayerOrigin },
    NoChange,
}

/// Decides one file from where it came from and what it holds.
pub const fn classify_lens(
    origin: LayerOrigin,
    cur: Digest,
    next: Digest,
    comp: Digest,
) -> LensDecision {
    match origin {
        LayerOrigin::UserInput => LensDecision::RefuseInput { origin },
        LayerOrigin::Generated | LayerOrigin::StoreLink => {
            if cur.eq_const(next) {
                LensDecision::NoChange
            } else {
                LensDecision::Apply { target: next, complement: comp }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_input_is_never_overwritten() {
        let d = classify_lens(LayerOrigin::UserInput, ZERO, ONE, ZERO);
        assert_eq!(d, LensDecision::RefuseInput { origin: LayerOrigin::UserInput });`.split('\n');
  function strop(o) {
    const cur = 25, added = [9, 10, 11, 12, 21, 29, 41, 42];
    const rows = CODE.map((s, i) => {
      const here = i === cur, n = String(i + 1).padStart(4);
      const g = s.match(/^ */)[0].length, guides = Array.from({ length: g / 4 }, (_, k) => k ? c('l', '│') + '   ' : '    ').join('');
      const sign = here ? c('a', '▌') : added.includes(i) ? c('g', '▏') : ' ';
      return L(`${sign}${here ? c('w', n) : c('d', n)}  ${guides}${hl(s.slice(g))}${here ? '<span class="caret"></span>' : ''}`, here ? 'cur' : '');
    }).slice(0, o.lines).join('');
    return o.frame(o, 'lens.rs · strop', `<div class="tui">
      ${L(` ${c('w', 'lens.rs')}${c('p', ' •')}    ${c('d', 'overlay.rs    fs_plan.rs')}`)}${rows}
      <div class="foot-l"><span>${c('g', '<b class="b">NORMAL</b>')}   crates/gripsack-kernel/src/lens.rs   ${c('y', 'feat/lens-v2')} ${c('g', '+14')} ${c('r', '−6')}</span><span class="sp"></span><span>${c('d', 'rust-analyzer ready   26:61')}</span></div></div>`);
  }

  // seam, a diff reader.
  function seam() {
    const d = (a, b, s, k = '') => { const sg = k === 'add' ? c('g', '+') : k === 'del' ? c('r', '−') : ' '; return L(`${c('d', String(a).padStart(4) + String(b).padStart(5))} ${sg} ${hl(s)}`, k); };
    const hunk = s => L(` ${c('b', s)}`, 'bar');
    const file = (p, f, a, r) => L(` ${c('d', p)}${c('w', f)}<span class="r">${c('g', a)} ${c('r', r)}</span>`);
    const first = `${file('crates/gripsack-kernel/src/', 'lens.rs', '+14', '−6')}
        ${hunk('pub enum LensDecision')}
        ${d(8, 8, '#[derive(Clone, Copy, Debug, PartialEq, Eq)]')}
        ${d(9, 9, 'pub enum LensDecision {')}
        ${d(10, '', '    Apply { target: Digest },', 'del')}
        ${d(11, '', '    RefuseInput,', 'del')}
        ${d('', 10, '    /// Write `target`, and keep `complement` to undo it.', 'add')}
        ${d('', 11, '    Apply { target: Digest, complement: Digest },', 'add')}
        ${d('', 12, '    /// The file belongs to the user. Never write it.', 'add')}
        ${d('', 13, '    RefuseInput { origin: LayerOrigin },', 'add')}
        ${d(12, 14, '    NoChange,')}
        ${d(13, 15, '}')}
`;
    const foot = `<div class="foot-l"><span>${c('w', 'seam')}   ${c('2', 'HEAD~1   3 files')}   ${c('g', '+38')} ${c('r', '−14')}</span><span class="sp"></span><span>${c('d', 'space stage   n next   v split')}</span></div>`;
    return first + foot;
  }
  function chrome(o, tabs, url, page) {
    return box('chr', o, `<div class="chr-strip">${tabs.map(([ic, t], i) => `<div class="chr-tab ${i ? '' : 'on'}">${icon(ic, 15)}<span>${t}</span>${icon('x', 14)}</div>`).join('')}
        <span class="chr-ic" style="margin:0 0 4px 4px;width:28px;height:28px">${icon('plus', 16)}</span>
        <div class="chr-wc"><span>${icon('minus', 15, 1.7)}</span><span>${icon('square', 12, 1.7)}</span><span>${icon('x', 17, 1.5)}</span></div></div>
      <div class="chr-bar"><span class="chr-ic">${icon('arrow-left', 18)}</span><span class="chr-ic" style="opacity:.45">${icon('arrow-right', 18)}</span><span class="chr-ic">${icon('rotate-cw', 16)}</span>
        <div class="chr-omni"><span class="site">${icon('sliders-horizontal', 13)}</span><span>${url}</span><div style="flex:1"></div><span class="chr-ic" style="width:28px;height:28px">${icon('star', 16)}</span></div>
        <span class="chr-ic">${icon('puzzle', 17)}</span><span class="chr-ic"><i style="width:24px;height:24px;border-radius:var(--r-pill);background:var(--brand-2);color:var(--paper-raised);font:650 11px var(--font-ui);display:grid;place-items:center">T</i></span><span class="chr-ic">${icon('ellipsis-vertical', 17)}</span></div>
      <div class="chr-page">${page}</div>`);
  }
  const gh = (repo, title, n, st, tabs, body, checks) => `<div class="gh"><div class="gh-top">${icon('git-branch', 18)}<small>${repo[0]} /</small>${repo[1]}</div><div class="gh-b"><h1>${title} <span>#${n}</span></h1>
    <div class="gh-st"><span class="gh-open">${icon('git-branch', 15)}Open</span>${st}</div>
    <div class="gh-tabs"><span class="on">Conversation <em>3</em></span><span>Commits <em>${tabs[0]}</em></span><span>Checks <em>7</em></span><span>Files changed <em>${tabs[1]}</em></span></div>
    <div class="gh-card"><div class="h"><b>test-user</b> commented 14 minutes ago</div><div class="c">${body}</div></div>
    <div class="gh-card"><div class="gh-ck"><span class="o">${icon('check', 17, 2.6)}</span><div><b style="font-weight:600">All checks have passed</b><small>${checks}</small></div></div><div style="padding:14px 16px"><span class="gh-btn">Merge pull request</span></div></div></div></div>`;
  const prGrip = (o) => chrome(o, [['git-branch', 'Keep the complement · gripsack'], ['book-open', 'The Cargo Book'], ['globe', 'Lens notes']], 'github.com/gripsack-dev/gripsack/pull/212', gh(['gripsack-dev', 'gripsack'], 'Keep the complement when a lens writes', 212,
    '<span><b style="font-weight:600;color:var(--g-ink)">test-user</b> wants to merge 2 commits into</span><code>main</code>', [2, 3],
    `<h2>Summary</h2><p>A lens now returns what it replaced, so a write can be undone without reading the store.</p><ul><li><code>Apply</code> carries the complement</li><li><code>RefuseInput</code> says whose file it was</li></ul>`, '7 successful checks'));
  // ---------- Nautilus ----------
  const folder = gl => `<svg width="86" height="86" viewBox="0 0 64 64"><path d="M5 15a5 5 0 0 1 5-5h13.6a5 5 0 0 1 3.7 1.64l2.7 2.96A5 5 0 0 0 33.7 16.24H54a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="var(--folder-back)"/><path d="M5 25.5a5 5 0 0 1 5-5h44a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="var(--folder-front)"/><path d="M5.5 25.5A4.5 4.5 0 0 1 10 21h44a4.5 4.5 0 0 1 4.500 4.500" fill="none" stroke="var(--frost-edge)"/>${gl ? `<g transform="translate(23.5 28.5) scale(.71)" stroke="var(--ink-2)" opacity=".55" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">${ICONS[gl]}</g>` : ''}</svg>`;
  const doc = (t, col) => `<div class="docf"><i></i><i></i><i style="width:70%"></i><i></i><u style="background:var(--file-${col})">${t}</u></div>`;
  const pic = (mood, seed = 11) => `<div style="width:112px;height:72px;border-radius:5px;overflow:hidden;position:relative;box-shadow:0 0 0 1px var(--hairline),0 1px 3px var(--hairline-strong)">${wallpaper(mood, 448, 288, seed).replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ')}</div>`;
  function nautilus(o) {
    const row = (ic, t, on, tail = '') => `<div class="nau-row ${on ? 'on' : ''}">${icon(ic, 16)}<span>${t}</span>${tail}</div>`;
    const it = (p, n, on) => `<div class="nau-it ${on ? 'on' : ''}"><div class="pic">${p}</div><span>${n}</span></div>`;
    const items = [[folder(), 'apps'], [folder(), 'crates'], [folder('palette'), 'design', o.n], [folder('file-text'), 'docs'], [folder(), 'image'], [folder(), 'models'], [folder(), 'shell'], [folder(), 'tools'],
      [doc('MD', 'fen'), 'README.md'], [doc('JSON', 'copper'), 'tokens.json', 1], [doc('TXT', 'grey'), 'shell-notes.txt'], [doc('PDF', 'heather'), 'roadmap-2027.pdf'],
      [pic('dawn'), 'fen-dawn.png'], [pic('dusk'), 'fen-dusk.png'], [pic('night'), 'fen-night.png'], [doc('SVG', 'heather'), 'architecture.svg'],
      [doc('TOML', 'slate'), 'Cargo.toml'], [doc('TOML', 'slate'), 'deny.toml'], [doc('TXT', 'grey'), 'LICENSE'], [doc('MD', 'fen'), 'GOVERNANCE.md']];
    return box('adw nau', o, `<div class="nau-side"><div class="adw-hb"><span class="adw-b">${icon('search', 16)}</span><span class="ttl">Files</span><span style="flex:1"></span><span class="adw-b">${icon('menu', 16)}</span></div>
        <div style="height:6px"></div>${row('house', 'Home')}${row('clock', 'Recent')}${row('star', 'Starred')}${row('network', 'Network')}${row('trash-2', 'Trash')}<div class="nau-sep"></div>
        ${row('file-text', 'Documents')}${row('download', 'Downloads')}${row('image', 'Pictures')}${row('folder', 'Projects', 1)}<div class="nau-sep"></div>
        ${row('hard-drive', 'Backup', 0, `<span class="ej i">${icon('arrow-up-from-line', 14)}</span>`)}${row('smartphone', 'Phone', 0, `<span class="ej i">${icon('arrow-up-from-line', 14)}</span>`)}</div>
      <div class="nau-main"><div class="adw-hb" style="padding-left:8px"><span class="adw-b">${icon('chevron-left', 17)}</span><span class="adw-b" style="opacity:.4">${icon('chevron-right', 17)}</span>
          <div class="nau-path"><span>Home</span><em>/</em><span>Projects</span><em>/</em><b>alder</b><span style="flex:1"></span><span class="adw-b">${icon('ellipsis-vertical', 15)}</span></div>
          <span class="adw-b">${icon('layout-grid', 16)}${icon('chevron-down', 13, 2)}</span>${wc()}</div>
        <div class="nau-grid">${items.slice(0, o.n || 16).map(i => it(...i)).join('')}</div><div class="nau-pill">${o.n ? '“design” selected (containing 14 items)' : '“tokens.json” selected (15.0 kB)'}</div></div>`);
  }

  // GNOME Text Editor. The text is plain, so nothing here depends on its own style schemes, which a theme does not reach.
  const NOTE = `Shell notes

Palette
  Super opens it, Super again closes it.
  Tab moves along the filters. What was typed stays.
  The first result is ready, so Enter is enough.

Shortcut guide
  Super and Space, then a letter.
  Two levels, never three.
  It waits a moment, so quick hands never see it.

Displays
  A change goes back after 15 seconds unless it is kept.
  Test with the cable pulled out.

To check
  Large text at 200%
  A screen reader on the palette
  One display, then two`;
  const textEditor = o => box('adw gte', o, `<div class="adw-hb"><span class="adw-b raised gte-open">Open${icon('chevron-down', 13, 2)}</span><span class="adw-b">${icon('plus', 16)}</span><span class="gte-t"><b>shell-notes.txt</b><small>~/Projects/alder</small></span><span style="flex:1"></span><span class="adw-b">${icon('menu', 16)}</span>${wc()}</div>
      <div class="gte-b">${esc(NOTE)}</div><div class="gte-s"><span>Plain Text</span><span>Ln 5, Col 54</span></div>`);

  // GNOME System Monitor, its Processes page.
  function sysmon(o) {
    const rows = [['gnome-system-monitor', '1.9', 7204, '92.4 MB'], ['chrome', '1.6', 6012, '612.0 MB', 1], ['rust-analyzer', '1.2', 5019, '1.4 GB'], ['nautilus', '0.4', 6377, '118.3 MB'], ['gnome-text-editor', '0.2', 6420, '84.1 MB'], ['kwin_wayland', '0.2', 2104, '241.7 MB'], ['pipewire', '0.1', 2240, '21.6 MB'], ['alder-taskbar', '0.0', 2311, '64.9 MB'], ['dbus-broker', '0.0', 2098, '5.2 MB'], ['postgres', '0.0', 5904, '38.0 MB']];
    return box('adw gsm', o, `<div class="adw-hb"><span class="adw-b">${icon('search', 16)}</span><span class="gsm-v"><span class="on">${icon('list', 15)}Processes</span><span>${icon('activity', 15)}Resources</span><span>${icon('hard-drive', 15)}File Systems</span></span><span style="flex:1"></span><span class="adw-b">${icon('menu', 16)}</span>${wc()}</div>
      <div class="gsm-r h"><span>Process Name</span><span>User</span><span>% CPU${icon('chevron-down', 12, 2)}</span><span>ID</span><span>Memory</span></div>
      <div class="gsm-l">${rows.slice(0, o.n).map(([n, cpu, id, mem, on]) => `<div class="gsm-r ${on ? 'on' : ''}"><span>${icon('settings', 14)}${n}</span><span>test</span><span>${cpu}</span><span>${id}</span><span>${mem}</span></div>`).join('')}</div>
      <div class="gsm-a"><span class="adw-b">${icon('info', 16)}</span><span class="adw-b raised">End Process…</span></div>`);
  }
  // ---------- coding ----------
  const term = (o, tabs, body) => T.app(o, { tabs, body });
  function editor(o) {
    return strop({ ...o, frame: (_, t, body) => term(o, [{ g: 'rust', t: 'lens.rs · strop', on: true }, { g: 'rust', t: 'gripsack' }, { g: 'work', t: 'docs' }], body) });
  }
  function review(o) {
    const s = T.s, diff = seam();
    const tests = T.block({ g: 'rust', dir: 'gripsack', cmd: 'cargo test -p gripsack-kernel', dur: '3.6 s', out: [
      `${s('g', '   Compiling', 1)} gripsack-kernel v0.4.2`, `${s('g', '    Finished', 1)} test profile in 3.41s`, 'running 48 tests', `test result: ${s('g', 'ok')}. 48 passed; 0 failed; finished in 0.14s`] }) + T.live('rust', 'gripsack', { hollow: 1 });
    return term(o, [{ g: 'rust', t: 'gripsack', on: true, panes: 2 }], `<div class="tm-col"><div class="tui" style="flex:none;height:308px">${diff}</div><div class="tm-hsep"></div>${T.pane({ html: tests, focus: true })}</div>`);
  }
  // The editor's tile is GNOME Text Editor's: an icon theme may name it, so it has Alder's icon.
  const TASKS = focus => [{ app: 'files', n: focus === 'files' ? 1 : 0, focus: focus === 'files' }, { app: 'chrome', n: 1 }, { app: 'terminal', n: focus === 'terminal' ? 2 : 0, focus: focus === 'terminal' }, { app: 'vscode' }, { app: 'editor', n: focus === 'files' ? 1 : 0 }, { app: 'groves' }, { app: 'bazaar' }, { app: 'settings' }];
  const coding = () => floor(prGrip({ x: 1028, y: 36, w: 844, h: 640 })) + floor(review({ x: 1100, y: 404, w: 756, h: 572, active: false }) + editor({ x: 64, y: 84, w: 992, h: 868, lines: 35 }));
  const codingBar = (o = {}) => bar({ tasks: TASKS('terminal'), env: 'rust', time: '17:08', badge: 2, ...o });

  // ---------- everyday ----------
  const pr = o => chrome(o, [['git-branch', 'Show the keys · alder'], ['book-open', 'Design tokens'], ['globe', 'bootc documentation']], 'github.com/alderlinux/alder/pull/958', gh(['alderlinux', 'alder'], 'Show the keys after Super and Space', 958,
    '<span><b style="font-weight:600;color:var(--g-ink)">test-user</b> wants to merge 4 commits into</span><code>main</code>', [4, 18], `<h2>Summary</h2><p>A panel lists the desk’s commands, each with its key.</p><ul><li>Groups first, then the commands in one group</li><li>It opens above the taskbar and leaves the windows in view</li></ul>`, '7 successful checks'));
  const everyday = () => floor(pr({ x: 56, y: 40, w: 980, h: 720 })) + floor(textEditor({ x: 1216, y: 64, w: 648, h: 700 })) + floor(nautilus({ x: 620, y: 304, w: 1010, h: 676, active: true }));
  const everydayBar = (o = {}) => bar({ tasks: TASKS('files'), time: '08:14', badge: 1, ...o });

  const scene = dark => dark ? coding() : everyday(), sceneBar = (dark, o) => dark ? codingBar(o) : everydayBar(o);

  // ---------- the palette ----------
  // Rows are [icon, title, where it belongs, right-hand note, class]; the first is selected. One height for every state, so nothing jumps.
  const kb = (...a) => a.map(x => `<span class="kbd">${x}</span>`).join(''), sq = n => `<span class="ic">${icon(n, 16)}</span>`, ENTER = icon('corner-down-left', 12, 2);
  const FILTERS = [['', 'All'], ['app-window', 'Windows'], ['layout-grid', 'Apps'], ['bell', 'Notices'], ['clipboard', 'Clipboard'], ['volume-2', 'Audio'], ['panels-top-left', 'Tabs']];
  const KEYS = { all: [[[ENTER], 'Open'], [['Ctrl', 'M'], 'Bring here'], [['Ctrl', 'X'], 'Close'], [['Tab'], 'Filter']], clip: [[[ENTER], 'Paste'], [['Ctrl', 'X'], 'Remove'], [['Tab'], 'Filter']], none: [[['Tab'], 'Filter'], [['Esc'], 'Close']] };
  const t = appIcon('terminal', 30);
  const ed = appIcon('editor', 30);
  const STATES = {
    day: { q: 'notes', note: '5 results', rows: [[ed, 'shell-notes.txt', 'Desk', 'Window'], [ed, 'Text Editor', 'Write notes and plain text', 'App'], [appIcon('chrome', 30), 'Release notes · alder', 'github.com', 'Tab'], [sq('bell'), 'shell-notes.txt was saved', 'Text Editor', '2 min ago'], [sq('clipboard'), 'Notes for the next release', 'Copied text', '6 min ago']] },
    all: { q: 'gripsack', rows: [[t, 'lens.rs · strop', 'Desk', chip('rust') + 'In front'], [t, 'gripsack', 'Desk', chip('rust') + 'Window'], [t, 'gripsack on a clean machine', 'Build', chip('work') + 'Window'],
      [appIcon('chrome', 30), 'Keep the complement when a lens writes', 'github.com', 'Tab'], [sq('bell'), '48 tests passed', 'gripsack-kernel', '2 min ago'], [sq('clipboard'), 'cargo test -p gripsack-kernel', 'Copied text', '6 min ago']] },
    empty: { q: '', note: 'All apps', rows: [[sq('file-text'), 'roadmap-2027.pdf', 'Projects › alder', 'Opened today'], [sq('monitor'), 'Displays', 'Settings', 'Opened today'], [t, 'gripsack', 'Desk', chip('rust') + 'Window']] },
    windows: { f: 1, q: '', note: '5 windows', rows: [[t, 'lens.rs · strop', 'Desk', chip('rust') + 'In front'], [t, 'gripsack', 'Desk', chip('rust')], [appIcon('chrome', 30), 'Keep the complement when a lens writes', 'Desk', ''], [t, 'gripsack on a clean machine', 'Build', chip('work')], [appIcon('documents', 30), 'roadmap-2027.pdf', 'Build', 'Minimised']] },
    clip: { f: 4, q: '', keys: 'clip', note: '4 kept, 1 withheld', rows: [[sq('clipboard'), 'cargo test -p gripsack-kernel', 'Terminal', '6 min ago'], [sq('lock'), 'Not kept: marked as a password', 'Chrome', '9 min ago', 'held'], [sq('clipboard'), 'cargo clippy --workspace', 'Terminal', '22 min ago'], [sq('clipboard'), 'Notes for the next release', 'Text Editor', '1 h ago'], [sq('clipboard'), 'https://docs.fedoraproject.org', 'Chrome', 'Yesterday']] },
    none: { q: 'gripsakc', keys: 'none', note: 'No results', rows: [] } };
  function panel(state) {
    const o = STATES[state], row = ([ic, n, sub, where, cls], i) => `<div class="res ${i || state === 'empty' ? '' : 'on'} ${cls || ''}">${ic}<b>${n}</b><small style="margin-left:0">${sub}</small><span class="where">${where}</span></div>`;
    const pins = ['files', 'chrome', 'terminal', 'vscode', 'groves', 'bazaar', 'settings'];
    const body = state === 'empty' ? `<div class="sec"><span class="label">Pinned</span></div><div class="grid">${pins.map((a, i) => `<span class="app ${i ? '' : 'on'}">${appIcon(a, 40)}${Alder.APPS[a].name}</span>`).join('')}</div><div class="sec"><span class="label">Pick up where you left off</span></div>` : '';
    const none = `<div class="pk-none">${icon('search', 22)}<b>Nothing matches “${o.q}”</b><span>Try fewer letters, or another filter.</span></div>`;
    return `<div class="panel frost lpanel pick-p st-${state}">
      <div class="q">${icon('search', 20, 2)}${o.q ? `<span>${o.q}</span><span class="caret"></span>` : `<span class="caret" style="margin:0 -11px 0 0"></span><span style="color:var(--ink-3)">${o.f ? `Search ${FILTERS[o.f][1].toLowerCase()}` : 'Search the desk'}</span>`}<span style="flex:1"></span>${kb('Super')}</div>
      <div class="chips">${FILTERS.map(([ic, n], i) => `<span class="chip ${i === (o.f || 0) ? 'on' : ''}">${ic ? icon(ic, 13) : ''}${n}</span>`).join('')}</div>
      <div class="rows">${body}${o.rows.length ? o.rows.map(row).join('') : none}</div>
      <div class="foot">${KEYS[o.keys || 'all'].map(([k, n]) => `<span>${kb(...k)}${n}</span>`).join('')}<span style="margin-left:auto;color:var(--ink-3)">${o.note || '6 results'}</span></div></div>`;
  }
  const palette = dark => desk(moodOf(dark), scene(dark) + `<div class="k-scrim"></div>${panel(dark ? 'all' : 'day')}` + sceneBar(dark, { pick: 1 }));

  // ---------- sheets ----------
  const stage = (dark, h, inner) => `<div class="k-stage theme-${dark ? 'dark' : 'light'}" data-wallpaper="${moodOf(dark)}" style="height:${h}px">${inner}</div>`;
  const wall = dark => `<div class="wall">${wallpaper(moodOf(dark), 1920, 1080)}</div>`;
  const how = notes => `<div class="legend how">${notes.map(([b, x], i) => `<div><span class="dot">${i + 1}</span><span><b>${b}</b> ${x}</span></div>`).join('')}</div>`;
  const sheet = (dark, title, stamp, body) => `<div class="board theme-${dark ? 'dark' : 'light'}" style="width:1920px;height:1080px"><div style="position:absolute;left:56px;top:30px"><h1>${title}</h1></div><div class="stamp" style="top:38px">${stamp}</div>${body}</div>`;
  const at = (x, y, w, name, inner) => `<div style="position:absolute;left:${x}px;top:${y}px;width:${w}px"><div class="sect" style="margin-bottom:10px">${name}</div>${inner}</div>`;
  // Four states, each over the dimmed wallpaper.
  function paletteSheet(dark) {
    const cell = (x, y, name, st) => at(x, y, 700, name, stage(dark, 424, `${wall(dark)}<div class="k-scrim" style="bottom:0"></div><div class="pk-fit">${panel(st)}</div>`));
    return sheet(dark, 'The palette’s states', `ALDER · 23${dark ? 'd' : 'c'}<br>760 × 452 px · shown at 88%`, `
      ${cell(56, 116, 'Super, before you type', 'empty')}${cell(780, 116, 'One filter: Windows', 'windows')}${cell(56, 596, 'One filter: Clipboard, with a secret', 'clip')}${cell(780, 596, 'Nothing found', 'none')}
      ${at(1520, 116, 344, 'How it works', how([
        ['Super opens it.', 'So does the mark in the taskbar. Super again, or Escape, closes it.'],
        ['One size.', 'The panel keeps its place and height in every state, so nothing jumps while you type.'],
        ['Tab moves along the filters.', 'The chosen filter is filled. What you typed stays.'],
        ['The first row is ready.', 'Enter acts on it. The rail and the tint show which row that is.'],
        ['The footer follows the filter.', 'A window can be brought here or closed. Copied text can be pasted or removed.'],
        ['A secret is never kept.', 'A line says that something was withheld, from where and when. The text itself is not stored, and the line cannot be chosen.'],
        ['The desk is dimmed, not blurred.', 'The panel itself is frost.'],
        ['Proposals:', 'the filter names, and Ctrl M and Ctrl X.']]))}`);
  }

  // ---------- the shortcut guide ----------
  // [key, name, what is inside, group?]. A chevron marks a group; the rest act at once.
  const ROOT = [['w', 'Windows', 'Place, switch, close', 1], ['g', 'Groves', 'Open, start, stop', 1], ['s', 'System', 'Lock, sleep, displays', 1], ['1–9', 'Desktops', 'Go to one'],
    ['a', 'Apps', 'Open an app'], ['f', 'Find file', 'By name'], ['c', 'Clipboard', 'Paste something older'], ['n', 'Notices', 'Read and clear']];
  // [key, command, the direct keys]
  const WIN = [['Place', [['h', 'Left half', 'Super ←'], ['l', 'Right half', 'Super →'], ['m', 'Maximise', 'Super PgUp'], ['n', 'Minimise', 'Super PgDn']]],
      ['Go to', [['w', 'Next window', 'Alt Tab'], ['t', 'Next of this app', 'Alt `'], ['o', 'Overview', 'Super W'], ['b', 'Bring back last', '']]],
      ['This window', [[']', 'To next desktop', 'Super Ctrl Shift →'], ['[', 'To previous one', 'Super Ctrl Shift ←'], ['p', 'Keep on top', ''], ['q', 'Close', 'Alt F4']]]];
  function guide(level) {
    const k = (t, c = '') => `<span class="kbd ${c}">${t}</span>`, sep = icon('chevron-right', 13, 2);
    const head = level ? `${k('Super')}${k('Space')}${sep}${k('w', 'here')}<b>Windows</b><span class="sp"></span>${k(icon('arrow-left', 13, 2))}Back<span style="width:8px"></span>${k('Esc')}Close` : `${k('Super')}${k('Space', 'here')}<b>Press a key</b><span class="sp"></span>${k('Esc')}Close`;
    const body = level ? `<div class="gd-cols">${WIN.map(([h, ks]) => `<div><h6>${h}</h6>${ks.map(([a, t, direct]) => `<div class="gd-k">${k(a)}<span>${t}</span><em>${direct}</em></div>`).join('')}</div>`).join('')}</div>`
      : `<div class="gd-root">${ROOT.map(([a, t, sub, g]) => `<div class="gd-g">${k(a)}<div><b>${t}${g ? icon('chevron-right', 12, 2.2) : ''}</b><small>${sub}</small></div></div>`).join('')}</div>`;
    return `<div class="panel frost guide"><div class="gd-h">${head}</div>${body}</div>`;
  }
  const screen = (html, w) => `<div class="k-screen" style="width:${w}px;height:${w * .5625}px"><div class="in" style="transform:scale(${w / 1920})">${html}</div></div>`;
  // The bottom of the screen at its real size, with one state of the guide on it.
  const foot = (dark, level) => stage(dark, 278, `<div style="position:absolute;left:50%;margin-left:-960px;bottom:0;width:1920px;height:1080px">${wall(dark)}${guide(level)}<div style="position:absolute;inset:auto 0 0 0;height:52px;z-index:50">${sceneBar(dark)}</div></div>`);
  const guideSheet = dark => sheet(dark, 'The shortcut guide', `ALDER · 24${dark ? 'b' : ''}<br>840 px · 8 px above the taskbar`, `
      <div style="position:absolute;left:56px;top:116px">${screen(desk(moodOf(dark), scene(dark) + guide(1) + sceneBar(dark)), 1040)}</div>
      ${at(1152, 116, 712, 'How it works', how([
        ['Super and Space.', 'Super alone still opens the palette. Space is the key Helix and strop already teach.'],
        ['Two levels, never three.', 'A chevron marks a group. Everything else acts at once and the guide closes. Apps, Clipboard and Notices open the palette with that filter on.'],
        ['It sits above the taskbar.', 'Panels already open there. It covers the lower part of whatever is behind it, and nothing is dimmed.'],
        ['It teaches the short way.', 'If a command has keys of its own, they stand at the end of its row.'],
        ['It waits for you.', 'Keys typed quickly act at once and the guide never appears.'],
        ['Copper marks where you are.', 'Only the last key you pressed has it. Back and Close are always in the same corner.'],
        ['Proposals:', 'Super and Space, every letter, and a wait of 300 ms. The keys at the row ends are Plasma’s usual defaults, not yet checked on a running system.']]))}
      ${at(56, 732, 892, 'Super Space, at real size', foot(dark, 0))}${at(972, 732, 892, 'Then w', foot(dark, 1))}`);

  // ---------- the question after a display change ----------
  // The same dialog as in 21g, asked by the shell, so it appears whoever made the change. It names what changed.
  const keep = left => `<div class="k-scrim"></div><div class="sheet bk-dlg k-keep" style="width:480px"><div class="dh"><h2>Keep these display settings?</h2><span class="ib">${icon('x', 15, 2)}</span></div>
    <div class="db"><div class="k-chg">${icon('monitor', 17)}<b>Desk display</b><span>Scale</span><em>100%</em>${icon('arrow-right', 14, 2)}<strong>125%</strong></div>
      <div class="bk-lead" style="text-align:center">Going back in ${left} seconds</div><div class="bar" style="margin:14px 2px 6px"><b style="width:${Math.round(left / 15 * 100)}%"></b></div>
      <div class="bk-fix" style="text-align:center">If the screen is unreadable, wait: the old settings return.</div></div>
    <div class="da"><span class="note">Esc reverts.</span><span class="btn">Revert</span><span class="btn primary">Keep</span></div></div>`;
  const display = dark => desk(moodOf(dark), scene(dark) + keep(12) + sceneBar(dark));

  // ---------- what "borrowed" looks like ----------
  const borrowed = dark => sheet(dark, 'Borrowed apps', `ALDER · 26${dark ? 'b' : ''}<br>shown at 100%`, `
      ${at(56, 116, 892, 'Files is Nautilus', '')}${at(972, 116, 892, 'Text Editor is GNOME Text Editor', '')}${at(56, 640, 892, 'System Monitor is GNOME System Monitor (provisional)', '')}
      ${floor(nautilus({ x: 56, y: 148, w: 892, h: 464, active: true, n: 8 }) + textEditor({ x: 972, y: 148, w: 892, h: 464, active: true }) + sysmon({ x: 56, y: 672, w: 892, h: 372, active: true, n: 7 })).replace('class="kw"', 'class="kw flat"')}
      ${at(972, 640, 434, 'What Alder’s theme changes', `<div class="k-can">${[['Colours', 'Window, sidebar, view, text and accent, in light and dark.'], ['Type', 'Inter for the interface, JetBrains Mono for plain text.'], ['Icons', 'The app’s own tile, folders, files and symbols.'], ['Corners', 'The window’s radius.'], ['Window buttons', 'Which ones, and in what order.']].map(([a, b2]) => `<div><b>${a}</b><span>${b2}</span></div>`).join('')}</div>`)}
      ${at(1430, 640, 434, 'What it cannot change', `<div class="k-can">${[['The layout', 'Sidebars, header bars, grids and rows are the app’s.'], ['Selection', 'A tint of the accent, without Alder’s copper rail.'], ['Groves', 'No grove chips, and no git state on files.'], ['Graph and syntax colours', 'System Monitor and Text Editor choose their own.'], ['Words', 'The app’s own names and messages.']].map(([a, b2]) => `<div><b>${a}</b><span>${b2}</span></div>`).join('')}</div>`)}`);

  window.Settled = { day: () => desk('dawn', everyday() + everydayBar()), code: () => desk('dusk', coding() + codingBar()), palette, paletteSheet, guideSheet, display, borrowed };
})();
