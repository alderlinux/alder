import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import {
  SHARED_CSS,
  fenWallpaper,
  ico,
  winControls,
  alderMark,
  appIcon,
  linenFolder,
  bigLinenFolder,
  sparkline,
  taskbar,
} from './shared.mjs';

const SRC_DIR = import.meta.dirname;
const OUT_DIR = path.resolve(SRC_DIR, '..');
const CHROME = process.env.CHROME || 'chromium';

function pageWrap({ w, h, theme, extraCss = '', body }) {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${SHARED_CSS}
html, body { width: ${w}px; height: ${h}px; }
.desk { width: ${w}px; height: ${h}px; }
${extraCss}
</style>
</head>
<body class="${theme}">
<div class="desk">${body}</div>
</body>
</html>`;
}

// =========================================================================
// 01: DESKTOP DARK (Fen Dusk, Editor + Terminal in rust, Taskbar + Active Grove, Refined Quick Settings)
// =========================================================================
function buildDesktopDark() {
  const extraCss = `
  /* Editor window (background, left) */
  .ed-win { left: 68px; top: 56px; width: 880px; height: 690px; z-index: 5; }
  .ed-head { height: 42px; background: var(--paper-side); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 10px; gap: 6px; }
  .ed-tab { height: 30px; padding: 0 12px; border-radius: 7px; display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--ink-2); }
  .ed-tab.on { background: var(--paper); color: var(--ink); font-weight: 570; box-shadow: inset 0 0 0 1px var(--hairline); }
  .ed-strip { height: 32px; background: var(--paper); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 14px; gap: 8px; font-size: 11.5px; color: var(--ink-2); }
  .ed-body { flex: 1; display: flex; min-height: 0; }
  .ed-side { width: 196px; background: var(--paper-side); border-right: 1px solid var(--hairline); padding: 10px 8px; font-size: 12px; display: flex; flex-direction: column; gap: 2px; }
  .ed-sym { position: relative; height: 26px; padding: 0 10px; border-radius: 6px; display: flex; align-items: center; gap: 7px; color: var(--ink-2); font-family: "JetBrains Mono", monospace; font-size: 11.5px; }
  .ed-sym.on { background: var(--accent-soft); color: var(--ink); }
  .ed-sym.on::before { content:""; position:absolute; left:0; top:5px; bottom:5px; width:2px; border-radius:2px; background:var(--accent); }
  .ed-code { flex: 1; background: #1B1917; padding: 14px 18px; font-family: "JetBrains Mono", monospace; font-size: 12.5px; line-height: 1.65; color: var(--ink); }
  .ln { display: flex; gap: 16px; }
  .ln > span { white-space: pre; }
  .ln i { width: 22px; text-align: right; font-style: normal; color: #5E5952; user-select: none; flex: none; }
  .ig { color: rgba(246, 238, 223, 0.14); }
  .kw { color: #B5A5E4; } .ty { color: #7FB4D6; } .st { color: #8CCBA6; } .cm { color: #6E685F; } .numc { color: #E0B04E; }

  /* Terminal window (foreground, active) */
  .term-win { left: 460px; top: 158px; width: 780px; height: 556px; z-index: 12; }
  .term-head { height: 42px; background: var(--paper-side); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 10px; gap: 6px; }
  .t-tab { position: relative; height: 30px; padding: 0 11px; border-radius: 7px; display: inline-flex; align-items: center; gap: 7px; font-size: 12px; color: var(--ink-2); }
  .t-tab.on { background: var(--paper-sunken); color: var(--ink); font-weight: 580; box-shadow: inset 0 0 0 1px var(--hairline); }
  .t-tab.on::after { content:""; position:absolute; left:10px; right:10px; bottom:0; height:2px; border-radius:2px; background: var(--g-fen); }
  .term-grid { flex: 1; background: var(--paper-sunken); padding: 16px 20px; font-family: "JetBrains Mono", monospace; font-size: 13px; line-height: 1.56; color: var(--ink); display: flex; flex-direction: column; gap: 14px; }
  .cmd-blk { position: relative; padding-left: 14px; }
  .cmd-blk > div { white-space: pre-wrap; }
  .cmd-blk::before { content:""; position:absolute; left:0; top:3px; bottom:3px; width:2.5px; border-radius:2px; background: var(--ok); }
  .cmd-blk.fail::before { background: var(--danger); }
  .cmd-blk.live::before { background: var(--accent); }
  .cmd-meta { float: right; font-size: 11px; color: var(--ink-3); }
  .pr { color: var(--accent-text); font-weight: 600; }
  .pr-g { color: var(--g-fen); }
  .ok-t { color: var(--ok-text); }
  .dim-t { color: var(--ink-3); }
  .cursor-blk { display: inline-block; width: 8px; height: 15px; background: var(--accent); vertical-align: -2px; border-radius: 1px; }

  /* Refined Quick Settings Popover (Concentric 20px outer / 12px pad / 8px inner!) */
  .qs {
    position: absolute; right: 10px; bottom: 60px; width: 388px;
    border-radius: 20px;
    background: var(--frost-panel);
    backdrop-filter: blur(28px) saturate(1.35);
    -webkit-backdrop-filter: blur(28px) saturate(1.35);
    box-shadow: var(--panel-shadow), inset 0 1px 0 rgba(255, 255, 255, 0.095), inset 0 0 0 1px rgba(255, 255, 255, 0.05);
    padding: 12px;
    display: flex; flex-direction: column; gap: 12px;
    z-index: 30;
    overflow: hidden;
  }
  /* Media Card with Editorial Hairline + Cadence Thin Copper Progress Rail */
  .qs-media {
    position: relative;
    border-radius: 8px;
    background: rgba(246, 238, 223, 0.045);
    box-shadow: inset 0 0 0 1px var(--hairline);
    padding: 10px;
    display: flex; align-items: center; gap: 11px;
    overflow: hidden;
  }
  .qs-art {
    width: 44px; height: 44px; border-radius: 6px; flex: none; overflow: hidden;
    background: linear-gradient(155deg, #253830 0%, #7C5036 62%, #D9824C 100%);
    box-shadow: inset 0 0 0 1px rgba(255,255,255,0.12);
    position: relative;
  }
  .qs-art::after {
    content:""; position:absolute; right:8px; top:11px; width:12px; height:12px; border-radius:99px;
    background:#F29B63; box-shadow: 0 0 12px #E87D44;
  }
  .qs-mmeta { flex: 1; min-width: 0; }
  .qs-mtitle { font-size: 13px; font-weight: 600; color: var(--ink); line-height: 1.25; }
  .qs-msub { font-size: 11.5px; color: var(--ink-2); }
  .qs-mctrl { display: flex; align-items: center; gap: 4px; color: var(--ink-2); }
  .qs-play { width: 32px; height: 32px; border-radius: 8px; background: var(--fill-2); color: var(--ink); display: grid; place-items: center; box-shadow: inset 0 0 0 1px var(--hairline); }
  .qs-prog { position: absolute; left: 0; right: 0; bottom: 0; height: 2px; background: rgba(246,238,223,0.08); }
  .qs-prog i { display: block; width: 62%; height: 100%; background: var(--accent); }

  /* 3x2 Quick Toggles: Restrained Tinted Copper instead of blinding solid orange! */
  .qs-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .qs-cell { display: flex; flex-direction: column; align-items: center; gap: 5px; }
  .qs-tile {
    position: relative; width: 100%; height: 48px; border-radius: 8px;
    background: rgba(246, 238, 223, 0.055);
    box-shadow: inset 0 0 0 1px var(--hairline);
    display: flex; align-items: center; justify-content: center;
    color: var(--ink-2); overflow: hidden;
  }
  .qs-tile.split { justify-content: space-between; }
  .qs-tile .main-hit { flex: 1; height: 100%; display: grid; place-items: center; }
  .qs-tile .chev-hit { width: 30px; height: 100%; display: grid; place-items: center; border-left: 1px solid var(--hairline); color: var(--ink-3); }
  .qs-tile.on {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent-border);
    color: var(--accent-text);
  }
  .qs-tile.on::before {
    content:""; position:absolute; left:0; right:0; top:0; height:2px; background: var(--accent); opacity: 0.85;
  }
  .qs-tile.on .chev-hit { border-left-color: rgba(224, 138, 82, 0.22); color: var(--accent-text); }
  .qs-lbl { font-size: 11px; font-weight: 520; color: var(--ink-2); white-space: nowrap; }
  .qs-cell.on .qs-lbl { color: var(--ink); }

  /* Sliders: Flush-aligned right edge (fixes 100% knob protrusion!) */
  .qs-sliders { display: flex; flex-direction: column; gap: 10px; padding: 4px 2px 2px; }
  .qs-srow { display: flex; align-items: center; gap: 11px; height: 28px; }
  .qs-sico { width: 22px; display: grid; place-items: center; color: var(--ink-2); flex: none; }
  .qs-track-wrap { flex: 1; position: relative; height: 18px; display: flex; align-items: center; padding: 0 9px; }
  .qs-track { position: relative; width: 100%; height: 4px; border-radius: 4px; background: rgba(246, 238, 223, 0.14); }
  .qs-fill { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 4px; background: var(--accent); }
  .qs-knob {
    position: absolute; top: 50%; width: 16px; height: 16px; margin: -8px 0 0 -8px;
    border-radius: 99px; background: #F7F4ED;
    box-shadow: 0 0 0 1px rgba(0,0,0,0.38), 0 2px 6px rgba(0,0,0,0.45);
  }
  .qs-end { width: 26px; height: 26px; border-radius: 7px; display: grid; place-items: center; color: var(--ink-3); flex: none; }
  .qs-val { width: 32px; text-align: right; font-size: 11px; color: var(--ink-3); }

  /* Footer */
  .qs-foot {
    border-top: 1px solid var(--hairline);
    padding: 10px 2px 0;
    display: flex; align-items: center; justify-content: space-between;
  }
  .qs-bat { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--ink-2); }
  .qs-bat b { color: var(--ink); font-weight: 600; }
  .qs-fbtns { display: flex; align-items: center; gap: 4px; }
  .qs-fbtn { width: 30px; height: 30px; border-radius: 8px; display: grid; place-items: center; color: var(--ink-2); }
  .qs-fbtn:hover { background: var(--fill-1); }
  `;

  const body = `
    ${fenWallpaper('dusk', 1728, 1080, 11)}

    <!-- Inactive background window: Alder Editor -->
    <div class="win ed-win">
      <div class="ed-head">
        <div class="tool">${ico('panelRight', 15)}</div>
        <div class="ed-tab on">model.rs</div>
        <div class="ed-tab">event.rs</div>
        <div class="ed-tab">Cargo.toml</div>
        ${winControls()}
      </div>
      <div class="ed-strip">
        <span class="gmono" style="background:var(--g-fen);width:16px;height:16px;font-size:9px">F</span>
        <span style="color:var(--ink);font-weight:560">rust</span>
        <span style="color:var(--ink-3)">Projects / alder / crates / alder-shell-model / src / <b style="color:var(--ink);font-weight:560">model.rs</b></span>
        <span style="margin-left:auto;color:var(--ok-text);font-size:11px">● Saved</span>
      </div>
      <div class="ed-body">
        <div class="ed-side">
          <div class="side-cap" style="padding-top:2px">Outline</div>
          <div class="ed-sym"><span style="color:var(--g-fen)">st</span> BarModel</div>
          <div class="ed-sym"><span style="color:var(--accent-text)">im</span> BarModel</div>
          <div class="ed-sym on"><span style="color:var(--g-heather)">fn</span> apply</div>
          <div class="ed-sym"><span style="color:var(--g-heather)">fn</span> from_snapshot</div>
          <div class="ed-sym"><span style="color:var(--g-heather)">fn</span> visible</div>
          <div class="ed-sym"><span style="color:var(--g-heather)">fn</span> group_by_app</div>
          <div class="ed-sym"><span style="color:var(--g-ochre)">en</span> Slot</div>
          <div class="ed-sym"><span style="color:var(--g-moss)">md</span> tests</div>
        </div>
        <div class="ed-code">
          <div class="ln"><i>1</i><span><span class="kw">use</span> crate::event::{<span class="ty">CompositorEvent</span>, <span class="ty">Snapshot</span>};</span></div>
          <div class="ln"><i>2</i><span><span class="kw">use</span> std::collections::<span class="ty">BTreeMap</span>;</span></div>
          <div class="ln"><i>3</i><span></span></div>
          <div class="ln"><i>4</i><span class="cm">/// What the taskbar shows, rebuilt from compositor events alone.</span></div>
          <div class="ln"><i>5</i><span>#[derive(<span class="ty">Debug</span>, <span class="ty">Clone</span>, <span class="ty">PartialEq</span>, <span class="ty">Eq</span>)]</span></div>
          <div class="ln"><i>6</i><span><span class="kw">pub struct</span> <span class="ty">BarModel</span> {</span></div>
          <div class="ln"><i>7</i><span><span class="ig">│</span>   windows: <span class="ty">BTreeMap</span>&lt;<span class="ty">WindowId</span>, <span class="ty">Window</span>&gt;,</span></div>
          <div class="ln"><i>8</i><span><span class="ig">│</span>   focused: <span class="ty">Option</span>&lt;<span class="ty">WindowId</span>&gt;,</span></div>
          <div class="ln"><i>9</i><span><span class="ig">│</span>   active_grove: <span class="ty">Option</span>&lt;<span class="ty">GroveId</span>&gt;,</span></div>
          <div class="ln"><i>10</i><span><span class="ig">│</span>   pinned: <span class="ty">Vec</span>&lt;<span class="ty">AppId</span>&gt;,</span></div>
          <div class="ln"><i>11</i><span>}</span></div>
          <div class="ln"><i>12</i><span></span></div>
          <div class="ln"><i>13</i><span><span class="kw">impl</span> <span class="ty">BarModel</span> {</span></div>
          <div class="ln"><i>14</i><span><span class="ig">│</span>   <span class="kw">pub fn</span> apply(&amp;<span class="kw">mut</span> self, event: <span class="ty">CompositorEvent</span>) {</span></div>
          <div class="ln"><i>15</i><span><span class="ig">│</span>   <span class="ig">│</span>   <span class="kw">match</span> event {</span></div>
          <div class="ln"><i>16</i><span><span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   <span class="ty">CompositorEvent</span>::Focused { id } =&gt; {</span></div>
          <div class="ln"><i>17</i><span><span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   self.focused = id.filter(|i| self.windows.contains_key(i));</span></div>
          <div class="ln"><i>18</i><span><span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   self.active_grove = self.focused_grove();</span></div>
          <div class="ln"><i>19</i><span><span class="ig">│</span>   <span class="ig">│</span>   <span class="ig">│</span>   }</span></div>
        </div>
      </div>
    </div>

    <!-- Active foreground window: Alder Terminal in rust grove -->
    <div class="win active term-win">
      <div class="term-head">
        <div class="tool">${ico('plus', 15)}</div>
        <div class="t-tab on">
          <span class="gmono" style="background:var(--g-fen);width:16px;height:16px;font-size:9px">F</span>
          <span>rust · cargo test</span>
        </div>
        <div class="t-tab">
          <span class="gmono" style="background:var(--g-ochre);width:16px;height:16px;font-size:9px">U</span>
          <span>work · docs</span>
        </div>
        <div style="margin-left:auto;display:flex;align-items:center;gap:4px">
          <div class="tool">${ico('search', 14)}</div>
          <div class="tool">${ico('split', 14)}</div>
          ${winControls()}
        </div>
      </div>
      <div class="term-grid">
        <div class="cmd-blk">
          <span class="cmd-meta num">3.8s · exit 0</span>
          <div><span class="pr-g">[rust</span> <span class="pr">alder]$</span> cargo test -p alder-shell-model -p alder-tokens</div>
          <div class="dim-t">   Compiling alder-tokens v0.4.0 (/home/tarek/Projects/alder/crates/alder-tokens)</div>
          <div class="dim-t">    Finished \`test\` profile [unoptimized + debuginfo] in 3.41s</div>
          <div>     Running unittests src/lib.rs</div>
          <div>test contrast::tokens_wcag_aa ... <span class="ok-t">ok</span></div>
          <div>test geometry::radii_concentric ... <span class="ok-t">ok</span></div>
          <div>test model::active_grove_follows_focus ... <span class="ok-t">ok</span></div>
          <div>test props::snapshot_equals_history ... <span class="ok-t">ok</span></div>
          <div>test result: <span class="ok-t">ok.</span> 24 passed; 0 failed; finished in 0.14s</div>
        </div>
        <div class="cmd-blk">
          <span class="cmd-meta num">0.2s · exit 0</span>
          <div><span class="pr-g">[rust</span> <span class="pr">alder]$</span> git status -sb</div>
          <div><span class="ok-t">##</span> main...origin/main</div>
          <div><span style="color:var(--warn-text)"> M</span> design/tokens.json</div>
          <div><span style="color:var(--warn-text)"> M</span> crates/alder-theme-bridges/src/shell.rs</div>
        </div>
        <div class="cmd-blk live">
          <div><span class="pr-g">[rust</span> <span class="pr">alder]$</span> <span class="cursor-blk"></span></div>
        </div>
      </div>
    </div>

    <!-- Refined Quick Settings Popover -->
    <div class="qs">
      <div class="qs-media">
        <div class="qs-art"></div>
        <div class="qs-mmeta">
          <div class="qs-mtitle">Low Tide</div>
          <div class="qs-msub">Marsh Hours · Fenland</div>
        </div>
        <div class="qs-mctrl">
          <div class="tool" style="width:26px;height:26px">${ico('skipBack', 13)}</div>
          <div class="qs-play">${ico('pause', 14)}</div>
          <div class="tool" style="width:26px;height:26px">${ico('skipFwd', 13)}</div>
        </div>
        <div class="qs-prog"><i></i></div>
      </div>

      <div class="qs-grid">
        <div class="qs-cell on">
          <div class="qs-tile split on">
            <div class="main-hit">${ico('wifi', 17, 1.75)}</div>
            <div class="chev-hit">${ico('chevRight', 13, 1.75)}</div>
          </div>
          <div class="qs-lbl">Fenwick 5G</div>
        </div>
        <div class="qs-cell on">
          <div class="qs-tile split on">
            <div class="main-hit">${ico('bluetooth', 17, 1.75)}</div>
            <div class="chev-hit">${ico('chevRight', 13, 1.75)}</div>
          </div>
          <div class="qs-lbl">WH-1000XM5</div>
        </div>
        <div class="qs-cell">
          <div class="qs-tile">${ico('moon', 17, 1.65)}</div>
          <div class="qs-lbl">Do not disturb</div>
        </div>
        <div class="qs-cell on">
          <div class="qs-tile on">${ico('sun', 17, 1.75)}</div>
          <div class="qs-lbl">Night light</div>
        </div>
        <div class="qs-cell on">
          <div class="qs-tile on">${ico('palette', 17, 1.75)}</div>
          <div class="qs-lbl">Dark style</div>
        </div>
        <div class="qs-cell">
          <div class="qs-tile split">
            <div class="main-hit">${ico('gauge', 17, 1.65)}</div>
            <div class="chev-hit">${ico('chevRight', 13, 1.75)}</div>
          </div>
          <div class="qs-lbl">Balanced</div>
        </div>
      </div>

      <div class="qs-sliders">
        <div class="qs-srow">
          <div class="qs-sico">${ico('sun', 16, 1.65)}</div>
          <div class="qs-track-wrap">
            <div class="qs-track">
              <div class="qs-fill" style="width:100%"></div>
              <div class="qs-knob" style="left:100%"></div>
            </div>
          </div>
          <div class="qs-val num">100%</div>
        </div>
        <div class="qs-srow">
          <div class="qs-sico">${ico('volume', 16, 1.65)}</div>
          <div class="qs-track-wrap">
            <div class="qs-track">
              <div class="qs-fill" style="width:68%"></div>
              <div class="qs-knob" style="left:68%"></div>
            </div>
          </div>
          <div class="qs-end">${ico('chevRight', 14, 1.7)}</div>
        </div>
      </div>

      <div class="qs-foot">
        <div class="qs-bat">
          ${ico('battery', 16, 1.65)}
          <span><b class="num">82%</b> · <span class="num">5h 20m</span> left</span>
        </div>
        <div class="qs-fbtns">
          <div class="qs-fbtn">${ico('edit', 14, 1.65)}</div>
          <div class="qs-fbtn">${ico('settings', 15, 1.65)}</div>
          <div class="qs-fbtn">${ico('power', 15, 1.65)}</div>
        </div>
      </div>
    </div>

    ${taskbar({ dark: true, focused: 'terminal', activeGrove: { mono: 'F', name: 'rust', color: '#74A9CC' }, time: '20:14', date: 'Thu 10 Dec', qsOpen: true })}
  `;

  return pageWrap({ w: 1728, h: 1080, theme: 'theme-dark', extraCss, body });
}

// =========================================================================
// 02: DESKTOP LIGHT (Warm Parchment Daytime, Frosted Bar, Floating Hierarchy + Frosted Preview)
// =========================================================================
function buildDesktopLight() {
  const extraCss = `
  /* Back window: Browser Release Notes */
  .br-win { left: 164px; top: 34px; width: 790px; height: 470px; z-index: 4; }
  .br-head { height: 40px; background: var(--paper-side); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 10px; gap: 6px; }
  .br-tab { height: 28px; padding: 0 12px; border-radius: 7px; display: inline-flex; align-items: center; gap: 7px; font-size: 12px; color: var(--ink-2); }
  .br-tab.on { background: var(--paper-raised); color: var(--ink); font-weight: 560; box-shadow: 0 0 0 1px var(--hairline); }
  .br-addr { height: 38px; background: var(--paper-raised); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 12px; gap: 8px; }
  .br-url { flex: 1; height: 26px; border-radius: 7px; background: var(--paper-sunken); padding: 0 10px; display: flex; align-items: center; font-size: 12px; color: var(--ink-2); }
  .br-body { flex: 1; background: var(--paper-raised); padding: 18px 32px; }
  .br-h1 { font-family: "Fraunces", Georgia, serif; font-size: 26px; font-weight: 500; letter-spacing: -0.02em; color: var(--ink); }

  /* Mid window: Alder Files (Home) with warm linen non-copper folders */
  .fl-win { left: 96px; top: 196px; width: 884px; height: 616px; z-index: 8; }
  .fl-head { height: 46px; background: var(--paper); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 12px; gap: 8px; }
  .pathbar { flex: 1; height: 32px; border-radius: 8px; background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline); display: flex; align-items: center; padding: 0 10px; gap: 6px; font-size: 12.5px; color: var(--ink-2); }
  .pathbar b { color: var(--ink); font-weight: 620; }
  .fl-content { flex: 1; padding: 18px 22px; display: flex; flex-direction: column; gap: 18px; background: var(--paper); }
  .fl-sec-head { display: flex; align-items: center; justify-content: space-between; font-size: 10.5px; font-weight: 650; letter-spacing: 0.065em; text-transform: uppercase; color: var(--ink-3); }
  .fl-recents { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; }
  .fl-rcard { border-radius: 10px; background: var(--paper-raised); box-shadow: 0 0 0 1px var(--hairline), 0 1px 2px rgba(15,26,20,0.05); overflow: hidden; }
  .fl-rthumb { height: 78px; position: relative; overflow: hidden; }
  .fl-rmeta { padding: 8px 10px; }
  .fl-rname { font-size: 12px; font-weight: 590; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fl-rsub { font-size: 11px; color: var(--ink-3); }
  .fl-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; }
  .fl-fitem { padding: 12px 10px 10px; border-radius: 10px; display: flex; flex-direction: column; align-items: center; gap: 6px; text-align: center; }
  .fl-fitem.sel { background: var(--accent-soft); box-shadow: inset 0 0 0 1.5px var(--accent-border); }
  .fl-fname { font-size: 12.5px; font-weight: 540; color: var(--ink); }
  .fl-fitem.sel .fl-fname { color: var(--accent-text); font-weight: 620; }
  .fl-fsub { font-size: 11px; color: var(--ink-3); }
  .fl-foot { height: 32px; border-top: 1px solid var(--hairline); padding: 0 16px; display: flex; align-items: center; justify-content: space-between; font-size: 11.5px; color: var(--ink-3); background: var(--paper); }

  /* Active foreground window: Alder Terminal Light */
  .tm-win { left: 1020px; top: 108px; width: 632px; height: 472px; z-index: 14; }
  .tm-head { height: 42px; background: var(--paper-side); border-bottom: 1px solid var(--hairline); display: flex; align-items: center; padding: 0 10px; gap: 6px; }
  .tm-tab { position: relative; height: 30px; padding: 0 11px; border-radius: 7px; display: inline-flex; align-items: center; gap: 7px; font-size: 12px; color: var(--ink-2); }
  .tm-tab.on { background: var(--paper-raised); color: var(--ink); font-weight: 590; box-shadow: 0 0 0 1px var(--hairline); }
  .tm-tab.on::after { content:""; position:absolute; left:10px; right:10px; bottom:0; height:2px; border-radius:2px; background: var(--g-fen); }
  .tm-grid { flex: 1; background: var(--paper-raised); padding: 16px 18px; font-family: "JetBrains Mono", monospace; font-size: 12.5px; line-height: 1.58; color: var(--ink); display: flex; flex-direction: column; gap: 13px; }
  .tm-blk { position: relative; padding-left: 13px; }
  .tm-blk > div { white-space: pre-wrap; }
  .tm-blk::before { content:""; position:absolute; left:0; top:3px; bottom:3px; width:2.5px; border-radius:2px; background: var(--ok); }
  .tm-blk.live::before { background: var(--accent); }
  .tm-meta { float: right; font-size: 11px; color: var(--ink-3); }

  /* Light Frosted Hover Preview Popover (Concentric 18px outer / 8px pad / 10px card!) */
  .prev-pop {
    position: absolute; left: 618px; bottom: 60px;
    border-radius: 18px; padding: 8px;
    background: var(--frost-panel);
    backdrop-filter: blur(28px) saturate(1.35);
    -webkit-backdrop-filter: blur(28px) saturate(1.35);
    box-shadow: var(--panel-shadow), inset 0 1px 0 rgba(255,255,255,0.85);
    display: flex; gap: 8px; z-index: 30;
  }
  .prev-card {
    width: 214px; border-radius: 10px; padding: 8px;
    background: rgba(253, 251, 246, 0.72);
    box-shadow: inset 0 0 0 1px var(--hairline);
    display: flex; flex-direction: column; gap: 7px;
  }
  .prev-card.on {
    background: rgba(253, 251, 246, 0.96);
    box-shadow: inset 0 0 0 1.5px var(--accent-border), 0 2px 6px rgba(15,26,20,0.06);
  }
  .prev-top { display: flex; align-items: center; gap: 6px; font-size: 11.5px; font-weight: 590; color: var(--ink); }
  .prev-thumb {
    height: 98px; border-radius: 6px; background: var(--paper-raised);
    box-shadow: inset 0 0 0 1px var(--hairline);
    padding: 8px 9px; font-family: "JetBrains Mono", monospace; font-size: 8px; line-height: 1.5; color: var(--ink-2); overflow: hidden;
  }
  .prev-bot { display: flex; align-items: center; justify-content: space-between; font-size: 10.5px; color: var(--ink-3); }
  .prev-gchip { display: inline-flex; align-items: center; gap: 4px; padding: 2px 6px 2px 3px; border-radius: 5px; background: color-mix(in srgb, var(--gc) 13%, transparent); color: var(--ink); font-weight: 560; font-size: 10.5px; }
  .prev-gchip i { width: 13px; height: 13px; border-radius: 3.5px; background: var(--gc); color: #fff; font-style: normal; font-size: 8.5px; font-weight: 700; display: grid; place-items: center; }
  `;

  const body = `
    ${fenWallpaper('dawn', 1728, 1080, 11)}

    <!-- Back Window: Browser -->
    <div class="win br-win">
      <div class="br-head">
        <div class="br-tab on">Alder Linux — 26.12 Notes</div>
        <div class="br-tab">The Cargo Book</div>
        <div class="br-tab">alderlinux/alder</div>
        ${winControls()}
      </div>
      <div class="br-addr">
        <span style="color:var(--ink-3)">${ico('chevLeft', 14)}</span>
        <span style="color:var(--ink-3)">${ico('chevRight', 14)}</span>
        <div class="br-url">alderlinux.dev/releases/26.12</div>
      </div>
      <div class="br-body">
        <div style="font-size:11px;font-weight:650;letter-spacing:0.08em;text-transform:uppercase;color:var(--accent-text);margin-bottom:6px">Release 26.12 · Fen</div>
        <div class="br-h1">Warm paper, crisp typography, and quiet groves.</div>
        <p style="margin-top:10px;color:var(--ink-2);max-width:520px;line-height:1.6">Every surface follows one material discipline: opaque cotton paper for your work, frosted glass reserved strictly for system chrome, and copper kept for where you are right now.</p>
      </div>
    </div>

    <!-- Mid Window: Alder Files (Home) -->
    <div class="win fl-win">
      <div class="split">
        <div class="side" style="width:206px">
          <div style="display:flex;align-items:center;gap:8px;padding:4px 8px 10px">
            ${appIcon('files', 20)}
            <span style="font-weight:640;font-size:13.5px">Files</span>
            <span style="margin-left:auto;color:var(--ink-3)">${ico('plus', 15)}</span>
          </div>
          <div class="srow on">${ico('home', 14)} Home</div>
          <div class="srow">${ico('clock', 14)} Recents</div>
          <div class="srow">${ico('star', 14)} Starred</div>
          <div class="srow">${ico('folder', 14)} Projects</div>
          <div class="srow">${ico('download', 14)} Downloads</div>
          <div class="srow">${ico('image', 14)} Pictures</div>
          <div class="side-cap">Groves</div>
          <div class="srow"><span class="gmono" style="background:var(--g-ochre)">U</span> work <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-fen)">F</span> rust <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-slate)">A</span> sandbox <span class="gdot stop" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-clay)">D</span> data <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="side-cap">Devices</div>
          <div class="srow">${ico('laptop', 14)} This laptop <span class="tail num">212 GB</span></div>
          <div class="srow">${ico('usb', 14)} KINGSTON</div>
          <div style="margin-top:auto;padding-top:8px;border-top:1px solid var(--hairline)">
            <div class="srow">${ico('trash', 14)} Trash <span class="tail num">12</span></div>
          </div>
        </div>
        <div style="flex:1;display:flex;flex-direction:column;min-width:0">
          <div class="fl-head">
            <div class="tool">${ico('chevLeft', 15)}</div>
            <div class="tool" style="opacity:0.4">${ico('chevRight', 15)}</div>
            <div class="pathbar">${ico('home', 14)} <b>Home</b></div>
            <div class="tool">${ico('search', 15)}</div>
            <div class="seg" style="padding:2px">
              <span class="on" style="height:24px;padding:0 8px">${ico('grid', 13)}</span>
              <span style="height:24px;padding:0 8px">${ico('list', 13)}</span>
            </div>
            ${winControls()}
          </div>
          <div class="fl-content">
            <div class="fl-sec-head"><span>Continue</span><span style="text-transform:none;letter-spacing:0;font-weight:500">Recents</span></div>
            <div class="fl-recents">
              <div class="fl-rcard">
                <div class="fl-rthumb" style="background:linear-gradient(160deg,#1F332B 0%,#6E4E38 68%,#E8844A 100%)"></div>
                <div class="fl-rmeta"><div class="fl-rname">IMG_4790.HEIC</div><div class="fl-rsub">Pictures · 2m ago</div></div>
              </div>
              <div class="fl-rcard">
                <div class="fl-rthumb" style="background:#FAF7F0;padding:10px;font-size:8.5px;color:#525A53;line-height:1.45"><b style="color:#1D2320"># Alder</b><br>Calm Linux desktop on Fedora bootc with KWin &amp; Rust shell.</div>
                <div class="fl-rmeta"><div class="fl-rname">README.md</div><div class="fl-rsub">Projects › alder</div></div>
              </div>
              <div class="fl-rcard">
                <div class="fl-rthumb" style="background:#F3EFE6;padding:10px;display:flex;align-items:flex-end;gap:6px">
                  <div style="flex:1;height:44%;background:#356E50;border-radius:3px 3px 0 0"></div>
                  <div style="flex:1;height:68%;background:#316788;border-radius:3px 3px 0 0"></div>
                  <div style="flex:1;height:52%;background:#9A6E18;border-radius:3px 3px 0 0"></div>
                </div>
                <div class="fl-rmeta"><div class="fl-rname">budget-2027.pdf</div><div class="fl-rsub">Downloads · yest</div></div>
              </div>
              <div class="fl-rcard">
                <div class="fl-rthumb" style="background:linear-gradient(180deg,#CFDAD3 0%,#F3D5B2 72%,#2A3F34 100%)"></div>
                <div class="fl-rmeta"><div class="fl-rname">fen-dawn-2x.png</div><div class="fl-rsub">Pictures · today</div></div>
              </div>
            </div>

            <div class="fl-sec-head"><span>In Home</span><span style="text-transform:none;letter-spacing:0;font-weight:500">Name ↓ · folders first</span></div>
            <div class="fl-grid">
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Desktop</div><div class="fl-fsub">Empty</div></div>
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Documents</div><div class="fl-fsub num">38 items</div></div>
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Downloads</div><div class="fl-fsub num">6 items</div></div>
              <div class="fl-fitem">
                <svg width="64" height="54" viewBox="0 0 64 54" fill="none">
                  <path d="M4 11a4 4 0 0 1 4-4h14.5l4.5 5H56a4 4 0 0 1 4 4v29a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5V11z" fill="#356E50"/>
                  <rect x="4" y="15" width="56" height="35" rx="5" fill="#4A8968"/>
                  <circle cx="32" cy="29" r="3.5" stroke="#E8F5EE" stroke-width="1.6"/><circle cx="27" cy="36" r="3.5" stroke="#E8F5EE" stroke-width="1.6"/><circle cx="37" cy="36" r="3.5" stroke="#E8F5EE" stroke-width="1.6"/>
                </svg>
                <div class="fl-fname">Groves</div><div class="fl-fsub num">4 groves</div>
              </div>
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Music</div><div class="fl-fsub num">14 albums</div></div>
              <div class="fl-fitem sel">${bigLinenFolder(false)}<div class="fl-fname">Pictures</div><div class="fl-fsub num">214 items</div></div>
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Projects</div><div class="fl-fsub num">11 repos</div></div>
              <div class="fl-fitem">${bigLinenFolder(false)}<div class="fl-fname">Templates</div><div class="fl-fsub num">4 files</div></div>
            </div>
          </div>
          <div class="fl-foot num"><span>8 folders, 4 files · 212 GB free of 512 GB</span><span>"Pictures" selected</span></div>
        </div>
      </div>
    </div>

    <!-- Active Front Window: Alder Terminal (Light Warm Paper) -->
    <div class="win active tm-win">
      <div class="tm-head">
        <div class="tool">${ico('plus', 15)}</div>
        <div class="tm-tab on">
          <span class="gmono" style="background:var(--g-fen);width:16px;height:16px;font-size:9px">F</span>
          <span>rust · shell</span>
        </div>
        <div class="tm-tab">
          <span class="gmono" style="background:var(--g-ochre);width:16px;height:16px;font-size:9px">U</span>
          <span>work · hugo</span>
        </div>
        <div style="margin-left:auto;display:flex;align-items:center;gap:4px">
          <div class="tool">${ico('search', 14)}</div>
          ${winControls()}
        </div>
      </div>
      <div class="tm-grid">
        <div class="tm-blk">
          <span class="tm-meta num">3.8s</span>
          <div><span style="color:var(--g-fen);font-weight:600">[rust</span> <span style="color:var(--accent-text);font-weight:600">shell]$</span> cargo test -p alder-shell-model</div>
          <div style="color:var(--ink-3)">   Compiling alder-shell-model v0.4.0</div>
          <div style="color:var(--ink-3)">    Finished \`test\` profile in 3.62s</div>
          <div>test model::focus_survives_resync ... <span style="color:var(--ok-text);font-weight:600">ok</span></div>
          <div>test props::snapshot_equals_history ... <span style="color:var(--ok-text);font-weight:600">ok</span></div>
          <div>test result: <span style="color:var(--ok-text);font-weight:600">ok.</span> 15 passed; 0 failed; 0.12s</div>
        </div>
        <div class="tm-blk">
          <span class="tm-meta num">1.1s</span>
          <div><span style="color:var(--g-fen);font-weight:600">[rust</span> <span style="color:var(--accent-text);font-weight:600">shell]$</span> git log --oneline -3</div>
          <div><span style="color:var(--warn-text)">7c4a12e</span> shell: concentric frost radii &amp; grove pill</div>
          <div><span style="color:var(--warn-text)">4be1a07</span> tokens: WCAG AA light ink-3 &amp; warm charcoal steps</div>
          <div><span style="color:var(--warn-text)">062df66</span> files: linen folder silhouettes, unified tabs</div>
        </div>
        <div class="tm-blk live">
          <div><span style="color:var(--g-fen);font-weight:600">[rust</span> <span style="color:var(--accent-text);font-weight:600">shell]$</span> <span style="display:inline-block;width:7px;height:14px;background:var(--accent);vertical-align:-2px;border-radius:1px"></span></div>
        </div>
      </div>
    </div>

    <!-- Crisp Light Frosted Hover Preview over Terminal icon -->
    <div class="prev-pop">
      <div class="prev-card on">
        <div class="prev-top">${appIcon('terminal', 16)} <span>rust · shell</span></div>
        <div class="prev-thumb">
          <div style="color:var(--accent-text)">[rust shell]$ cargo test</div>
          <div>test focus_survives ... <span style="color:var(--ok-text)">ok</span></div>
          <div>test snapshot_eq ... <span style="color:var(--ok-text)">ok</span></div>
          <div style="color:var(--ok-text)">15 passed; 0 failed</div>
        </div>
        <div class="prev-bot">
          <span class="prev-gchip" style="--gc:var(--g-fen)"><i>F</i> rust</span>
          <span>Desk</span>
        </div>
      </div>
      <div class="prev-card">
        <div class="prev-top">${appIcon('terminal', 16)} <span>work · hugo</span></div>
        <div class="prev-thumb">
          <div style="color:var(--accent-text)">[work docs]$ hugo server</div>
          <div>Building sites … 48 ms</div>
          <div style="color:var(--g-fen)">http://localhost:1313/</div>
        </div>
        <div class="prev-bot">
          <span class="prev-gchip" style="--gc:var(--g-ochre)"><i>U</i> work</span>
          <span>Desk</span>
        </div>
      </div>
    </div>

    ${taskbar({ dark: false, focused: 'terminal', activeGrove: { mono: 'F', name: 'rust', color: '#316788' }, time: '08:14', date: 'Thu 10 Dec' })}
  `;

  return pageWrap({ w: 1728, h: 1080, theme: 'theme-light', extraCss, body });
}

// =========================================================================
// 03: GROVES DARK (Elevated to Cadence-v2 Craft: Top-Ruled Cards, Sparklines, Ribbon)
// =========================================================================
function buildGrovesDark() {
  const extraCss = `
  .app-frame { position: relative; left: 44px; top: 44px; width: 1352px; height: 812px; }
  .g-main { flex: 1; display: flex; flex-direction: column; min-width: 0; background: var(--paper); }
  .g-head {
    height: 58px; padding: 0 24px 0 28px;
    border-bottom: 1px solid var(--hairline);
    display: flex; align-items: center; gap: 12px;
  }
  .g-title { font-size: 19px; font-weight: 640; letter-spacing: -0.018em; color: var(--ink); }
  .g-sub { font-size: 12.5px; color: var(--ink-3); margin-left: 6px; }
  .g-actions { margin-left: auto; display: flex; align-items: center; gap: 8px; }

  .g-body { flex: 1; padding: 28px 30px; display: flex; flex-direction: column; gap: 22px; }
  .g-grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: 22px; }

  /* Top-Ruled Editorial Grove Card (zero nested grey sub-boxes!) */
  .g-card {
    position: relative;
    border-radius: 12px;
    background: var(--paper-raised);
    box-shadow: inset 0 0 0 1px var(--hairline), 0 2px 8px rgba(0,0,0,0.18);
    overflow: hidden;
    display: flex; flex-direction: column;
  }
  .g-card::before {
    content: "";
    position: absolute; left: 0; right: 0; top: 0; height: 2px;
    background: var(--gc);
    opacity: 0.85;
  }
  .g-card.focused {
    background: #2C2926;
    box-shadow: inset 0 0 0 1px rgba(246, 238, 223, 0.14), 0 12px 32px -6px rgba(0, 0, 0, 0.44);
  }
  .g-card.focused::after {
    content: "";
    position: absolute; left: 0; top: 18px; bottom: 18px; width: 3px;
    border-radius: 0 2px 2px 0;
    background: var(--accent);
  }
  .gc-top { padding: 20px 22px 16px; display: flex; align-items: flex-start; gap: 13px; }
  .gc-mono {
    width: 40px; height: 40px; border-radius: 9px; flex: none;
    background: color-mix(in srgb, var(--gc) 20%, var(--paper-sunken));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gc) 42%, transparent);
    color: var(--gc);
    font-size: 16px; font-weight: 720; display: grid; place-items: center;
  }
  .gc-id { flex: 1; min-width: 0; }
  .gc-name-row { display: flex; align-items: center; gap: 8px; }
  .gc-name { font-size: 16px; font-weight: 630; letter-spacing: -0.012em; color: var(--ink); }
  .gc-def {
    font-size: 10.5px; font-weight: 580; color: var(--ink-2);
    padding: 2px 7px; border-radius: 99px;
    background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
  }
  .gc-img { font-size: 12px; color: var(--ink-3); margin-top: 2px; }
  .gc-status {
    height: 24px; padding: 0 9px; border-radius: 99px;
    display: inline-flex; align-items: center; gap: 6px;
    font-size: 11.5px; font-weight: 560;
  }
  .gc-status.run { background: var(--ok-soft); color: var(--ok-text); }
  .gc-status.stop { background: var(--fill-1); color: var(--ink-3); }

  /* Borderless Hairline Telemetry Grid (replaces box-in-box dark rectangle!) */
  .gc-metrics {
    margin: 0 22px;
    padding: 16px 0;
    border-top: 1px solid var(--hairline);
    border-bottom: 1px solid var(--hairline);
    display: grid;
    grid-template-columns: 1.05fr 1.08fr 0.86fr 1.12fr;
    gap: 0;
  }
  .gm-col { padding: 0 13px; border-left: 1px solid var(--hairline); display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .gm-col:first-child { padding-left: 0; border-left: 0; }
  .gm-k { font-size: 10px; font-weight: 640; letter-spacing: 0.065em; text-transform: uppercase; color: var(--ink-3); }
  .gm-v { font-size: 14.5px; font-weight: 610; color: var(--ink); display: flex; align-items: baseline; gap: 6px; white-space: nowrap; }
  .gm-sub { font-size: 11px; color: var(--ink-3); white-space: nowrap; }
  .gm-bar { height: 4px; border-radius: 4px; background: rgba(246, 238, 223, 0.09); overflow: hidden; margin-top: 5px; }
  .gm-bar i { display: block; height: 100%; border-radius: 4px; background: var(--gc); }

  .gc-foot { padding: 16px 22px 18px; display: flex; align-items: center; gap: 8px; }
  .gc-upd-btn {
    margin-left: auto;
    height: 30px; padding: 0 11px; border-radius: 7px;
    background: var(--warn-soft); color: var(--warn-text);
    box-shadow: inset 0 0 0 1px rgba(224,176,78,0.28);
    font-size: 12px; font-weight: 580; display: inline-flex; align-items: center; gap: 6px;
  }

  /* Cadence-inspired Proportional Storage Ribbon in Sidebar */
  .g-storage {
    margin-top: auto; padding: 12px 10px 6px;
    border-top: 1px solid var(--hairline);
    display: flex; flex-direction: column; gap: 8px;
  }
  .gs-ribbon { height: 5px; border-radius: 4px; background: rgba(246,238,223,0.08); display: flex; gap: 2px; overflow: hidden; }
  .gs-ribbon i { display: block; height: 100%; }
  .gs-legend { display: flex; justify-content: space-between; font-size: 11px; color: var(--ink-3); }

  /* Bottom quiet status strip */
  .g-bar-foot {
    margin-top: auto; height: 38px; padding: 0 28px;
    border-top: 1px solid var(--hairline);
    display: flex; align-items: center; justify-content: space-between;
    font-size: 12px; color: var(--ink-3);
  }
  .kbd-hint { display: inline-flex; align-items: center; gap: 6px; }
  .kbd { padding: 2px 6px; border-radius: 5px; background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline); font-family: "JetBrains Mono", monospace; font-size: 10.5px; color: var(--ink-2); }
  `;

  const body = `
    ${fenWallpaper('dusk', 1440, 900, 17)}

    <div class="win active app-frame">
      <div class="split">
        <div class="side" style="width:234px">
          <div style="display:flex;align-items:center;gap:9px;padding:6px 10px 14px">
            ${appIcon('groves', 22)}
            <span style="font-weight:650;font-size:14px;color:var(--ink)">Groves</span>
          </div>
          <div class="srow on">${ico('grid', 15)} All groves <span class="tail num">4</span></div>

          <div class="side-cap">Groves</div>
          <div class="srow"><span class="gmono" style="background:var(--g-fen)">R</span> rust-dev <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-ochre)">W</span> work <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-moss)">D</span> data <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-slate)">P</span> playground <span class="gdot stop" style="margin-left:auto"></span></div>

          <div class="side-cap">Library</div>
          <div class="srow">${ico('box', 15)} Exported apps <span class="tail num">4</span></div>
          <div class="srow">${ico('layers', 15)} Images <span class="tail num">3</span></div>

          <div class="g-storage">
            <div style="display:flex;align-items:center;justify-content:space-between;font-size:11.5px">
              <span style="font-weight:580;color:var(--ink-2)">Grove storage</span>
              <span class="num" style="color:var(--ink)">11.7 GB</span>
            </div>
            <div class="gs-ribbon">
              <i style="width:36%;background:var(--g-fen)"></i>
              <i style="width:32%;background:var(--g-ochre)"></i>
              <i style="width:20%;background:var(--g-moss)"></i>
              <i style="width:12%;background:var(--g-slate);opacity:0.5"></i>
            </div>
            <div class="gs-legend num"><span>4 containers</span><span>1.3 TB free</span></div>
          </div>
        </div>

        <div class="g-main">
          <div class="g-head">
            <div class="g-title">All groves</div>
            <div class="g-sub num">4 groves · 3 running · 12 updates</div>
            <div class="g-actions">
              <div class="tool">${ico('search', 15)}</div>
              <div class="btn">${ico('refresh', 14)} Update all</div>
              <div class="btn">${ico('plus', 14)} New grove</div>
              ${winControls()}
            </div>
          </div>

          <div class="g-body">
            <div class="g-grid">
              <!-- Card 1: FOCUSED rust-dev (Strop left copper rail + single copper primary CTA) -->
              <div class="g-card focused" style="--gc:var(--g-fen)">
                <div class="gc-top">
                  <div class="gc-mono">R</div>
                  <div class="gc-id">
                    <div class="gc-name-row">
                      <span class="gc-name">rust-dev</span>
                      <span class="gc-def">Focused</span>
                    </div>
                    <div class="gc-img mono">Arch Linux · archlinux:latest</div>
                  </div>
                  <span class="gc-status run"><i class="gdot run"></i> Running</span>
                </div>
                <div class="gc-metrics">
                  <div class="gm-col">
                    <span class="gm-k">CPU</span>
                    <span class="gm-v num">18.4%</span>
                    <div style="margin-top:3px">${sparkline([8, 12, 9, 22, 34, 28, 19, 18], '#74A9CC', 92, 20)}</div>
                    <span class="gm-sub num">of 6 cores</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Memory</span>
                    <span class="gm-v num">2.1 GB</span>
                    <div class="gm-bar"><i style="width:25%"></i></div>
                    <span class="gm-sub num">of 8.6 GB limit</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Disk</span>
                    <span class="gm-v num">4.8 GB</span>
                    <span class="gm-sub">~/Groves/rust</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Updates</span>
                    <span class="gm-v" style="color:var(--ok-text);font-size:13.5px">Up to date</span>
                    <span class="gm-sub">2m ago</span>
                  </div>
                </div>
                <div class="gc-foot">
                  <div class="btn primary">${ico('terminal', 14)} Open terminal</div>
                  <div class="btn">${ico('code', 14)} Open VS Code</div>
                  <div class="tool" style="margin-left:auto">${ico('more', 16)}</div>
                </div>
              </div>

              <!-- Card 2: work (Default, 12 updates in restrained ochre) -->
              <div class="g-card" style="--gc:var(--g-ochre)">
                <div class="gc-top">
                  <div class="gc-mono">W</div>
                  <div class="gc-id">
                    <div class="gc-name-row">
                      <span class="gc-name">work</span>
                      <span class="gc-def">Default</span>
                    </div>
                    <div class="gc-img mono">Fedora 42 · fedora-toolbox:42</div>
                  </div>
                  <span class="gc-status run"><i class="gdot run"></i> Running</span>
                </div>
                <div class="gc-metrics">
                  <div class="gm-col">
                    <span class="gm-k">CPU</span>
                    <span class="gm-v num">4.2%</span>
                    <div style="margin-top:3px">${sparkline([4, 6, 5, 11, 8, 5, 4, 4], '#E0B04E', 92, 20)}</div>
                    <span class="gm-sub num">no limit</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Memory</span>
                    <span class="gm-v num">1.6 GB</span>
                    <div class="gm-bar"><i style="width:14%"></i></div>
                    <span class="gm-sub">no limit</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Disk</span>
                    <span class="gm-v num">4.3 GB</span>
                    <span class="gm-sub">~/Groves/work</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Updates</span>
                    <span class="gm-v num" style="color:var(--warn-text);font-size:13.5px">12 available</span>
                    <span class="gm-sub">14m ago</span>
                  </div>
                </div>
                <div class="gc-foot">
                  <div class="btn">${ico('terminal', 14)} Open terminal</div>
                  <div class="btn">${ico('code', 14)} Open VS Code</div>
                  <div class="gc-upd-btn num">${ico('refresh', 13)} Update 12</div>
                  <div class="tool">${ico('more', 16)}</div>
                </div>
              </div>

              <!-- Card 3: data (Moss dye) -->
              <div class="g-card" style="--gc:var(--g-moss)">
                <div class="gc-top">
                  <div class="gc-mono">D</div>
                  <div class="gc-id">
                    <div class="gc-name-row">
                      <span class="gc-name">data</span>
                    </div>
                    <div class="gc-img mono">Debian 13 · trixie-slim</div>
                  </div>
                  <span class="gc-status run"><i class="gdot run"></i> Running</span>
                </div>
                <div class="gc-metrics">
                  <div class="gm-col">
                    <span class="gm-k">CPU</span>
                    <span class="gm-v num">1.1%</span>
                    <div style="margin-top:3px">${sparkline([2, 2, 1, 3, 2, 1, 1, 1], '#6DB58C', 92, 20)}</div>
                    <span class="gm-sub num">of 4 cores</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Memory</span>
                    <span class="gm-v num">640 MB</span>
                    <div class="gm-bar"><i style="width:16%"></i></div>
                    <span class="gm-sub num">of 4.0 GB limit</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Disk</span>
                    <span class="gm-v num">2.6 GB</span>
                    <span class="gm-sub">~/Groves/data</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Updates</span>
                    <span class="gm-v" style="color:var(--ok-text);font-size:13.5px">Up to date</span>
                    <span class="gm-sub">1h ago</span>
                  </div>
                </div>
                <div class="gc-foot">
                  <div class="btn">${ico('terminal', 14)} Open terminal</div>
                  <div class="btn">${ico('code', 14)} Open VS Code</div>
                  <div class="tool" style="margin-left:auto">${ico('more', 16)}</div>
                </div>
              </div>

              <!-- Card 4: playground (Stopped, calm quiet hierarchy) -->
              <div class="g-card" style="--gc:var(--g-slate)">
                <div class="gc-top">
                  <div class="gc-mono">P</div>
                  <div class="gc-id">
                    <div class="gc-name-row">
                      <span class="gc-name">playground</span>
                    </div>
                    <div class="gc-img mono">Ubuntu 24.04 · ubuntu:24.04</div>
                  </div>
                  <span class="gc-status stop"><i class="gdot stop"></i> Stopped</span>
                </div>
                <div class="gc-metrics">
                  <div class="gm-col">
                    <span class="gm-k">CPU</span>
                    <span class="gm-v" style="color:var(--ink-3)">—</span>
                    <span class="gm-sub">stopped</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Memory</span>
                    <span class="gm-v" style="color:var(--ink-3)">—</span>
                    <span class="gm-sub">starts on demand</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Disk</span>
                    <span class="gm-v num" style="color:var(--ink-2)">1.4 GB</span>
                    <span class="gm-sub">~/Groves/play</span>
                  </div>
                  <div class="gm-col">
                    <span class="gm-k">Updates</span>
                    <span class="gm-v" style="color:var(--ink-2);font-size:13.5px">Not checked</span>
                    <span class="gm-sub">start to check</span>
                  </div>
                </div>
                <div class="gc-foot">
                  <div class="btn">${ico('terminal', 14)} Open terminal</div>
                  <div class="btn">${ico('code', 14)} Open VS Code</div>
                  <div class="tool" style="margin-left:auto">${ico('more', 16)}</div>
                </div>
              </div>
            </div>
          </div>

          <div class="g-bar-foot">
            <span class="num">4 groves · 3 running · cgroups v2 active · live telemetry via Monitor</span>
            <span class="kbd-hint"><span class="kbd">Enter</span> Open terminal <span class="kbd" style="margin-left:8px">N</span> New grove <span class="kbd" style="margin-left:8px">U</span> Update all</span>
          </div>
        </div>
      </div>
    </div>
  `;

  return pageWrap({ w: 1440, h: 900, theme: 'theme-dark', extraCss, body });
}

// =========================================================================
// 04: ALDER FILES LIGHT (Unified Header+Tabs, Warm Parchment, Non-Copper Folders, Editorial List)
// =========================================================================
function buildFilesLight() {
  const extraCss = `
  .app-frame { position: relative; left: 44px; top: 44px; width: 1352px; height: 812px; }
  .f-right { flex: 1; display: flex; flex-direction: column; min-width: 0; background: var(--paper); }

  /* Unified Top Tab Strip (replaces 4 stacked header bands!) */
  .f-tabbar {
    height: 40px; background: var(--paper-sunken);
    border-bottom: 1px solid var(--hairline);
    display: flex; align-items: flex-end; padding: 0 12px 0 8px; gap: 3px;
  }
  .f-tab {
    position: relative; height: 33px; padding: 0 14px;
    border-radius: 8px 8px 0 0;
    display: inline-flex; align-items: center; gap: 8px;
    font-size: 12.5px; color: var(--ink-2);
    min-width: 158px;
  }
  .f-tab.on {
    background: var(--paper); color: var(--ink); font-weight: 600;
    box-shadow: inset 1px 0 0 var(--hairline), inset -1px 0 0 var(--hairline);
    margin-bottom: -1px; height: 34px;
  }
  .f-tab.on::before {
    content: ""; position: absolute; left: 0; right: 0; top: 0; height: 2px;
    border-radius: 8px 8px 0 0; background: var(--accent);
  }
  .f-tab .tx { margin-left: auto; color: var(--ink-3); font-size: 13px; }
  .f-tab-plus { width: 28px; height: 28px; margin-bottom: 4px; border-radius: 7px; display: grid; place-items: center; color: var(--ink-2); }

  /* Slim Unified Nav + Pathbar + View Controls */
  .f-nav {
    height: 46px; padding: 0 14px;
    border-bottom: 1px solid var(--hairline);
    display: flex; align-items: center; gap: 8px;
    background: var(--paper);
  }
  .f-path {
    flex: 1; height: 32px; border-radius: 8px;
    background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
    padding: 0 10px; display: flex; align-items: center; gap: 6px;
    font-size: 12.5px; color: var(--ink-2);
  }
  .f-path em { font-style: normal; color: var(--ink-3); }
  .f-path b { color: var(--ink); font-weight: 630; }

  .f-body { flex: 1; display: flex; min-height: 0; }
  .f-list-pane { flex: 1; display: flex; flex-direction: column; min-width: 0; }

  /* Editorial Git Project Strip (flat top-ruled strip, NOT a bulky boxed card!) */
  .f-git {
    padding: 12px 20px;
    background: var(--paper-raised);
    border-bottom: 1px solid var(--hairline);
    display: flex; align-items: center; gap: 12px;
  }
  .f-git-ico {
    width: 32px; height: 32px; border-radius: 8px;
    background: var(--accent-soft); color: var(--accent-text);
    display: grid; place-items: center; flex: none;
  }
  .f-git-meta { display: flex; flex-direction: column; gap: 1px; }
  .f-git-top { display: flex; align-items: center; gap: 8px; }
  .f-git-name { font-size: 13.5px; font-weight: 640; color: var(--ink); }
  .f-branch {
    font-family: "JetBrains Mono", monospace; font-size: 11px; font-weight: 560;
    padding: 1px 7px; border-radius: 6px;
    background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
    color: var(--ink-2); display: inline-flex; align-items: center; gap: 4px;
  }
  .f-git-sub { font-size: 11.5px; color: var(--ink-3); }
  .f-git-acts { margin-left: auto; display: flex; align-items: center; gap: 6px; }
  .f-gbtn {
    height: 30px; padding: 0 10px; border-radius: 7px;
    background: var(--paper); box-shadow: inset 0 0 0 1px var(--hairline-strong);
    display: inline-flex; align-items: center; gap: 6px;
    font-size: 12px; font-weight: 560; color: var(--ink);
  }

  /* Borderless Editorial Table */
  .f-thead {
    height: 34px; padding: 0 20px;
    border-bottom: 1px solid var(--hairline);
    display: grid; grid-template-columns: 1fr 72px 86px 112px; align-items: center;
    font-size: 10.5px; font-weight: 650; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-3);
  }
  .f-rows { flex: 1; padding: 6px 10px; display: flex; flex-direction: column; gap: 1px; }
  .f-row {
    position: relative;
    height: 37px; padding: 0 10px; border-radius: 8px;
    display: grid; grid-template-columns: 1fr 72px 86px 112px; align-items: center;
    font-size: 13px; color: var(--ink);
  }
  .f-row.sel { background: var(--accent-soft); }
  .f-row.sel::before {
    content: ""; position: absolute; left: 0; top: 6px; bottom: 6px; width: 2.5px;
    border-radius: 2px; background: var(--accent);
  }
  .f-row.ign { opacity: 0.52; }
  .f-cname { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .f-cname b { font-weight: 560; }
  .f-row.sel .f-cname b { font-weight: 630; color: var(--ink); }
  .f-note { font-size: 11.5px; color: var(--ink-3); }
  .f-gitb {
    width: 20px; height: 20px; border-radius: 5px;
    font-family: "JetBrains Mono", monospace; font-size: 10.5px; font-weight: 680;
    display: grid; place-items: center;
  }
  .f-gitb.m { background: var(--warn-soft); color: var(--warn-text); }
  .f-gitb.a { background: var(--ok-soft); color: var(--ok-text); }
  .f-gitdot { display: inline-block; width: 6px; height: 6px; border-radius: 99px; background: var(--warn); margin-left: 7px; vertical-align: middle; }
  .f-size { font-size: 12px; color: var(--ink-2); text-align: right; padding-right: 12px; }
  .f-mod { font-size: 12px; color: var(--ink-3); text-align: right; }

  .f-foot {
    height: 34px; padding: 0 20px;
    border-top: 1px solid var(--hairline);
    display: flex; align-items: center; justify-content: space-between;
    font-size: 11.5px; color: var(--ink-3);
  }

  /* Refined Details Pane */
  .f-det {
    width: 292px; flex: none;
    background: var(--paper-raised);
    border-left: 1px solid var(--hairline);
    padding: 18px;
    display: flex; flex-direction: column; gap: 16px;
  }
  .f-prev {
    border-radius: 10px; background: #FFFFFF;
    box-shadow: 0 0 0 1px var(--hairline), 0 2px 6px rgba(15,26,20,0.04);
    padding: 14px 16px; font-size: 11.5px; line-height: 1.5; color: var(--ink-2);
  }
  .f-prev h4 { font-size: 15px; font-weight: 680; color: var(--ink); margin-bottom: 6px; }
  .f-prev ul { padding-left: 15px; margin: 6px 0 8px; }
  .f-prev code {
    display: block; padding: 6px 9px; border-radius: 6px;
    background: var(--paper); font-family: "JetBrains Mono", monospace; font-size: 10.5px; color: var(--ink);
  }
  .f-diff {
    border-radius: 9px; background: var(--paper);
    box-shadow: inset 0 0 0 1px var(--hairline);
    padding: 10px 12px; display: flex; flex-direction: column; gap: 7px;
  }
  .f-diff-h { display: flex; align-items: center; gap: 7px; font-size: 12px; font-weight: 590; color: var(--ink); }
  .f-diff-code { font-family: "JetBrains Mono", monospace; font-size: 11px; line-height: 1.55; }
  .f-kv { display: grid; grid-template-columns: 78px 1fr; row-gap: 7px; font-size: 12px; padding-top: 12px; border-top: 1px solid var(--hairline); }
  .f-kv span:nth-child(odd) { color: var(--ink-3); }
  .f-kv span:nth-child(even) { color: var(--ink); font-weight: 500; }

  .disk-mini { margin: 2px 12px 6px; height: 3px; border-radius: 3px; background: var(--fill-2); overflow: hidden; }
  .disk-mini i { display: block; width: 58%; height: 100%; background: var(--ok); }
  `;

  const fileRows = [
    { kind: 'dir', name: '.github', note: '', git: '', size: '3 items', mod: '9 Dec' },
    { kind: 'dir', name: 'crates', note: '2 changed inside', git: 'dot', size: '14 items', mod: 'Today, 07:40' },
    { kind: 'dir', name: 'design', note: '1 changed inside', git: 'dot', size: '9 items', mod: 'Today, 08:02' },
    { kind: 'dir', name: 'docs', note: '', git: '', size: '31 items', mod: 'Yesterday' },
    { kind: 'dir', name: 'image', note: '', git: '', size: '12 items', mod: '10 Dec' },
    { kind: 'dir', name: 'target', note: 'ignored · build output', git: '', size: '18.2 GB', mod: 'Today, 08:13', ign: true },
    { kind: 'file', name: 'Cargo.toml', note: '', git: 'M', size: '1.2 KB', mod: 'Today, 07:40' },
    { kind: 'file', name: 'Cargo.lock', note: '', git: '', size: '96 KB', mod: 'Today, 07:40' },
    { kind: 'doc', name: 'README.md', note: '', git: 'M', size: '8.4 KB', mod: 'Today, 08:02', sel: true },
    { kind: 'doc', name: 'CONTRIBUTING.md', note: '', git: '', size: '3.1 KB', mod: '28 Nov' },
    { kind: 'file', name: 'Justfile', note: '', git: 'A', size: '640 B', mod: 'Today, 07:58' },
    { kind: 'file', name: '.gitignore', note: '', git: '', size: '212 B', mod: '4 Nov' },
  ];

  const rowsHtml = fileRows.map(r => {
    const ic = r.kind === 'dir'
      ? linenFolder(false, 18)
      : r.kind === 'doc'
        ? `<span style="color:var(--g-fen)">${ico('fileText', 16, 1.65)}</span>`
        : `<span style="color:var(--ink-2)">${ico('fileCode', 16, 1.65)}</span>`;
    const gitEl = r.git === 'dot'
      ? '<span class="f-gitdot"></span>'
      : r.git === 'M'
        ? '<span class="f-gitb m">M</span>'
        : r.git === 'A'
          ? '<span class="f-gitb a">A</span>'
          : '';
    return `<div class="f-row ${r.sel ? 'sel' : ''} ${r.ign ? 'ign' : ''}">
      <div class="f-cname">${ic}<b>${r.name}</b>${r.note ? `<span class="f-note">${r.note}</span>` : ''}</div>
      <div>${gitEl}</div>
      <div class="f-size num">${r.size}</div>
      <div class="f-mod num">${r.mod}</div>
    </div>`;
  }).join('');

  const body = `
    ${fenWallpaper('dawn', 1440, 900, 11)}

    <div class="win active app-frame">
      <div class="split">
        <div class="side" style="width:218px">
          <div style="display:flex;align-items:center;gap:8px;padding:6px 10px 12px">
            ${appIcon('files', 20)}
            <span style="font-weight:650;font-size:14px;color:var(--ink)">Files</span>
            <span style="margin-left:auto;color:var(--ink-3)">${ico('plus', 15)}</span>
          </div>
          <div class="srow">${ico('home', 14)} Home</div>
          <div class="srow">${ico('clock', 14)} Recents</div>
          <div class="srow">${ico('star', 14)} Starred</div>
          <div class="srow on">${ico('folder', 14)} Projects</div>
          <div class="srow">${ico('download', 14)} Downloads</div>
          <div class="srow">${ico('image', 14)} Pictures</div>

          <div class="side-cap">Groves</div>
          <div class="srow"><span class="gmono" style="background:var(--g-ochre)">U</span> work <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-fen)">F</span> rust <span class="gdot run" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-slate)">A</span> sandbox <span class="gdot stop" style="margin-left:auto"></span></div>
          <div class="srow"><span class="gmono" style="background:var(--g-clay)">D</span> data <span class="gdot run" style="margin-left:auto"></span></div>

          <div class="side-cap">Devices</div>
          <div class="srow">${ico('laptop', 14)} This laptop <span class="tail num">212 GB</span></div>
          <div class="disk-mini"><i></i></div>
          <div class="srow">${ico('usb', 14)} KINGSTON</div>

          <div class="side-cap">Network</div>
          <div class="srow">${ico('server', 14)} nas · Photos</div>
          <div class="srow" style="color:var(--ink-3)">${ico('plus', 14)} Connect to server…</div>

          <div style="margin-top:auto;padding-top:8px;border-top:1px solid var(--hairline)">
            <div class="srow">${ico('trash', 14)} Trash <span class="tail num">12</span></div>
          </div>
        </div>

        <div class="f-right">
          <!-- Unified Tab Bar + Window Controls -->
          <div class="f-tabbar">
            <div class="f-tab on">${ico('folder', 13)} <span>alder</span> <span class="tx">×</span></div>
            <div class="f-tab">${ico('download', 13)} <span>Downloads</span></div>
            <div class="f-tab"><span class="gmono" style="background:var(--g-fen);width:15px;height:15px;font-size:8.5px">F</span> <span>rust</span></div>
            <div class="f-tab-plus">${ico('plus', 14)}</div>
            <div style="margin-left:auto;margin-bottom:6px">${winControls()}</div>
          </div>

          <!-- Slim Nav + Pathbar -->
          <div class="f-nav">
            <div class="tool">${ico('chevLeft', 15)}</div>
            <div class="tool" style="opacity:0.4">${ico('chevRight', 15)}</div>
            <div class="f-path">
              ${ico('home', 14)} <span>Home</span> <em>›</em> <span>Projects</span> <em>›</em> <b>alder</b>
            </div>
            <div class="tool">${ico('search', 15)}</div>
            <div class="seg" style="padding:2px">
              <span style="height:24px;padding:0 8px">${ico('grid', 13)}</span>
              <span class="on" style="height:24px;padding:0 8px">${ico('list', 13)}</span>
            </div>
            <div class="tool on">${ico('panelRight', 15)}</div>
            <div class="tool">${ico('menu', 15)}</div>
          </div>

          <div class="f-body">
            <div class="f-list-pane">
              <!-- Editorial Git Strip -->
              <div class="f-git">
                <div class="f-git-ico">${ico('gitBranch', 16, 1.75)}</div>
                <div class="f-git-meta">
                  <div class="f-git-top">
                    <span class="f-git-name">alder</span>
                    <span class="f-branch">main · ↑2</span>
                  </div>
                  <div class="f-git-sub num">4 changed, 1 new · last commit 2 hours ago</div>
                </div>
                <div class="f-git-acts">
                  <div class="f-gbtn">${ico('terminal', 13)} Terminal</div>
                  <div class="f-gbtn">${ico('code', 13)} VS Code</div>
                  <div class="f-gbtn">
                    <span class="gmono" style="background:var(--g-fen);width:16px;height:16px;font-size:9px">F</span>
                    <span>rust</span>
                    <span style="color:var(--ink-3)">${ico('chevDown', 12)}</span>
                  </div>
                </div>
              </div>

              <div class="f-thead">
                <span>Name ↑</span><span>Git</span><span style="text-align:right;padding-right:12px">Size</span><span style="text-align:right">Modified</span>
              </div>
              <div class="f-rows">${rowsHtml}</div>
              <div class="f-foot num">
                <span>6 folders, 6 files · 4 changed, 1 new</span>
                <span>"README.md" selected · 8.4 KB</span>
              </div>
            </div>

            <!-- Refined Details Pane -->
            <div class="f-det">
              <div class="f-prev">
                <h4>Alder</h4>
                <p>A calm Linux desktop on Fedora bootc: KWin, a GTK 4 shell written in Rust, and groves for development.</p>
                <div style="font-weight:640;color:var(--ink);margin-top:8px">Status</div>
                <ul>
                  <li>Phase 0: image boots &amp; updates</li>
                  <li>M1: taskbar, launcher &amp; frost</li>
                  <li>Groves before 1.0</li>
                </ul>
                <code>just image &amp;&amp; just vm</code>
              </div>

              <div>
                <div style="font-size:15px;font-weight:640;color:var(--ink)">README.md</div>
                <div style="font-size:12px;color:var(--ink-3);margin-top:2px" class="num">Markdown document · 8.4 KB</div>
              </div>

              <div style="display:flex;align-items:center;gap:6px">
                <div class="btn primary" style="flex:1;justify-content:center">${ico('fileText', 14)} Open in Editor</div>
                <div class="tool" style="background:var(--fill-1)">${ico('star', 14)}</div>
                <div class="tool" style="background:var(--fill-1)">${ico('share', 14)}</div>
                <div class="tool" style="background:var(--fill-1)">${ico('more', 15)}</div>
              </div>

              <div class="f-diff">
                <div class="f-diff-h">
                  <span class="f-gitb m">M</span>
                  <span>Changed, not committed</span>
                  <span class="num" style="margin-left:auto;font-size:11px"><b style="color:var(--ok-text)">+12</b> <b style="color:var(--danger-text)">-3</b></span>
                </div>
                <div class="f-diff-code">
                  <div style="color:var(--ok-text)">+ - M1: taskbar, launcher &amp; frost</div>
                  <div style="color:var(--danger-text)">- - M1: the shell</div>
                </div>
              </div>

              <div class="f-kv num">
                <span>Modified</span><span>Today, 08:02</span>
                <span>Created</span><span>2 Nov 2026</span>
                <span>Where</span><span class="mono" style="font-size:11.5px">~/Projects/alder</span>
                <span>Opens with</span><span>Alder Editor</span>
                <span>Access</span><span>Read &amp; write</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  `;

  return pageWrap({ w: 1440, h: 900, theme: 'theme-light', extraCss, body });
}

// =========================================================================
// 05: ALDER SETTINGS -> SYSTEM UPDATES DARK (Calm Top-Ruled Cards + Segmented Controls)
// =========================================================================
function buildSettingsUpdatesDark() {
  const extraCss = `
  .app-frame { position: relative; left: 44px; top: 44px; width: 1352px; height: 812px; }
  .st-main { flex: 1; display: flex; flex-direction: column; min-width: 0; background: var(--paper); }
  .st-head {
    height: 54px; padding: 0 18px 0 28px;
    border-bottom: 1px solid var(--hairline);
    display: flex; align-items: center; gap: 10px;
  }
  .st-title { font-size: 16.5px; font-weight: 630; letter-spacing: -0.012em; color: var(--ink); }
  .st-scroll { flex: 1; padding: 20px 36px 26px; display: flex; justify-content: center; overflow: hidden; }
  .st-clamp { width: 100%; max-width: 748px; display: flex; flex-direction: column; gap: 18px; }

  /* Top-Ruled Reboot-Ready Hero Card (Cadence-v2 editorial discipline) */
  .upd-hero {
    position: relative;
    border-radius: 12px;
    background: var(--paper-raised);
    box-shadow: inset 0 0 0 1px var(--hairline-strong), 0 8px 26px -8px rgba(0,0,0,0.42);
    padding: 20px 22px;
    display: flex; align-items: center; gap: 18px;
    overflow: hidden;
  }
  .upd-hero::before {
    content: ""; position: absolute; left: 0; right: 0; top: 0; height: 2px;
    background: var(--accent);
  }
  .upd-mark {
    width: 48px; height: 48px; border-radius: 11px; flex: none;
    background: #1D352A;
    box-shadow: inset 0 0 0 1px rgba(156, 195, 172, 0.22);
    display: grid; place-items: center;
  }
  .upd-copy { flex: 1; min-width: 0; }
  .upd-copy h2 { font-size: 16px; font-weight: 640; color: var(--ink); letter-spacing: -0.012em; }
  .upd-copy p { font-size: 12.5px; color: var(--ink-2); margin-top: 3px; line-height: 1.45; }
  .upd-acts { display: flex; align-items: center; gap: 8px; flex: none; }

  /* Calm Hairline Settings Section */
  .st-grp { display: flex; flex-direction: column; gap: 8px; }
  .st-grp-h {
    font-size: 11px; font-weight: 640; letter-spacing: 0.065em; text-transform: uppercase;
    color: var(--ink-3); padding: 0 4px;
    display: flex; align-items: center; justify-content: space-between;
  }
  .st-card {
    border-radius: 12px;
    background: #252320;
    box-shadow: inset 0 0 0 1px var(--hairline);
    overflow: hidden;
  }
  .st-row {
    min-height: 52px; padding: 11px 18px;
    border-top: 1px solid var(--hairline);
    display: flex; align-items: center; gap: 14px;
  }
  .st-row:first-child { border-top: 0; }
  .st-rico {
    width: 30px; height: 30px; border-radius: 7px; flex: none;
    background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
    display: grid; place-items: center; color: var(--ink-2);
  }
  .st-rcopy { flex: 1; min-width: 0; }
  .st-rtitle { font-size: 13.5px; font-weight: 560; color: var(--ink); }
  .st-rsub { font-size: 12px; color: var(--ink-3); margin-top: 1px; }
  .st-tag {
    font-family: "JetBrains Mono", monospace; font-size: 10.5px; color: var(--ink-3);
    padding: 2px 7px; border-radius: 5px;
    background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
  }

  /* Deployment Rows */
  .dep-ver { width: 76px; font-family: "JetBrains Mono", monospace; font-size: 13px; font-weight: 630; color: var(--ink); flex: none; }
  .dep-pill {
    height: 23px; padding: 0 9px; border-radius: 99px;
    display: inline-flex; align-items: center; gap: 6px;
    font-size: 11.5px; font-weight: 590;
  }
  .dep-pill.next { background: var(--accent-soft); color: var(--accent-text); box-shadow: inset 0 0 0 1px var(--accent-border); }
  .dep-pill.run { background: var(--ok-soft); color: var(--ok-text); }
  .dep-dot { width: 5.5px; height: 5.5px; border-radius: 99px; background: currentColor; }
  `;

  const body = `
    ${fenWallpaper('dusk', 1440, 900, 11)}

    <div class="win active app-frame">
      <div class="split">
        <div class="side" style="width:244px">
          <div style="display:flex;align-items:center;gap:8px;padding:6px 10px 12px">
            <span style="color:var(--ink-3)">${ico('search', 15)}</span>
            <span style="font-weight:650;font-size:14px;color:var(--ink);flex:1;text-align:center">Settings</span>
            <span style="color:var(--ink-3)">${ico('menu', 15)}</span>
          </div>

          <div class="srow">${ico('wifi', 14)} Network</div>
          <div class="srow">${ico('bluetooth', 14)} Bluetooth</div>
          <div class="srow">${ico('monitor', 14)} Displays</div>
          <div class="srow">${ico('volume', 14)} Sound</div>
          <div class="srow">${ico('battery', 14)} Power</div>

          <div class="side-cap">Personalization</div>
          <div class="srow">${ico('palette', 14)} Appearance</div>
          <div class="srow">${ico('dock', 14)} Desk &amp; Taskbar</div>
          <div class="srow">${ico('bell', 14)} Notifications</div>
          <div class="srow">${ico('keyboard', 14)} Keyboard</div>
          <div class="srow">${ico('mouse', 14)} Mouse &amp; Touchpad</div>

          <div class="side-cap">System</div>
          <div class="srow">${ico('grid', 14)} Apps</div>
          <div class="srow">${ico('shield', 14)} Privacy &amp; Security</div>
          <div class="srow">${ico('archive', 14)} Backup</div>
          <div class="srow on">${ico('refresh', 14)} System Updates <span class="pill-ct num">1</span></div>
          <div class="srow">${ico('cpu', 14)} Firmware</div>
          <div class="srow">${ico('info', 14)} About</div>
        </div>

        <div class="st-main">
          <div class="st-head">
            <div class="st-title">System Updates</div>
            <span style="font-size:12px;color:var(--ink-3);margin-left:6px" class="num">Last checked today at 07:02</span>
            <div style="margin-left:auto;display:flex;align-items:center;gap:8px">
              <div class="btn quiet">${ico('refresh', 14)} Check now</div>
              ${winControls()}
            </div>
          </div>

          <div class="st-scroll">
            <div class="st-clamp">
              <!-- Unobtrusive Top-Ruled Reboot-Ready Card -->
              <div class="upd-hero">
                <div class="upd-mark">${alderMark(26, '#E8F0EB', '#E08A52')}</div>
                <div class="upd-copy">
                  <h2>Alder 26.12.1 is ready</h2>
                  <p>Verified <span class="num">412 MB</span> ostree delta staged in the background. Applies cleanly on your next restart.</p>
                </div>
                <div class="upd-acts">
                  <div class="btn num">Tonight at 02:00</div>
                  <div class="btn primary">Restart and update</div>
                </div>
              </div>

              <!-- What's new -->
              <div class="st-grp">
                <div class="st-grp-h"><span>What's new in 26.12.1</span><span style="text-transform:none;letter-spacing:0;font-weight:500">Release notes ›</span></div>
                <div class="st-card">
                  <div class="st-row">
                    <div class="st-rico">${ico('spark', 15)}</div>
                    <div class="st-rcopy">
                      <div class="st-rtitle">Crisper typography &amp; Warm Charcoal materials</div>
                      <div class="st-rsub">Harmonized 10pt Inter &amp; JetBrains Mono scale, concentric frost radii, and dark specular window rims.</div>
                    </div>
                    <span class="st-tag">materials</span>
                  </div>
                  <div class="st-row">
                    <div class="st-rico">${ico('box', 15)}</div>
                    <div class="st-rcopy">
                      <div class="st-rtitle">Live grove telemetry &amp; taskbar ambient indicator</div>
                      <div class="st-rsub">See active grove context quietly beside the workspace pager, with inline sparklines in Groves.</div>
                    </div>
                    <span class="st-tag">groves</span>
                  </div>
                </div>
              </div>

              <!-- A/B Deployments -->
              <div class="st-grp">
                <div class="st-grp-h"><span>Versions on this computer</span><span style="text-transform:none;letter-spacing:0;font-weight:500">bootc A/B</span></div>
                <div class="st-card">
                  <div class="st-row">
                    <span class="dep-ver num">26.12.1</span>
                    <div class="st-rcopy">
                      <div class="st-rtitle" style="font-weight:500">Ready · applies on next restart</div>
                      <div class="st-rsub mono">sha256:9c4e18f · verified signature</div>
                    </div>
                    <span class="dep-pill next"><i class="dep-dot"></i> Next</span>
                  </div>
                  <div class="st-row">
                    <span class="dep-ver num">26.11.3</span>
                    <div class="st-rcopy">
                      <div class="st-rtitle" style="font-weight:500">Running now · installed 21 November</div>
                      <div class="st-rsub mono">sha256:8a4f2c1 · Fedora 42 base</div>
                    </div>
                    <span class="dep-pill run"><i class="dep-dot"></i> Running</span>
                  </div>
                  <div class="st-row">
                    <span class="dep-ver num" style="color:var(--ink-2)">26.10.2</span>
                    <div class="st-rcopy">
                      <div class="st-rtitle" style="font-weight:480;color:var(--ink-2)">Kept fallback so you can return if needed</div>
                      <div class="st-rsub mono">sha256:3e91b04 · pinned</div>
                    </div>
                    <div class="btn" style="height:28px;padding:0 11px;font-size:12px">Roll back…</div>
                  </div>
                </div>
              </div>

              <!-- Preferences with Cadence-grade Segmented Controls & Switch -->
              <div class="st-grp">
                <div class="st-grp-h"><span>Preferences</span></div>
                <div class="st-card">
                  <div class="st-row">
                    <div class="st-rcopy">
                      <div class="st-rtitle">Release channel</div>
                      <div class="st-rsub">Stable receives verified monthly images and security deltas.</div>
                    </div>
                    <div class="seg">
                      <span class="on">Stable</span>
                      <span>Testing</span>
                    </div>
                  </div>
                  <div class="st-row">
                    <div class="st-rcopy">
                      <div class="st-rtitle">Background downloads</div>
                      <div class="st-rsub">Stage updates quietly while idle; never interrupts active work.</div>
                    </div>
                    <div class="seg">
                      <span class="on">Automatic</span>
                      <span>Notify</span>
                      <span>Manual</span>
                    </div>
                  </div>
                  <div class="st-row">
                    <div class="st-rcopy">
                      <div class="st-rtitle">Pause on metered connections</div>
                      <div class="st-rsub">Wait until connected to unmetered Wi-Fi or wired Ethernet.</div>
                    </div>
                    <div class="switch on"></div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  `;

  return pageWrap({ w: 1440, h: 900, theme: 'theme-dark', extraCss, body });
}

const SCENES = [
  { name: '01-desktop-dark', w: 1728, h: 1080, fn: buildDesktopDark },
  { name: '02-desktop-light', w: 1728, h: 1080, fn: buildDesktopLight },
  { name: '03-groves-dark', w: 1440, h: 900, fn: buildGrovesDark },
  { name: '04-files-light', w: 1440, h: 900, fn: buildFilesLight },
  { name: '05-settings-updates-dark', w: 1440, h: 900, fn: buildSettingsUpdatesDark },
];

fs.mkdirSync(OUT_DIR, { recursive: true });

for (const s of SCENES) {
  const htmlPath = path.join(SRC_DIR, `${s.name}.html`);
  const pngOut = path.join(OUT_DIR, `${s.name}.png`);
  fs.writeFileSync(htmlPath, s.fn());
  execFileSync(CHROME, [
    '--headless',
    '--no-sandbox',
    '--allow-file-access-from-files',
    '--font-render-hinting=none',
    '--force-device-scale-factor=2',
    `--window-size=${s.w},${s.h}`,
    '--hide-scrollbars',
    '--virtual-time-budget=1200',
    `--screenshot=${pngOut}`,
    `file://${htmlPath}`,
  ], { stdio: 'inherit' });
  console.log(`rendered ${s.name}.png (${s.w * 2}x${s.h * 2})`);
}
