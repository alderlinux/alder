// v3: as in the Groves mockups, except that the web page uses the brand face and Ghostty's title gives way to its buttons.
// Third-party apps as they look on Alder. Each keeps its own widget shapes; the theme bridges give it Alder's
// colours, accent and fonts. See thirdparty.css. These are stand-ins drawn for the mockups, not the vendors' artwork.
(function () {
  const { icon, appIcon, mark, wallpaper } = Alder;
  const box = (cls, o, body) => `<section class="tp ${cls} ${o.active ? 'active' : ''} ${o.cls || ''}" style="left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px;${o.style || ''}">${body}</section>`;
  const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  // libadwaita window controls: three 24 px circles, in the order Alder sets through gtk-decoration-layout.
  const adwControls = () => `<div class="adw-wc"><span>${icon('minus', 14, 2)}</span><span>${icon('square', 10, 2.4)}</span><span>${icon('x', 14, 2)}</span></div>`;

  // Ghostty (GTK 4 / libadwaita). Header bar, AdwTabBar, terminal. Colours: the generated "Alder Dark" Ghostty theme
  // with window-theme = ghostty, so the chrome follows the terminal palette.
  const c = { p: '#EDA06E', g: '#8FCBA6', d: '#757C74', b: '#74A9CC', y: '#E0B04E', r: '#E0736A' };
  const cursor = `<span style="display:inline-block;width:8px;height:16px;background:#ECE8DF;vertical-align:-3px"></span>`;
  function ghostty(o = {}) {
    const tabs = o.tabs || [['work: ~/Projects/site'], ['rust: ~/Projects/alder/shell', 1], ['alder: ~']];
    const title = (tabs.find(t => t[1]) || tabs[0])[0];
    const P = (grove, dir) => `<span style="color:${c.d}">[</span><span style="color:${c.g}">rowan@${grove}</span> <span style="color:${c.b}">${dir}</span><span style="color:${c.d}">]$</span> `;
    const lines = o.lines || [
      `${P('rust', 'shell')}cargo test -p alder-shell-model`,
      `<span style="color:${c.g};font-weight:600">   Compiling</span> alder-shell-model v0.1.0 (crates/alder-shell-model)`,
      `<span style="color:${c.g};font-weight:600">    Finished</span> \`test\` profile [unoptimized + debuginfo] target(s) in 3.82s`,
      `<span style="color:${c.g};font-weight:600">     Running</span> unittests src/lib.rs`,
      '',
      'running 15 tests',
      `test model::tests::focus_survives_resync ... <span style="color:${c.g}">ok</span>`,
      `test model::tests::stale_handle_after_reset ... <span style="color:${c.g}">ok</span>`,
      `test props::snapshot_equals_history ... <span style="color:${c.g}">ok</span>`,
      `<span style="color:${c.d}">  … 12 more</span>`,
      '',
      `test result: <span style="color:${c.g}">ok</span>. 15 passed; 0 failed; 0 ignored; finished in 0.41s`,
      '',
      `${P('rust', 'shell')}grep ^PRETTY /etc/os-release`,
      'PRETTY_NAME="Fedora Linux 45 (Container Image)"',
      `${P('rust', 'shell')}${cursor}`,
    ];
    return box('adw theme-dark', o, `
      <div class="adw-hb"><span class="adw-b">${icon('square-plus', 16)}</span><span class="ttl flow">${title}</span>
        <span class="adw-b">${icon('layout-grid', 16)}</span><span class="adw-b">${icon('menu', 16)}</span>${adwControls()}</div>
      ${tabs.length > 1 ? `<div class="adw-tabs">${tabs.map(([t, on]) => `<div class="adw-tab ${on ? 'on' : ''}"><span>${t}</span>${on ? `<i class="x">${icon('x', 13, 2)}</i>` : ''}</div>`).join('')}</div>` : ''}
      <div class="gh-term">${lines.join('\n')}</div>`);
  }

  // A very small Rust highlighter for the VS Code stand-in.
  function rust(src) {
    return esc(src).replace(/(\/\/.*$)|("(?:[^"\\]|\\.)*")|\b(pub|fn|impl|match|if|let|mut|self|Self|use|struct|enum|return|for|in|else|crate)\b|\b([A-Z][A-Za-z0-9]+)\b|\b([a-z_][a-z0-9_]*)(?=\()|\b(\d+)\b/gm,
      (m, com, str, kw, ty, fn, num) => com ? `<span class="tk-c">${m}</span>` : str ? `<span class="tk-s">${m}</span>` : kw ? `<span class="tk-k">${m}</span>` : ty ? `<span class="tk-t">${m}</span>` : fn ? `<span class="tk-f">${m}</span>` : `<span class="tk-n">${m}</span>`);
  }
  const CODE = `impl BarModel {
    /// Applies one compositor event. Handles the model has never seen are
    /// ignored, so a stale event after a reset cannot corrupt the bar.
    pub fn apply(&mut self, event: CompositorEvent) {
        match event {
            CompositorEvent::Opened { id, app, title, workspace } => {
                self.windows.insert(id, Window { app, title, workspace });
            }
            CompositorEvent::Closed { id } => {
                self.windows.remove(&id);
                if self.focused == Some(id) {
                    self.focused = None;
                }
            }
            CompositorEvent::Focused { id } => {
                self.focused = id.filter(|id| self.windows.contains_key(id));
            }
            CompositorEvent::Snapshot(snapshot) => {
                *self = Self::from_snapshot(snapshot, &self.pinned);
            }
        }
    }

    /// What the bar draws: pinned apps first, then running ones.
    pub fn view(&self) -> BarView {
        let mut items = Vec::with_capacity(self.pinned.len());`;

  // VS Code (Electron) attached to a grove through Dev Containers. `remote` is the text of its remote indicator.
  function vscode(o = {}) {
    const remote = o.remote || 'Container fedora-toolbox:45 (rust)';
    const tree = [
      [0, 'chevron-down', 'crates'], [1, 'chevron-down', 'alder-shell-model'], [2, 'chevron-down', 'src'], [3, 'file-code', 'event.rs'], [3, 'file-code', 'lib.rs'], [3, 'file-code', 'model.rs', 'sel'], [3, 'file-code', 'props.rs'],
      [2, 'file-text', 'Cargo.toml'], [1, 'chevron-right', 'alder-snap'], [1, 'chevron-right', 'alder-tokens'], [0, 'chevron-right', 'target', 'dim'], [0, 'file-text', 'Cargo.lock'], [0, 'file-text', 'Cargo.toml'], [0, 'file-text', 'README.md'], [0, 'file-text', 'rust-toolchain.toml'],
    ];
    const first = 84, curLine = 99;
    const code = rust(CODE).split('\n').map((l, i) => { const n = first + i; const row = `<span class="ln">${n}</span>${l}`; return n === curLine ? `<span class="cur">${row}</span>` : row + '\n'; }).join('');
    const g = '#2F6F4D';
    return box('vsc', o, `
      <div class="vsc-title"><span style="padding:0 6px 0 10px">${appIcon('vscode', 16)}</span>${['File', 'Edit', 'Selection', 'View', 'Go', 'Run', 'Terminal', 'Help'].map(m => `<span class="menu-i">${m}</span>`).join('')}
        <div style="flex:1;min-width:0;padding:0 12px"><div class="vsc-cc">${icon('search', 13)}shell [${remote}]</div></div>
        <div class="vsc-wc" style="margin-left:0"><span>${icon('minus', 15, 1.3)}</span><span>${icon('square', 12, 1.5)}</span><span>${icon('x', 16, 1.3)}</span></div></div>
      <div class="vsc-main">
        <div class="vsc-act"><span class="on">${icon('files', 22, 1.5)}</span><span>${icon('search', 22, 1.5)}</span><span>${icon('git-branch', 22, 1.5)}</span><span>${icon('bug', 22, 1.5)}</span><span>${icon('monitor', 22, 1.5)}</span><span>${icon('blocks', 22, 1.5)}</span>
          <div style="flex:1"></div><span>${icon('circle-user', 22, 1.5)}</span><span>${icon('settings', 22, 1.5)}</span></div>
        <div class="vsc-side"><div class="hd">EXPLORER<span style="margin-left:auto">${icon('ellipsis', 15)}</span></div>
          <div class="sec">${icon('chevron-down', 15, 2)}SHELL [CONTAINER FEDORA-TOOLBOX:45 (RUST)]</div>
          <div class="vsc-tree">${tree.map(([d, ic, n, cls]) => `<div class="${cls || ''}" style="padding-left:${8 + d * 12 + (ic.startsWith('chevron') ? 0 : 4)}px">${icon(ic, ic.startsWith('chevron') ? 15 : 14, ic.startsWith('chevron') ? 2 : 1.6)}${n}</div>`).join('')}</div></div>
        <div class="vsc-ed">
          <div class="vsc-tabs"><div class="on">${icon('file-code', 14)}model.rs<span class="faint">${icon('x', 13)}</span></div><div>${icon('file-text', 14)}Cargo.toml</div></div>
          <div class="vsc-crumbs">crates ${icon('chevron-right', 13)} alder-shell-model ${icon('chevron-right', 13)} src ${icon('chevron-right', 13)} model.rs ${icon('chevron-right', 13)} impl BarModel ${icon('chevron-right', 13)} apply</div>
          <div class="vsc-code">${code}</div>
          <div class="vsc-panel"><div class="tabs"><span>PROBLEMS</span><span>OUTPUT</span><span>DEBUG CONSOLE</span><b>TERMINAL</b><span>PORTS</span>
              <span style="margin-left:auto;display:flex;align-items:center;gap:12px;letter-spacing:0;font-size:12px">${icon('terminal', 14)}bash${icon('plus', 15)}${icon('chevron-down', 13)}${icon('trash-2', 14)}${icon('x', 15)}</span></div>
            <div class="term">[rowan@rust shell]$ cargo test -p alder-shell-model
<span style="color:${g};font-weight:600">    Finished</span> \`test\` profile [unoptimized + debuginfo] target(s) in 0.31s
<span style="color:${g};font-weight:600">     Running</span> unittests src/lib.rs
test result: <span style="color:${g}">ok</span>. 15 passed; 0 failed; 0 ignored; finished in 0.41s
[rowan@rust shell]$ <span style="display:inline-block;width:7px;height:15px;background:var(--ink);vertical-align:-3px"></span></div></div>
        </div>
      </div>
      <div class="vsc-status"><span class="remote">${icon('chevrons-left-right', 13, 2)}${remote}</span><span>${icon('git-branch', 13)}main</span><span>${icon('circle-x', 13)}0 ${icon('triangle-alert', 13)}0</span>
        <div style="flex:1"></div><span>Ln 99, Col 9</span><span>Spaces: 4</span><span>UTF-8</span><span>LF</span><span>${icon('braces', 13)}Rust</span><span>rust-analyzer</span><span>${icon('bell', 13)}</span></div>`);
  }

  // Google Chrome. Its own tab strip, toolbar and window controls; frame and toolbar colours from the GTK theme.
  function chrome(o = {}) {
    return box('chr', o, `
      <div class="chr-strip"><div class="chr-tab on">${icon('leaf', 15)}<span>Alder Linux — Releases</span>${icon('x', 14)}</div><div class="chr-tab">${icon('book-open', 15)}<span>The Cargo Book</span>${icon('x', 14)}</div><div class="chr-tab">${icon('git-branch', 15)}<span>alderlinux/alder: pull requests</span>${icon('x', 14)}</div>
        <span class="chr-ic" style="margin:0 0 4px 4px;width:28px;height:28px">${icon('plus', 16)}</span>
        <div class="chr-wc"><span>${icon('minus', 16, 1.5)}</span><span>${icon('square', 12, 1.7)}</span><span>${icon('x', 17, 1.5)}</span></div></div>
      <div class="chr-bar"><span class="chr-ic">${icon('arrow-left', 18)}</span><span class="chr-ic" style="opacity:.45">${icon('arrow-right', 18)}</span><span class="chr-ic">${icon('rotate-cw', 16)}</span>
        <div class="chr-omni"><span class="site">${icon('sliders-horizontal', 13)}</span><span>alderlinux.dev/releases/26.12</span><div style="flex:1"></div><span class="chr-ic" style="width:28px;height:28px">${icon('star', 16)}</span></div>
        <span class="chr-ic">${icon('puzzle', 17)}</span><span class="chr-ic"><i style="width:24px;height:24px;border-radius:99px;background:linear-gradient(#6FA088,#2F5C48);color:#fff;font:650 11px var(--font-ui);display:grid;place-items:center;font-style:normal">R</i></span><span class="chr-ic">${icon('ellipsis-vertical', 17)}</span></div>
      <div class="chr-page">${o.page || `<div style="max-width:980px;margin:0 auto;padding:44px 40px">
        <div style="display:flex;align-items:center;gap:10px;color:var(--brand)">${mark(26, 'var(--brand)')}<b style="font-size:16px;font-weight:650;letter-spacing:-.01em">Alder</b><span style="margin-left:auto;display:flex;gap:26px;color:var(--ink-2);font-weight:500;font-size:14px"><span>Download</span><span>Releases</span><span>Docs</span><span>Source</span></span></div>
        <h1 style="font:480 52px/1.08 var(--font-brand);letter-spacing:-.02em;margin:56px 0 14px;font-variation-settings:'opsz' 96,'SOFT' 50">Alder 26.12</h1>
        <p style="font-size:16px;line-height:1.6;color:var(--ink-2);max-width:600px">Groves for development, a workspace overview, and updates that apply in the background and wait for you to restart.</p>
        <div style="display:flex;gap:10px;margin-top:24px"><span class="btn primary" style="height:40px;padding:0 20px;font-size:14px">Read the notes</span><span class="btn" style="height:40px;padding:0 20px;font-size:14px">${icon('download', 16)}Download</span></div>
        <div style="margin-top:40px;height:420px;border-radius:14px;overflow:hidden;position:relative;box-shadow:0 0 0 1px var(--hairline)">${wallpaper('dusk', 1728, 1080, 11).replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ')}</div></div>`}</div>`);
  }

  window.ThirdParty = { ghostty, vscode, chrome, adwControls, box, rust };
})();
