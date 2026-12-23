// The lock screen and the login screen. Example data only: Test User. Both are one set of parts (clock, avatar, card, field,
// message, chips); the login screen adds the session and power controls and, with several people, a row of them.
(function () {
  const { icon } = Alder;
  const NAME = 'Test User';
  const ava = (l = 'T', cls = '') => `<span class="lk-ava ${cls}">${l}</span>`;
  const clock = () => `<div class="lk-clock"><div class="t">08:14</div><div class="d">Thursday 10 December</div></div>`;
  const chip = (ic, label) => `<span class="lk-chip">${icon(ic, 16, 2)}${label}</span>`;
  const round = (ic) => `<span class="lk-round">${icon(ic, 19, 1.9)}</span>`;
  const msg = (kind, text) => `<div class="lk-msg ${kind || ''}">${kind === 'err' ? icon('circle-alert', 15, 2) : kind === 'warn' ? icon('triangle-alert', 15, 2) : ''}<span>${text}</span></div>`;

  // The card, by state: 'idle', 'typing', 'checking', 'wrong', 'caps'
  function card(state = 'idle', o = {}) {
    const dots = state === 'wrong' ? '••••••••' : state === 'caps' ? '•••' : '•••••••••';
    const typed = state !== 'idle';
    const fld = typed ? `<span class="lk-fld ${state === 'wrong' ? 'bad' : 'live'}"><span class="dots">${dots}</span>${state === 'checking' || state === 'wrong' ? '' : '<span class="caret"></span>'}<span class="eye">${icon('eye', 17, 1.8)}</span></span>`
      : `<span class="lk-fld live">Password<span class="caret" style="margin-left:-76px"></span></span>`;
    const go = state === 'checking' ? `<span class="lk-go dis">${icon('refresh-cw', 18, 2)}</span>` : `<span class="lk-go ${typed ? '' : 'dis'}">${icon('arrow-right', 19, 2.2)}</span>`;
    const m = { idle: msg('', 'Type your password to unlock.'), typing: msg('', 'Press Enter to unlock.'), checking: msg('', 'Checking…'),
      wrong: msg('err', 'That password is not right. Try again.'), caps: msg('warn', 'Caps Lock is on.') }[state];
    return `<div class="lk-card">${ava(o.letter || 'T')}<div class="lk-name">${o.name || NAME}</div><div class="lk-row">${fld}${go}</div>${m}</div>`;
  }

  // 19, 19b: the lock screen
  function lock(state = 'idle', o = {}) {
    return `<div class="lk"><div class="lk-scrim"></div>${clock()}${card(state)}
      <div class="lk-dock"><span style="flex:1"></span>${o.layouts ? chip('keyboard', 'English (US)') : ''}</div></div>`;
  }

  // 19c, 19d: the login screen
  function login(state = 'idle', o = {}) {
    const people = o.people ? `<div class="lk-people">
      <div class="lk-person on">${ava('T')}Test User</div><div class="lk-person">${ava('M', '')}Maya</div><div class="lk-person">${ava('G')}Guest</div></div>` : '';
    return `<div class="lk"><div class="lk-scrim"></div>${clock()}${o.people ? '' : ''}${card(state)}
      <div class="lk-dock">${chip('monitor', 'Alder')}${o.layouts ? chip('keyboard', 'English (US)') : ''}<span style="flex:1"></span>${round('moon')}${round('rotate-cw')}${round('power')}</div>${o.overlay || ''}</div>`;
  }
  const menu = (x, y, bottom, items) => `<div class="lk-menu" style="left:${x}px;${bottom ? 'bottom' : 'top'}:${y}px">${items}</div>`;
  const sessionMenu = () => menu(36, 86, true, `<div class="mi on">${icon('monitor', 17, 1.9)}Alder<span class="ck">${icon('check', 16, 2.4)}</span></div><div class="mi">${icon('terminal', 17, 1.9)}Alder, text only<span class="ck"></span></div>`);
  const powerMenu = () => menu(1728 - 36 - 210, 86, true, `<div class="mi">${icon('moon', 17, 1.9)}Sleep</div><div class="mi">${icon('rotate-cw', 17, 1.9)}Restart</div><div class="mi">${icon('power', 17, 1.9)}Shut down</div>`);
  const layoutMenu = () => menu(150, 86, true, `<div class="mi on">${icon('keyboard', 17, 1.9)}English (US)<span class="ck">${icon('check', 16, 2.4)}</span></div><div class="mi">${icon('keyboard', 17, 1.9)}Arabic</div><div class="mi">${icon('keyboard', 17, 1.9)}German</div>`);

  // A board cell: the card (or a control) on the dimmed wallpaper.
  const stage = (mood, inner) => `<div class="lk-stage theme-${mood === 'dusk' ? 'dark' : 'light'}"><div class="wall">${Alder.wallpaper(mood, 740, 330, 11)}</div><div class="lk-scrim"></div>${inner}</div>`;

  window.Lock = { menu, lock, login, card, sessionMenu, powerMenu, layoutMenu, stage, chip, round, ava, people: () => '' };
})();
