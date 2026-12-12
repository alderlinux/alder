// The desk every v3 mockup starts from, so the pictures can be compared: Chrome behind, Files in front, a Terminal
// window that runs in the "rust" grove, and the taskbar.
(function () {
  const { desk } = Alder, { chrome } = ThirdParty, { taskbar, tasks } = Shell;
  const GEOM = {
    chrome: { x: 176, y: 64, w: 880, h: 600 },
    files: { x: 120, y: 172, w: 990, h: 604 },
    terminal: { x: 1124, y: 84, w: 544, h: 420 },
  };
  // What the Terminal window on the desk shows: a test run inside the "rust" grove, as Alder's Terminal draws it.
  const T = () => window.Terminal;
  const ok = () => T().s('g', 'ok');
  const LINES = () => [
    T().block({ g: 'rust', dir: 'shell', cmd: 'cargo test -p alder-shell-model', dur: '3.8 s', out: [
      `${T().s('g', '   Compiling', 1)} alder-shell-model v0.1.0`,
      `${T().s('g', '    Finished', 1)} \`test\` profile in 3.82s`,
      `${T().s('g', '     Running', 1)} unittests src/lib.rs`,
      'running 15 tests',
      `test model::tests::focus_survives_resync ... ${ok()}`,
      `test props::snapshot_equals_history ... ${ok()}`,
      `${T().s('d', '  … 13 more')}`,
      `test result: ${ok()}. 15 passed; 0 failed; finished in 0.41s`] }),
    T().live('rust', 'shell'),
  ].join('');
  // Every tab of a window Groves opened is in that window's grove; that is what lets the shell label the window.
  const TABS = [{ g: 'rust', t: '~/Projects/alder/shell', on: true }, { g: 'rust', t: 'cargo watch' }];
  // One Terminal window: tabs [{ g, t, on }], lines (html of the grid), grove for the pane.
  const term = (o = {}) => {
    const { lines, tabs, ...geo } = o;
    return T().app({ x: geo.x, y: geo.y, w: geo.w, h: geo.h, active: geo.active }, { tabs: tabs || TABS, body: T().pane({ html: lines || LINES(), focus: true }) });
  };
  // windows(focus) -> the windows, with `focus` in front.
  function windows(focus = 'files') {
    const g = term({ ...GEOM.terminal, active: focus === 'terminal' });
    const f = AlderApps.files({ ...GEOM.files, active: focus === 'files' });
    const ch = chrome({ ...GEOM.chrome });
    return ch + (focus === 'terminal' ? f + g : g + f);
  }
  // Other terminal windows, for previews and the overview.
  const LINES_WORK = () => [
    T().block({ g: 'work', dir: 'site', cmd: 'grep ^PRETTY /etc/os-release', out: ['PRETTY_NAME="Ubuntu 26.04 LTS"'] }),
    T().block({ g: 'work', dir: 'site', cmd: 'hugo server', st: 'run', out: ['Watching for changes in ~/Projects/site/{content,layouts}', 'Built in 212 ms', 'Web Server is available at http://localhost:1313/', 'Press Ctrl+C to stop'] }),
  ].join('');
  const LINES_HOST = () => [
    T().block({ g: 'host', dir: '~', cmd: 'bootc status', out: [
      `${T().s('g', '●')} ${T().s('w', 'Booted', 1)}    alder:stable  ${T().s('y', '26.11.3')}  ${T().s('d', '9f3c…e21a')}`,
      `  Staged    alder:stable  ${T().s('y', '26.12.1')}  ${T().s('d', '41d0…7bc2')}`] }),
    T().live('host', '~'),
  ].join('');
  const termWork = (o = {}) => term({ lines: LINES_WORK(), tabs: [{ g: 'work', t: '~/Projects/site', on: true }], ...o });
  const termHost = (o = {}) => term({ lines: LINES_HOST(), tabs: [{ g: 'host', t: '~', on: true }], ...o });
  // The whole desk. o.focus, o.bar (taskbar options), o.over (HTML above the windows), o.cls
  function scene(mood, o = {}) {
    const focus = o.focus || 'files';
    const dark = mood === 'dusk';
    const bar = { tasks: tasks({ [focus]: { focus: true } }), time: dark ? '20:14' : '08:14', ...(o.bar || {}) };
    return desk(mood, `${o.windows ?? windows(focus)}${o.over || ''}${taskbar(bar)}`, o.cls || '');
  }
  // bar({ focus: 'groves', run: ['terminal', 'vscode'], n: { terminal: 2 }, ...taskbar options }) -> the taskbar.
  // Without `only`, the default running set (Files 2, Chrome 1, Terminal 3, VS Code 1) is kept and `run` adds to it.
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
  window.Scenes = { bar, desk: scene, windows, GEOM, term, termWork, termHost, TABS };
})();
