// The desk every v3 mockup starts from, so the pictures can be compared: Chrome behind, Files in front, a Ghostty
// window that runs in the "rust" grove, and the taskbar.
(function () {
  const { desk } = Alder, { files } = AlderApps, { ghostty, chrome } = ThirdParty, { taskbar, tasks } = Shell;
  const GEOM = {
    chrome: { x: 176, y: 64, w: 880, h: 600 },
    files: { x: 120, y: 172, w: 990, h: 604 },
    ghostty: { x: 1124, y: 84, w: 544, h: 420 },
  };
  // What the Ghostty window on the desk shows: a test run inside the "rust" grove.
  const c = { g: '#8FCBA6', d: '#8A857C', b: '#74A9CC' };
  const P = `<span style="color:${c.d}">[</span><span style="color:${c.g}">rowan@rust</span> <span style="color:${c.b}">shell</span><span style="color:${c.d}">]$</span> `;
  const ok = `<span style="color:${c.g}">ok</span>`;
  const LINES = [
    `${P}cargo test -p alder-shell-model`,
    `<span style="color:${c.g};font-weight:600">   Compiling</span> alder-shell-model v0.1.0`,
    `<span style="color:${c.g};font-weight:600">    Finished</span> \`test\` profile in 3.82s`,
    `<span style="color:${c.g};font-weight:600">     Running</span> unittests src/lib.rs`,
    '',
    'running 15 tests',
    `test model::tests::focus_survives_resync ... ${ok}`,
    `test model::tests::stale_handle_after_reset ... ${ok}`,
    `test props::snapshot_equals_history ... ${ok}`,
    `<span style="color:${c.d}">  … 12 more</span>`,
    '',
    `test result: ${ok}. 15 passed; 0 failed; finished in 0.41s`,
    '',
    `${P}<span style="display:inline-block;width:8px;height:16px;background:#ECE8DF;vertical-align:-3px"></span>`,
  ];
  // Every tab of a window Groves opened is in that window's grove; that is what lets the shell label the window.
  const TABS = [['rust: ~/Projects/alder/shell', 1], ['rust: cargo watch']];
  const term = (o = {}) => ghostty({ lines: LINES, tabs: TABS, ...o });
  // windows(focus) -> the windows, with `focus` in front.
  function windows(focus = 'files') {
    const g = term({ ...GEOM.ghostty, active: focus === 'ghostty' });
    const f = files({ ...GEOM.files, active: focus === 'files' });
    const ch = chrome({ ...GEOM.chrome });
    return ch + (focus === 'ghostty' ? f + g : g + f);
  }
  // Other terminal windows, for previews and the overview.
  const Pw = (g, dir) => `<span style="color:${c.d}">[</span><span style="color:${c.g}">rowan@${g}</span> <span style="color:${c.b}">${dir}</span><span style="color:${c.d}">]$</span> `;
  const cur = `<span style="display:inline-block;width:8px;height:16px;background:#ECE8DF;vertical-align:-3px"></span>`;
  const LINES_WORK = [
    `${Pw('work', 'site')}grep ^PRETTY /etc/os-release`, 'PRETTY_NAME="Ubuntu 26.04 LTS"',
    `${Pw('work', 'site')}hugo server`, 'Watching for changes in ~/Projects/site/{content,layouts}',
    'Built in 212 ms', 'Web Server is available at http://localhost:1313/', 'Press Ctrl+C to stop', cur,
  ];
  const LINES_HOST = [
    `${Pw('alder', '~')}bootc status`,
    `<span style="color:${c.g}">●</span> <b>Booted</b>    alder:stable  <span style="color:#E0B04E">26.11.3</span>  <span style="color:${c.d}">9f3c…e21a</span>`,
    `  Staged    alder:stable  <span style="color:#E0B04E">26.12.1</span>  <span style="color:${c.d}">41d0…7bc2</span>`,
    '', `${Pw('alder', '~')}${cur}`,
  ];
  const termWork = (o = {}) => ghostty({ lines: LINES_WORK, tabs: [['work: ~/Projects/site', 1]], ...o });
  const termHost = (o = {}) => ghostty({ lines: LINES_HOST, tabs: [['alder: ~', 1]], ...o });
  // The whole desk. o.focus, o.bar (taskbar options), o.over (HTML above the windows), o.cls
  function scene(mood, o = {}) {
    const focus = o.focus || 'files';
    const dark = mood === 'dusk';
    const bar = { tasks: tasks({ [focus]: { focus: true } }), time: dark ? '20:14' : '08:14', ...(o.bar || {}) };
    return desk(mood, `${o.windows ?? windows(focus)}${o.over || ''}${taskbar(bar)}`, o.cls || '');
  }
  // bar({ focus: 'groves', run: ['ghostty', 'vscode'], n: { ghostty: 2 }, ...taskbar options }) -> the taskbar.
  // Without `only`, the default running set (Files 2, Chrome 1, Ghostty 3, VS Code 1) is kept and `run` adds to it.
  function bar(o = {}) {
    const st = {};
    if (o.only) for (const t of Shell.TASKS) st[t.app] = { n: 0 };
    for (const k of o.run || []) st[k] = { n: 1 };
    for (const [k, n] of Object.entries(o.n || {})) st[k] = { ...(st[k] || {}), n };
    if (o.focus) st[o.focus] = { ...(st[o.focus] || {}), n: (st[o.focus] && st[o.focus].n) || (Shell.TASKS.find(t => t.app === o.focus) || {}).n || 1, focus: true };
    for (const [k, v] of Object.entries(o.st || {})) st[k] = { ...(st[k] || {}), ...v };
    const { focus, run, n, only, st: _, extra, ...rest } = o;
    return taskbar({ tasks: [...tasks(st), ...(extra ? ['|', ...extra] : [])], ...rest });
  }
  window.Scenes = { bar, desk: scene, windows, GEOM, term, termWork, termHost, LINES, TABS };
})();
