// A Settings page whose file behind it has a mistake, cannot be read, or is managed by another tool, and the notification
// raised once. Example data only. The words are what alder-config's typed reasons are rendered as: no sentence blames the
// person, and each says what still works.
(function () {
  const { icon } = Alder;
  const F = 'appearance.toml';
  const ban = (tone, ic, title, detail, acts) => `<div class="cfg-ban ${tone}"><span class="gico">${icon(ic, 16)}</span>
    <div class="tt"><b>${title}</b><small>${detail}</small></div><div class="acts">${acts.map(a => `<span class="btn sm">${a}</span>`).join('')}</div></div>`;
  const mono = t => `<span class="mono">${t}</span>`;
  const error = () => ban('warn', 'triangle-alert', `${F} has a mistake on line 3`,
    `“orange” is not an accent. Accents are copper, ochre, moss, fen, heather, clay and slate. The accent stays copper and the rest of the file applies. Choose one here to mend it.`,
    ['Open in Editor']);
  const broken = () => ban('err', 'circle-alert', `${F} cannot be read`,
    `Line 7: a table is not closed. Alder keeps the settings it had before the mistake. Nothing on this page can be changed until the file can be read.`,
    ['Open in Editor']);
  const managed = () => ban('lock', 'lock', 'This file is managed by a dotfiles tool',
    `${mono(F)} is a link to ${mono('~/dotfiles/alder/appearance.toml')}, which this account cannot write. Change it there; this page shows what it says.`,
    ['Show in Files']);
  const toast = () => ({ app: 'settings', title: `${F} has a mistake`, body: 'Line 3: “orange” is not an accent. The accent stays copper. Fix the file, or choose an accent in Settings.', actions: ['Open Settings'], when: 'now' });
  window.Cfg = { error, broken, managed, toast, F };
})();
