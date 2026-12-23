// Files, the Connect to server trust questions. Example data only: Test User's Raspberry Pi and a cloud address. The dialogs are
// Files' own (files2.js), over the Network page the Connect dialog (15n) was opened from; the answers are named by what they do.
(function () {
  const { icon } = Alder, G = Files2;
  const cp = `<span class="btn sm tr-copy">${icon('copy', 14)}Copy</span>`;
  const FP = 'SHA256:q3vN8kT2mZp0aYb6WcX1eJdR7uHf4LsGoVn9iKxB5Ew';
  const FP_OLD = 'SHA256:q3vN8kT2mZp0aYb6WcX1eJdR7uHf4LsGoVn9iKxB5Ew';
  const FP_NEW = 'SHA256:Zt4Ry9HcPw2LbDx7QmNe0UoKa6VsJf1GiXq8YhTn3Cg';
  const facts = (rows) => `<dl class="tr-facts">${rows.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join('')}</dl>`;
  const mono = (s) => `<span class="mono" style="font-size:12.5px">${s}</span>`;

  // 20, 20d: a computer Files has not met. Connect once, or always.
  function newHost() {
    const body = `<div class="tr-head"><span class="tr-ic">${icon('server', 24)}</span><div class="t"><b>Connect to pi.local for the first time?</b>
      <small>Files has not connected to this computer before. Check that the fingerprint below is the one it should have, then choose.</small></div></div>
      ${facts([['Name', 'pi.local'], ['Address', `${mono('192.168.1.24')} · port 22`], ['Kind', 'SSH key, ED25519']])}
      <div class="tr-lab"><span>Fingerprint</span></div>
      <div class="tr-print"><div class="tr-fp"><span class="sel">${FP}</span></div>${cp}</div>
      <div class="tr-ans"><span><b>Connect</b> trusts it for this visit only.</span><span><b>Always trust</b> remembers it, and Files tells you if it ever changes.</span></div>
      <div class="tr-note">${icon('info', 14)}<span>On that computer, ${mono('ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub')} prints the same fingerprint.</span></div>`;
    return G.dlg(540, 'Unknown computer', body, '<span class="btn">Cancel</span><span class="btn">Always trust</span><span class="btn primary">Connect</span>', null);
  }

  // 20b, 20e: the key is not the one Files remembers. Said plainly; no answer is the default and Cancel is the safe one.
  function changedKey() {
    const body = `<div class="tr-head"><span class="tr-ic warn">${icon('shield-alert', 24)}</span><div class="t"><b>The key for pi.local has changed</b>
      <small>Files remembers this computer, and it is now showing a different key.</small></div></div>
      <div class="tr-band">${icon('info', 15)}<span>This often means the computer was reinstalled or its keys were renewed. It can also mean a different computer is answering in its place. If you did not expect a change, cancel and ask whoever looks after it.</span></div>
      ${facts([['Name', 'pi.local'], ['Address', `${mono('192.168.1.24')} · port 22`]])}
      <div class="tr-lab"><span>What Files remembers</span><span class="when">first seen 14 October 2026</span></div>
      <div class="tr-print"><div class="tr-fp was">${FP_OLD}</div></div>
      <div class="tr-lab"><span>What it shows now</span></div>
      <div class="tr-print"><div class="tr-fp now">${FP_NEW}</div>${cp}</div>`;
    return G.dlg(540, 'Computer key changed', body, '<span class="btn">Connect once</span><span class="btn">Replace the saved key</span><span style="flex:1"></span><span class="btn">Cancel</span>', null);
  }

  // 20c, 20f: a certificate nobody Files trusts signed.
  function certificate() {
    const body = `<div class="tr-head"><span class="tr-ic">${icon('lock', 24)}</span><div class="t"><b>Files cannot check cloud.example.org</b>
      <small>Its certificate was not signed by anyone this computer trusts, so it may not be who it says it is.</small></div></div>
      ${facts([['Says it is', 'cloud.example.org'], ['Signed by', 'cloud.example.org<small>It signed its own certificate.</small>'], ['Valid until', '3 March 2027'], ['Address', `${mono('203.0.113.8')} · port 443`]])}
      <div class="tr-lab"><span>Fingerprint</span></div>
      <div class="tr-print"><div class="tr-fp">${FP_NEW}</div>${cp}</div>
      <div class="tr-ans"><span><b>Connect</b> trusts it for this visit only.</span><span><b>Always trust</b> remembers this certificate, and Files tells you if it changes.</span></div>`;
    return G.dlg(540, 'Certificate not trusted', body, '<span class="btn">Cancel</span><span class="btn">Always trust</span><span class="btn primary">Connect</span>', null);
  }

  window.Trust = { newHost, changedKey, certificate };
})();
