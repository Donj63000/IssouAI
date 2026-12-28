'use strict';
const $=s=>document.querySelector(s), $$=s=>Array.from(document.querySelectorAll(s));
const send=(action,data={})=>window.ipc.postMessage(JSON.stringify({...data,action}));
const el=(tag,cls='',text)=>{const a=document.createElement(tag); if(cls)a.className=cls;if(text!==undefined)a.textContent=text;return a};
const glyphs={
 min:'M4 12h16',max:'M5 5h14v14H5z',close:'M5 5l14 14m0-14L5 19',
 left:'M14 5l-7 7 7 7',right:'M10 5l7 7-7 7',down:'M5 9l7 7 7-7',up:'M5 15l7-7 7 7',
 plus:'M12 4v16M4 12h16',arrow:'M3 12h17M13 5l7 7-7 7',check:'M4 12l5 5L20 6',
 notice:'M12 8v5m0 3v.1M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z',
 folder:'M2 6a2 2 0 0 1 2-2h6l2 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z',
 file:'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M8 13h8m-8 4h6',
 pause:'M7 5v14m10-14v14',play:'M6 4l14 8-14 8z',
 download:'M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4',
 retry:'M3 11a9 9 0 1 1 2 7M3 4v7h7',
 shield:'M12 2c-2.5 2-5 3-9 4v5c0 5 3 8 9 11 6-3 9-6 9-11V6c-4-1-6.5-2-9-4ZM8 12l3 3 5-6',
 bolt:'M13 2 3 14h8l-1 8 11-13h-9z',
};
function icon(key){
 const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
 svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('class','icon');svg.setAttribute('aria-hidden','true');
 const path=document.createElementNS(svg.namespaceURI,'path');path.setAttribute('d',glyphs[key]||'');svg.append(path);return svg
}
function button(key,label,click,cls='icon-btn',show=false){
 const b=el('button',cls);b.type='button';b.setAttribute('aria-label',label);b.title=label;
 if(key)b.append(icon(key));if(show)b.append(el('span','',label));b.onclick=click;return b
}
function icons(root=document){root.querySelectorAll('[data-icon]').forEach(x=>{x.prepend(icon(x.dataset.icon));x.removeAttribute('data-icon')})}
let toastTimer;
function toast(message){const t=$('#toast');t.hidden=false;t.textContent=message;clearTimeout(toastTimer);toastTimer=setTimeout(()=>t.hidden=true,7000)}
function windowChrome(){
 const bar=el('div','window-buttons');document.body.append(bar);
 for(let [key,label] of [['min','Réduire'],['max','Agrandir ou restaurer'],['close','Fermer']]){
  bar.append(button(key,label,()=>send(key),key))
 }
 for(let side of ['n','s','e','w','ne','nw','se','sw']){
  const edge=el('div','resize');edge.style.cursor=side+'-resize';
  if(side.includes('n'))edge.style.top='0';if(side.includes('s'))edge.style.bottom='0';
  if(side.includes('w'))edge.style.left='0';if(side.includes('e'))edge.style.right='0';
  edge.style.width=side.length>1?'9px':/[ns]/.test(side)?'100%':'5px';
  edge.style.height=side.length>1?'9px':/[we]/.test(side)?'100%':'5px';
  edge.onmousedown=e=>{if(!e.button)send('resize',{side})};document.body.append(edge)
 }
 const dragging=e=>!e.button&&e.target.closest('[data-drag]')&&!e.target.closest('button,input,textarea,a,select');
 addEventListener('mousedown',e=>{if(dragging(e))send(e.detail===2?'max':'drag')});
 addEventListener('dragover',e=>e.preventDefault());addEventListener('drop',e=>e.preventDefault());
 addEventListener('contextmenu',e=>{if(!e.target.closest('input,textarea,.selectable'))e.preventDefault()});
 const t=el('div');t.id='toast';t.hidden=true;t.setAttribute('role','status');document.body.append(t);
 icons();
}
function humanSize(bytes){
 if(!bytes)return '0 octet';
 const i=Math.min(3,Math.floor(Math.log(bytes)/Math.log(1000)));
 return (bytes/1000**i).toLocaleString('fr-FR',{maximumFractionDigits:i===3?2:1})+' '+['o','ko','Mo','Go'][i];
}
