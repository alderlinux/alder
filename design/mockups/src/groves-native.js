// 08j–08m: native window references. The three sample groves match the GTK fixture.
// The older desk scenes use a different catalogue and show more states.
const { icon, appIcon, winControls, distro, DISTROS } = Alder;
const view = document.body.dataset.view;
const focusedName = 'rust-dev';
const empty = view==='first' || view==='new';
const data = [
  {name:'work', mark:'W', dye:'fedora', release:'Fedora 42', image:'fedora-toolbox:42', def:true, updates:12,
    cells:[['4.3 GB'],['12.4%'],['1.6 GB','no limit'],['12 available','checked just now','warn']]},
  {name:'playground',mark:'P',dye:'ubuntu',release:'Ubuntu 24.04',image:'ubuntu:24.04',stopped:true,
    cells:[['—','not measured','unavailable'],['—','stopped','unavailable'],['—','','unavailable'],['Not checked','start to check','stale']]},
  {name:'rust-dev',mark:'R',dye:'arch',release:'Arch Linux',image:'archlinux:latest',
    cells:[['4.8 GB'],['3.1%','of 4 cores'],['2.1 GB','of 8.6 GB'],['Up to date','checked just now']]}
];
const picks=[['ubuntu','Ubuntu 26.04 LTS','apt · long-term support'],['fedora','Fedora 45','dnf · Alder’s own base'],['arch','Arch Linux','pacman · rolling'],['debian','Debian 13','apt · stable'],['opensuse','openSUSE Tumbleweed','zypper · rolling'],['alpine','Alpine 3.21','apk']];
// Alpine uses the same heather tile as Rocky in the older scenes, not its image.
DISTROS.alpine = { letter: 'A', c: DISTROS.rocky.c };
const tile=(g,size)=>distro(g.dye,size).replace(`>${DISTROS[g.dye].letter}</span>`,`>${g.mark}</span>`);
const pill=g=>g.stopped?'<span class="pill">Stopped</span>':'<span class="pill run">Running</span>';
const btn=(name,text,cls='',size=15)=>`<span class="btn ${cls}">${name?icon(name,size):''}${text}</span>`;
const tool=(name,cls='')=>`<span class="tool ${cls}">${icon(name,17)}</span>`;
const sep='<span class="dotsep">·</span>';
function sidebar(){
  const row=(mark,name,on,tail='')=>`<div class="row${on?' on':''}">${mark}<span>${name}</span>${tail?`<span class="tail">${tail}</span>`:''}</div>`;
  return `<aside class="side">
   <div class="brand">${appIcon('groves',22)}Groves</div>
   ${row(icon('layout-grid',16),'All groves',view!=='detail')}
   ${empty?'':`<h6>Groves</h6>${data.map(g=>row(tile(g,18),g.name,view==='detail'&&g===data[2],`<i class="sdot ${g.stopped?'':'run'}"></i>`)).join('')}`}
   <h6>Library</h6>${row(icon('app-window',16),'Exported apps',false,empty?'':'0')}${row(icon('layers',16),'Images',false,empty?'':'0')}
   <div class="row storage">${icon('hard-drive',16)}<div>Grove storage<div class="gauge"><i style="width:${empty?0:100*9.1/1309.1}%"></i></div><div class="num">${empty?'Nothing yet':'9.1 GB'} · 1.3 TB free</div></div></div>
  </aside>`;
}
function header(){
  const crumb=`${tool('chevron-left')}<div class="crumbs"><span>All groves</span>${icon('chevron-right',12)}<span class="cur">rust-dev</span></div>`;
  return `<header class="head gv-head">${view==='detail'?crumb:'<h2>All groves</h2>'}<div class="space"></div>
    ${empty?'':tool('search')+btn('refresh-cw','Update all','',14)+btn('plus','New grove')}<i class="vline"></i>${winControls()}</header>`;
}
function footer(){
  return `<footer class="gv-foot num">${empty?'No groves yet':`<span>3 groves</span>${sep}<span>2 running</span>${sep}<span>12 updates in work</span>`}</footer>`;
}
const keys=['Disk','CPU','Memory','Updates'];
const opens=active=>btn('square-terminal','Open terminal',active?'primary':'')+btn('code','Open VS Code');
function card(g){
  const here = g.name === focusedName;
  return `<article class="card gv-card${here?' focus':''}">
    <div class="gv-top">${tile(g,44)}<div class="gv-id">
      <div class="gv-name">${g.name}${g.def?`<span class="chip">${icon('star',10,2.2)}Default</span>`:''}</div>
      <div class="gv-sub">${g.release} ${sep} <span class="mono">${g.image}</span></div></div>${pill(g)}</div>
    <div class="gv-stats">${g.cells.map(([value,sub,mode],i)=>`<div class="gv-stat ${mode||''}"><span class="label">${keys[i]}</span><b>${value}</b><small>${sub||''}</small></div>`).join('')}</div>
    <div class="gv-acts">${opens(here)}<div class="space"></div>${g.updates?btn('refresh-cw',`Update<span class="n">${g.updates}</span>`,'',14):''}${tool('ellipsis')}</div>
  </article>`;
}
const choice=([d,title,sub],selected)=>`<div class="d ${selected?'on':''}">${distro(d,34)}<div><b>${title}</b><small>${sub}</small></div>${selected?`<span class="ck">${icon('check',10,3.4)}</span>`:''}</div>`;
const intro='A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools.';
function firstRun(){
 return `<div class="empty"><div class="heroicon">${appIcon('groves',84)}</div>
    <h1>Create your first grove</h1><p>${intro}</p>
    ${btn('plus','New grove','primary',16)}
    <div class="label">Or start with</div>
    <div class="dz">${picks.slice(0,3).map(d=>choice(d,false)).join('')}</div>
    <div class="hint">${icon('terminal',14)}Groves runs on Podman. Boxes you already made with Distrobox show up here too.</div></div>`;
}
const group=(title,items)=>`<section class="grp"><span class="label">${title}</span><div class="list">${items}</div></section>`;
const switcher=on=>`<span class="switch${on?' on':''}"></span>`;
const line=(title,sub,act)=>`<div class="li${sub?'':' tight'}"><div class="t"><b>${title}</b>${sub?`<small>${sub}</small>`:''}</div><div class="r">${act}</div></div>`;
function newSheet(){
 const options=line('Its own home','<span class="mono">~/Groves/work</span>, kept apart from your home',switcher(true))+
   line('Share Projects','<span class="mono">~/Projects</span> is the same folder in every grove',switcher(true))+
   line('Make it the default for new terminal tabs','',switcher(false))+
   line('Limit resources','Off: the grove may use the whole computer',switcher(false));
 return `<div class="sheet-scrim"></div><div class="sheet"><div class="dialogtitle">New grove<span>${icon('x',14,2)}</span></div>
  <div class="muted">${intro}</div>
  <section class="grp"><span class="label">Distribution</span>
    <div class="dz">${picks.map((d,i)=>choice(d,i===0)).join('')}</div>
    <div class="custom">${icon('layers',14)}Use another image…</div>
  </section>
  <section class="grp"><span class="label">Name</span><div class="entryline"><div class="field">work</div><span class="muted">Lower-case letters, digits and hyphens. It is also the container’s name.</span></div></section>
  ${group('Options', options)}
  <div class="sheetfooter"><span class="muted">${icon('download',14)}</span><span class="mono muted">quay.io/toolbx/ubuntu-toolbox:26.04</span><div class="space"></div>${btn('','Cancel')}${btn('','Create grove','primary')}</div>
 </div>`;
}
function detail(){
 const g=data[2];
 const stat=(key,value,sub)=>`<div class="card gv-tile"><span class="label">${key}</span><div class="v">${value}</div><div class="ft">${sub}</div></div>`;
 const kv=(k,v,end='')=>`<div class="li tight"><span class="k">${k}</span><div class="t">${v}</div>${end?`<div class="r">${end}</div>`:''}</div>`;
 const details=kv('Base image','<span class="mono">docker.io/library/archlinux:latest</span>')+kv('Home','Its own')+kv('Projects','<span class="mono">~/Projects</span> <span class="muted">· shared</span>')+kv('New tabs','Open new terminal tabs here',switcher(false));
 const exported=`<div class="li tight export"><span class="gico">${icon('plus',15)}</span>Export an app or command…<div class="r"><span class="kbd">Ctrl</span><span class="kbd">E</span></div></div>`;
 const maintenance=line('Reset to the base image','Reinstalls Arch Linux. Home and Projects are kept.',btn('','Reset…'))+line('Delete this grove','Removes its packages and settings. Projects are kept.',btn('','Delete…','danger'));
 return `<div class="details">
 <div class="gv-hero">${tile(g,56)}<div class="space"><h1>${g.name}${pill(g)}</h1><div class="muted">${g.release}</div></div>${opens(true)}${btn('circle-stop','Stop')}</div>
 <div class="gv-tiles">${stat('Disk','4.8 GB','')}${stat('CPU','3.1%','Limit: 4 cores')}${stat('Memory','2.1 GB','Limit: 8.6 GB')}${stat('Updates','Up to date','Checked just now')}</div>
 <div class="cols"><div>${group('Exported to this desktop',exported)}${group('Maintenance',maintenance)}</div>${group('Details',details)}</div>
 </div>`;
}
const body = empty? firstRun() : view==='detail' ? detail() : `<div class="gv-grid">${data.map(card).join('')}</div>`;
document.body.innerHTML = `<div class="split">${sidebar()}<main class="main">${header()}<div class="gv-body">${body}</div>${footer()}</main></div>${view==='new'?newSheet():''}`;
