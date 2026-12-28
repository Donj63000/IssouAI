'use strict';
Object.assign(glyphs,{
 team:'M12 2a3 3 0 1 1 0 6 3 3 0 1 1 0-6Zm-7 13a3 3 0 1 1 0 6 3 3 0 0 1 0-6Zm14 0a3 3 0 1 1 0 6 3 3 0 0 1 0-6ZM10.4 7.7l-4 7.6m7.2-7.6 4 7.6M8 18h8',
 panel:'M5 4v16M18 6l-6 6 6 6',expand:'M3 4h18v16H3zM9 4v16',
 search:'M18 11a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0Zm-2 5 5 5',
 chat:'M21.5 11.5c0 4.7-4.1 8.3-9.4 8.3a11 11 0 0 1-3.6-.6L3 21l1.5-4.5a7.8 7.8 0 0 1-2-5c0-4.6 4.2-8.3 9.6-8.3s9.4 3.7 9.4 8.3z',
 case:'M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2M4 6h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM2 12h20M12 11v3',
 code:'M7 6l-6 6 6 6M17 6l6 6-6 6M14 3l-4 18',
 globe:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM2 12h20M12 2c-5.8 5-5.8 15 0 20 5.8-5 5.8-15 0-20Z',
 brain:'M12 6a3 3 0 0 0-6-.7A4 4 0 0 0 4 12a4 4 0 0 0 2.5 7A3 3 0 0 0 12 18V6a3 3 0 0 1 6-.7 4 4 0 0 1 2 6.7 4 4 0 0 1-2.5 7A3 3 0 0 1 12 18M6 5q0 3 2 3M5 12q2 0 2-2M6.5 19q-.5-2 1.5-3m10-11q0 3-2 3m3 4q-2 0-2-2m.5 9q.5-2-1.5-3',
 send:'M12 20V4m-7 7 7-7 7 7',stop:'M6 6h12v12H6z',
 clip:'M20 11 11 20a6 6 0 1 1-8-8l9-9a4 4 0 1 1 6 6l-9 9a2 2 0 0 1-3-3l8-8',
 gear:'M10 2h4l.7 2.7 2.1 1.2 2.6-.8 2 3.4-1.9 2v3l1.9 2-2 3.4-2.6-.8-2.1 1.2L14 22h-4l-.7-2.7-2.1-1.2-2.6.8-2-3.4 1.9-2v-3l-1.9-2 2-3.4 2.6.8 2.1-1.2zM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0',
 more:'M5 12h.2M12 12h.2M19 12h.2',pin:'M14 3l7 7-3 1-4 4 .5 4.5L5 10l4.5.5 4-4zM10 14l-7 7',
 edit:'M13 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8M18 3l3 3-11 11-4 1 1-4z',
 trash:'M3 6h18M9 6V3h6v3m-10 0 1 15h12l1-15m-9 4v7m4-7v7',
 cube:'M12 2 2.5 7v10l9.5 5 9.5-5V7zM2.5 7l9.5 5 9.5-5M12 12v10',
 copy:'M8 8h13v13H8zM16 8V3H3v13h5',external:'M14 3h7v7M21 3 10 14M9 5H4a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-5',
 spinner:'M21 12a9 9 0 1 1-9-9',circle:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z'
});

const app={thread:'',turns:[],items:[],models:[],prefs:{mode:'chat',web:true,thinking:false,model:'small'},active:null,formats:new Set(),attachments:new Map(),connection:'',pending:false,live:null};
const modes={
 chat:['chat','Chat et recherches','On fait quoi aujourd’hui ?','Écris à Issou…'],
 work:['case','Working','Sur quoi je travaille pour toi ?','Confie-moi une mission, une recherche, un rapport…'],
 dev:['code','Dev','Qu’est-ce qu’on crée ensemble ?','Décris ton projet ou ouvre un dossier…']
};
const input=$('#input'),modal=$('#modal'),popup=$('#popup'),messages=$('#messages'),scrollArea=$('#chat');
let draftTimer,filterTimer,motion=null,searchMode=false,permission=null;
const reduced=matchMedia('(prefers-reduced-motion: reduce)'),narrow=matchMedia('(max-width:930px)');
const activeThread=()=>app.active&&app.active.thread===app.thread;
const available=()=>app.models.find(m=>m.key===app.prefs.model);
const savePrefs=()=>{
 const tuning=app.profiles?.[app.prefs.model];
 if(tuning)Object.assign(app.prefs,{context:tuning.context,cpu:tuning.cpu});
 send('prefs',{prefs:app.prefs})
};
const titleFor=m=>app.models.find(model=>model.key===m)?.name||'Qwen';
function storeDraft(){clearTimeout(draftTimer);send('draft',{thread:app.thread,text:input.value})}
function resizeInput(){
 input.style.height='auto';input.style.height=input.scrollHeight+'px';
 $('#scroll').style.bottom=($('#composerArea').offsetHeight+8)+'px';
 updateScroll();
}
function gotoThread(id,anchor="",direction="around"){
 if(app.pending)return;
 storeDraft();hideMenu();if(modal.open)modal.close();document.body.classList.remove('expanded');
 send('load',{thread:id,anchor,direction})
}
function setMode(mode,save=true){
 if(mode==='planning') { Planning.open();return }
 if(!modes[mode])return;
 app.prefs.mode=mode;document.body.dataset.mode=mode;
 const [key,label,heading,placeholder]=modes[mode];
 $('#welcome').textContent=heading;input.placeholder=placeholder;
 $$('#modes button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.mode===mode)));
 const pic=$('#hero img');
 if(pic.getAttribute('src')!=='/'+mode+'.jpg'){pic.style.animation='none';pic.src='/'+mode+'.jpg';void pic.offsetWidth;pic.style.animation=''}
 $('#headerMode').replaceChildren(button(key,label,modeMenu,'',true));
 $('#exports').hidden=mode!=='work';$('#links').hidden=mode==='chat';
 if(mode==='chat'){app.connection='';app.project='';updateButtons()}
 else updateThinking();
 if(save)savePrefs();
 DevDesk.mode();drawTags();particles();resizeInput();
}
// Le bouton ne s’applique qu’au prochain envoi. Chaque réponse garde le choix
// réellement appliqué par le moteur, même après un changement de préférences.
function updateThinking(){
 const toggle=$('#thinking'),route=$('#thinking .thinking-route');
 const {mode,thinking}=app.prefs;
 const multi=Activity.dispatch(mode,thinking,app.connection);
 toggle.setAttribute('aria-pressed',String(thinking));
 route.hidden=multi===null;
 if(multi!==null)route.querySelector('b').textContent=multi?'Multi-agents':'Direct';
 toggle.dataset.route=multi===null?'single':multi?'team':'direct';
 toggle.title=app.connection?'La connexion 3D garde ses propres demandes d’accord, sans équipe autonome.':
   multi===null?'En Chat, Issou.AI répond seul, même avec le raisonnement.':
   multi?'Multi-agents actif. Les agents se relaient sur le modèle local. Désactive le raisonnement pour une réponse directe.':
   'Mode direct. Active le raisonnement pour faire travailler plusieurs agents sur la même mission.';
 const suffix=multi===null?'':multi?' · Multi-agents':' · Direct';
 toggle.setAttribute('aria-label','Raisonnement'+suffix+'. '+toggle.title)
}
function updateButtons(){
 const model=available();
 $('#model span').textContent=model?.name||'Choisir un modèle';$('#model').classList.toggle('off',!model?.available);
 $('#web').disabled=Boolean(app.connection);
 $('#web').setAttribute('aria-pressed',String(!app.connection&&app.prefs.web));updateThinking();
 $('#web').title=app.connection?'Recherche suspendue pour cette scène locale':app.prefs.web?'Web actif · les demandes d’information sont vérifiées automatiquement via Exa. Cliquer pour désactiver.':'Web coupé · cliquer pour activer la recherche automatique';
 const go=$('#go');go.replaceChildren(icon(app.active?'stop':'send'));go.classList.toggle('stop',Boolean(app.active));
 go.title=app.active?'Arrêter la mission · Échap':'Envoyer · Entrée';go.setAttribute('aria-label',go.title);
 go.disabled=app.opening||app.pending||Boolean(app.active?.stopping);
 $('#running').hidden=!app.active;
 const background=app.active&&(!activeThread()||app.active.other);
 $('#taskbar').hidden=!background;
 if(background)$('#taskbar span').textContent=app.active.label||'Mission en cours';
 $('#attach').disabled=app.pending;
}
function drawTags(){
 MemoryPanel.sync();
 const tags=$('#tags');tags.replaceChildren();
 function tag(label,remove){
   const b=button(null,'Retirer '+label,remove,'tag');b.append(el('span','ellipsis',label),icon('close'));tags.append(b)
 }
 for(const item of app.attachments.get(app.thread)||[]){
   tag(item.name,()=>{send('detach',{id:item.id});app.attachments.set(app.thread,app.attachments.get(app.thread).filter(x=>x.id!==item.id));drawTags()})
 }
 if(app.prefs.mode==='work')for(const f of app.formats)tag(f.toUpperCase(),()=>{app.formats.delete(f);drawTags()});
 if(app.maximum&&!app.connection)tag('Réflexion maximale',()=>{app.maximum=false;drawTags()});
 if(app.connection)tag(app.connectionLabel||app.connection,()=>connectTo(''));
 input.placeholder=app.connection==='atelier'?'Décris la scène à créer dans Blender…':app.connection?'Que veux-tu faire dans cette scène ?':
   DevDesk.project()?'Poursuivre sur ce projet…':modes[app.prefs.mode][3];
 $('#exports').classList.toggle('on',app.formats.size>0);$('#links').classList.toggle('on',!!app.connection);
}
function particles(){
 const animated=Activity.animated(app.prefs,reduced.matches);
 energy.sync(animated,app);
 if(motion!==null)cancelAnimationFrame(motion);
 motion=null;
 const canvas=$('#hero canvas'),ctx=canvas.getContext('2d');const mode=app.prefs.mode;
 canvas.width=canvas.clientWidth;canvas.height=canvas.clientHeight;
 const w=canvas.width,h=canvas.height;
 if(!w||!h||!animated||document.hidden||app.thread)return;
 const motes=Array.from({length:mode==='chat'?21:32},(_,i)=>({x:Math.random(),y:Math.random(),z:Math.random(),p:i*1.7}));
 const hue=mode==='chat'?'#ffbf63':mode==='work'?'#d8c8ff':'#ff6553';let previous=0;
 function frame(now){
   motion=requestAnimationFrame(frame);if(now-previous<40)return;previous=now;
   ctx.clearRect(0,0,w,h);const t=now/1000;ctx.fillStyle=hue;
   for(const m of motes){
     const u=m.x*w,v=m.y*h;
     const x=mode==='chat'?w-((u+(10+26*m.z)*t)%w):u+5*Math.sin(t*.6+m.p);
     const y=mode==='work'?v*.66:mode==='dev'?h-((v+t*(8+m.z*22))%(h*.82)):(v+t*(3+6*m.z)+12*Math.cos(t+m.p)+h)%h;
     ctx.globalAlpha=(.28+.28*Math.sin(t*1.5+m.p))*(.5+m.z*.5);
     ctx.beginPath();ctx.ellipse(x,y,.6+1.6*m.z,.5+.85*m.z,mode==='chat'?-.3:0,0,Math.PI*2);ctx.fill()
   }
 }
 motion=requestAnimationFrame(frame);
}

let menuOrigin=null;
function hideMenu(){popup.hidden=true;menuOrigin=null}
function menu(anchor,items,label=''){
 if(menuOrigin===anchor&&!popup.hidden){hideMenu();return}
 popup.replaceChildren();popup.hidden=false;menuOrigin=anchor;
 if(label)popup.append(el('small','',label));
 for(const [key,title,handler,extra] of items){
   const b=button(key,title,()=>{hideMenu();handler()},extra||'',true);popup.append(b)
 }
 const r=anchor.getBoundingClientRect();
 const left=Math.max(9,Math.min(r.left,innerWidth-popup.offsetWidth-12));
 const top=r.bottom+popup.offsetHeight+12<innerHeight?r.bottom+6:Math.max(8,r.top-popup.offsetHeight-7);
 popup.style.left=left+'px';popup.style.top=top+'px';
 popup.querySelector('button')?.focus()
}
function modeMenu(){menu($('#headerMode button'),[...Object.entries(modes).map(([m,[key,label]])=>[key,label,()=>setMode(m),app.prefs.mode===m?'selected':'']),['calendar','Planning',()=>Planning.open()]])}
function modelMenu(){
 const choices=app.models.filter(m=>m.available).map(m=>[m.key===app.prefs.model?'check':'circle',m.name,()=>{
    app.prefs.model=m.key;savePrefs();updateButtons()
 },m.key===app.prefs.model?'selected':'']);
 choices.push(['gear','Gérer les modèles',preferences]);menu($('#model'),choices,'Modèles sur ce PC')
}
function exportsMenu(anchor=$('#exports')){
 menu(anchor,[['pdf','PDF'],['html','HTML'],['md','Markdown']].map(([key,title])=>[app.formats.has(key)?'check':'file',title,()=>{
    if(app.formats.has(key))app.formats.delete(key);else app.formats.add(key);
    drawTags();input.focus()
 },app.formats.has(key)?'selected':'']),'Formats à fournir')
}
function moreMenu(){
 const items=[['clip','Joindre un fichier texte',()=>send('attach',{thread:app.thread})],['cube','Blender et Unreal Editor',()=>send('connections')]];
 if(!app.connection)items.push([app.maximum?'check':'brain','Réflexion maximale pour ce message',()=>{
    app.maximum=!app.maximum;drawTags();input.focus()
 }]);
 if(app.prefs.mode==='dev'&&!app.connection)items.unshift(['folder','Projet et code',()=>DevDesk.visible(true)]);
 if(app.prefs.mode==='work')items.push(['file','Formats à fournir',()=>exportsMenu($('#more'))]);
 items.push(['notebook','Mémoire permanente',MemoryPanel.choose],['gear','Paramètres',preferences]);menu($('#more'),items)
}
function dialog(title,large=false){
 hideMenu();searchMode=false;modal.classList.toggle('wide',large);
 $('#modal h2').textContent=title;const inside=$('#modal .inside');inside.onkeydown=null;inside.replaceChildren();
 if(!modal.open)modal.showModal();return inside
}
function actionRow(root,arr){
 const bar=el('div','actions');
 for(const [text,handler,cls] of arr)bar.append(button(null,text,handler,cls||'secondary',true));
 root.append(bar);
}
function choice(title,detail,onYes,label='Continuer'){
 const box=dialog(title);box.append(el('p','',detail));actionRow(box,[['Annuler',()=>modal.close()],[label,()=>{modal.close();onYes()},'primary']])
}
function updateSidebar(){
 document.body.classList.toggle('collapsed',Boolean(app.prefs.collapsed&&!narrow.matches));
 document.body.classList.toggle('reduce',!Activity.animated(app.prefs,reduced.matches));
 DevDesk.layout();
 // J’applique la pause immédiatement, même si la WebView diffère la prochaine image.
 particles();
 app.active?.panel?.sync()
}
function preferences(){
 const box=ProfilePanel.open(dialog('Paramètres',true));
 const heading=t=>box.append(el('h3','',t));
 function setting(name,help,control){
   const row=el('label','setting'),col=el('span','',name);
   if(help)col.append(el('small','',help));row.append(col,control);box.append(row)
 }
 function toggle(name,help,key){
   const input=el('input');input.type='checkbox';input.checked=app.prefs[key];input.onchange=()=>{
     app.prefs[key]=input.checked;savePrefs();updateSidebar();updateButtons()
   };setting(name,help,input)
 }
 heading('Modèle local');
 for(const m of app.models){
    const checked=m.key===app.prefs.model&&m.available;
    const label=checked?'Sélectionné':m.available?'Choisir':app.installed?'Télécharger':'Absent';
    const b=button(null,label,()=>{
        if(m.available){app.prefs.model=m.key;savePrefs();preferences();updateButtons()}
        else choice('Télécharger '+m.name+' ?',humanSize(m.bytes)+' seront récupérés depuis Hugging Face puis vérifiés. Les autres modèles seront conservés.',()=>send('modelDownload',{model:m.key}),'Télécharger')
    },checked?'primary':'secondary',true);
    b.disabled=checked||!m.available&&!app.installed;
    setting(m.name,humanSize(m.bytes)+(m.available?' · sur ce PC':''),b)
 }
 const idle=app.profiles?.[app.prefs.model]?.idleMinutes??6;
 setting('Mémoire vive',idle?'Libération automatique après '+idle+' min d’inactivité.':'Maintien en mémoire.',button(null,'Libérer',()=>{modal.close();send('unload')},'secondary',true));
 heading('Confidentialité et affichage');
 toggle('Recherche web automatique','Issou vérifie les demandes d’information sans demander les mots-clés. Exa reçoit les termes publics. Les sites consultés voient ton adresse IP. Le service gratuit est soumis à des quotas.','web');
 toggle('Raisonnement','En Working et Dev, active le mode multi-agents. Désactivé, Issou.AI utilise directement ses outils et ses tests. En Chat, il répond toujours seul.','thinking');
 const movement=el('select');movement.id='animations';
 for(const [key,name] of [['on','Activées'],['auto','Suivre Windows'],['off','Désactivées']]){
   const option=el('option','',name);option.value=key;movement.append(option)
 }
 movement.value=Activity.motionMode(app.prefs);
 movement.onchange=()=>{
   Activity.setMotion(app.prefs,movement.value);savePrefs();updateSidebar()
 };
 setting('Animations','Ce réglage pilote le fond lumineux, la bannière, les transitions et l’avatar 3D. Il ne modifie pas Windows.',movement);
 setting('Connecteurs 3D','Accès sur demande uniquement.',button(null,'Configurer',()=>send('connections'),'secondary',true));
 setting('Données locales','Historique, documents, projets et cache.',button(null,'Ouvrir',()=>send('data'),'secondary',true));
 box.append(el('small','dialogFoot','Issou.AI '+app.version+'  ·  Donj Dev  ·  Modèles Qwen / llama.cpp'));
}
function threads(){
 const list=$('#threads');list.replaceChildren();$('#recent h3').hidden=!app.items.length;
 for(const item of app.items){
   const row=el('div','thread'+(item.id===app.thread?' current':''));
   const key=item.pinned?'pin':app.active?.thread===item.id?'spinner':'chat';
   const open=button(key,item.title,()=>gotoThread(item.id),'open',true);
   const more=button('more','Options de la conversation',()=>menu(more,[
    ['pin',item.pinned?'Désépingler':'Épingler',()=>send('manage',{thread:item.id,op:'pin'})],
    ['edit','Renommer',()=>{
        const box=dialog('Renommer le fil');const name=el('input');name.value=item.title;name.maxLength=118;box.append(name);
        const rename=()=>{if(!name.value.trim())return;modal.close();send('manage',{thread:item.id,op:'rename',title:name.value})};
        name.onkeydown=e=>{if(e.key==='Enter')rename()};actionRow(box,[['Annuler',()=>modal.close()],['Renommer',rename,'primary']]);name.select()
    }],
    ['trash','Supprimer',()=>choice('Supprimer ce fil ?','Les messages de « '+item.title+' » seront supprimés. Les fichiers créés resteront dans les données locales.',()=>send('manage',{thread:item.id,op:'delete'}),'Supprimer'),'danger']
   ]));row.append(open,more);list.append(row)
 }
}
function filterResults(items){
 const results=$('#hits');if(!results)return;
 results.replaceChildren();
 if(!items.length)results.append(el('p','', 'Aucune conversation trouvée.'));
 for(const item of items)results.append(button('chat',item.title,()=>gotoThread(item.id,item.focus||''),'result',true))
}
function searchDialog(){
 const box=dialog('Rechercher une conversation');searchMode=true;
 const field=el('input');field.type='search';field.placeholder='Titre ou contenu des messages';field.autocomplete='off';
 const hits=el('div');hits.id='hits';box.append(field,hits);
 filterResults(app.items);field.focus();
 field.oninput=()=>{clearTimeout(filterTimer);filterTimer=setTimeout(()=>send('list',{query:field.value}),175)};
 field.onkeydown=e=>{if(e.key==='Enter')hits.querySelector('button')?.click()}
}
async function copy(text){
 try{await navigator.clipboard.writeText(text);toast('Copié dans le presse-papiers.')}
 catch{const tmp=el('textarea');tmp.value=text;document.body.append(tmp);tmp.select();const done=document.execCommand('copy');tmp.remove();toast(done?'Texte copié.':'Copie indisponible.')}
}
function sourceDetails(source){
 // Je n’attribue jamais à la page une date trouvée au hasard dans son texte.
 const text=source.title+'\n'+source.excerpt;
 const date=text.match(/\b(?:published(?:\s+on|\s+date)?|publié(?:e)?(?:\s+le)?)\s*[:·-]?\s*(\d{4}-\d\d-\d\d|\d{1,2}\/\d{1,2}\/\d{4}|\d{1,2}\s+\p{L}{3,12}\s+\d{4}|\p{L}{3,12}\s+\d{1,2},?\s+\d{4})\b/iu)?.[1];
 const versions=new Set();
 for(const match of text.matchAll(/\b(?:versions?|patch(?:\s+notes)?|mise à jour|correctif|v)\s*[:·-]?\s*v?(\d+(?:\.\d+){1,3}(?:[-.]?(?:alpha|beta|preview|pre|rc|dev|hotfix|patch)[.-]?\d*|[a-z]\d*)?)\b/giu)){
   versions.add(match[1].toLowerCase())
 }
 let host='';
 try{
   const url=new URL(source.url);
   if(url.protocol==='https:'&&!url.username&&!url.password)host=url.hostname.replace(/^www\./,'')
 }catch{/* Une ancienne référence illisible reste consultable dans le fil. */}
 return {host,date,versions:[...versions]}
}
function sourcePassages(text,phrase){
 // Les coupes signalées par le lecteur restent visibles. Pour une page citée
 // plusieurs fois, je mets en évidence le passage le plus proche de la phrase.
 const parts=text.split(' […] ');
 if(parts.length<2||!phrase)return {parts,chosen:-1};
 const tokens=text=>new Set(text.toLowerCase().match(/\p{L}{4,}|\d+(?:[.,]\d+)*[a-z]*/gu)||[]);
 const terms=tokens(phrase.replace(/\[\d+\]/g,''));
 let chosen=-1,best=0;
 parts.forEach((part,i)=>{
   let score=0;
   for(const word of tokens(part))if(terms.has(word))score+=/^\d/.test(word)?3:1;
   if(score>best){best=score;chosen=i}
 });
 return {parts,chosen}
}
function sources(t,scroll,phrase){
 const box=dialog('Sources de la réponse',true);
 box.append(el('small','','Recherche via Exa · Le lien ouvre le site d’origine.'));
 const list=el('div','ref-list');box.append(list);
 let passage;
 t.sources.forEach((s,i)=>{
   const {host,date,versions}=sourceDetails(s);
   const card=el('section','refcard'),meta=el('div','ref-meta');
   card.tabIndex=-1;
   card.setAttribute('aria-label','Source '+(i+1)+' · '+s.title);
   meta.append(el('b','ref-index',String(i+1)),el('span','ref-host',host||'Lien indisponible'),
      el('small',s.read?'ref-read':'ref-only',s.read?'Page lue par Issou':'Extrait de recherche uniquement'));
   card.append(meta,el('strong','',s.title));
   const details=[];
   if(date)details.push('Publication le '+date);
   if(versions.length)details.push((versions.length===1?'Version mentionnée ':'Versions mentionnées ')+versions.join(', '));
   if(details.length)card.append(el('small','ref-detail',details.join(' · ')));
   const {parts,chosen}=sourcePassages(s.excerpt||'',i===scroll?phrase:'');
   parts.forEach((part,n)=>{
     const paragraph=el('p',n===chosen?'ref-match':'',part);
     if(n===chosen)passage=paragraph;
     card.append(paragraph)
   });
   // Seul le numéro part vers Rust, qui relit et valide l’URL enregistrée pour ce message.
   if(host)card.append(button('external',s.url,()=>send('source',{id:t.id,index:i}),'',true));
   list.append(card)
 });
 const target=list.children[scroll];
 if(target){
   target.classList.add('ref-current');
   requestAnimationFrame(()=>{
     if(!target.isConnected||!modal.open)return;
     target.focus({preventScroll:true});(passage||target).scrollIntoView({block:'start'})
   })
 }
}
function rich(node,html,turn){
 // Seul le HTML filtré envoyé par Rust passe par ce point. Les fragments en cours restent du texte brut.
 node.innerHTML=html;node.className='rich';
 node.querySelectorAll('pre').forEach(pre=>{pre.append(button('copy','Copier le code',()=>copy(pre.querySelector('code')?.textContent||pre.textContent)))});
 if(!turn?.sources?.length&&!turn?.memory?.length)return;
 const walk=document.createTreeWalker(node,NodeFilter.SHOW_TEXT);const nodes=[];
 while(walk.nextNode())if(!walk.currentNode.parentElement.closest('pre,code')&&/\[M?\d+\]/.test(walk.currentNode.nodeValue))nodes.push(walk.currentNode);
 for(const n of nodes){
    const parts=n.nodeValue.split(/(\[M?\d+\])/);const fragment=document.createDocumentFragment();
    let before='';
    for(const part of parts){
      const local=/^\[M[1-9]\d*\]$/.test(part);
      const i=Number(part.slice(local?2:1,-1))-1;
      if(local&&turn.memory?.[i]){
        const b=button(null,part,()=>MemoryPanel.references(turn,i),'ref mem-ref',true);
        b.title='Mémoire locale · M'+(i+1);b.setAttribute('aria-haspopup','dialog');
        b.setAttribute('aria-label',b.title);fragment.append(b)
      }else if(/^\[\d+\]$/.test(part)&&turn.sources?.[i]){
        const phrase=before.trimEnd().split(/[!?.]\s+/).at(-1);
        const b=button(null,part,()=>sources(turn,i,phrase),'ref',true);
        b.title=turn.sources[i].title;b.setAttribute('aria-haspopup','dialog');
        b.setAttribute('aria-label','Source '+(i+1)+' · '+b.title);fragment.append(b)
      }else {fragment.append(part);before=(before+part).slice(-600)}
    }
    n.replaceWith(fragment)
 }
}


// La sélection est propre au fil affiché. Une pièce GLB n’est transmise qu’après le second accord.
let glbSource=null,restoreDraft=null;
function connectTo(id,label='',project=''){
 app.connection=id;app.connectionLabel=label;app.project=project;
 if(id&&app.prefs.mode==='chat')setMode('dev');
 DevDesk.mode();drawTags();updateButtons();resizeInput();
 if(id)input.focus()
}
function chooseEditor(session){
 modal.close();connectTo(session.id,session.name+' · '+session.project,session.project);
}
function exchange(session,operation,source=null){
 if(app.pending||app.active){toast('Termine la mission en cours avant cet échange.');return}
 if((app.attachments.get(app.thread)||[]).length){toast('Retire les pièces jointes du brouillon avant un échange direct.');return}
 chooseEditor(session);
 const messages={inspect:'Afficher la sélection de ',import_glb:'Importer '+(source?.name||'un GLB')+' dans ',export_glb:'Exporter en GLB la sélection de '};
 restoreDraft={thread:app.thread,text:input.value};
 clearTimeout(draftTimer);app.pending=true;updateButtons();
 send('send',{thread:app.thread,selection:MemoryPanel.selection(),text:messages[operation]+session.name+' · '+session.project,mode:app.prefs.mode,
      model:app.prefs.model,thinking:false,web:false,connection:session.id,project:session.project,
      operation,sourceId:source?.id||'',sourceIndex:source?.index||0})
}
function connections(e){
 const source=glbSource;
 const pane=dialog(source?'Envoyer en 3D':'Connexions 3D',true);
 const intro=el('div','connect-intro');
 intro.append(el('span','',source?source.name+' · Choisis la scène de destination.':'Les accès restent locaux. Chaque modification d’un projet ouvert demande ton accord.'),
     button('retry','Actualiser',()=>send('connections'),'secondary',true));
 pane.append(intro);
 for(const s of e.sessions){
   const card=el('section','connector connected');
   const title=el('div','connector-title');
   title.append(icon('cube'),el('strong','',s.name+' '+s.version),el('small','','Connecté'));card.append(title);
   card.append(el('p','project-name',s.project));
   const controls=[];
   if(!source){
     controls.push(['Déconnecter',()=>send('disconnect',{id:s.id})],['Sélection',()=>exchange(s,'inspect')]);
     if(s.capabilities.includes('export_glb'))controls.push(['Exporter',()=>exchange(s,'export_glb')]);
   }
   if(s.capabilities.includes('import_glb'))controls.push([source?'Importer ici':'Importer',()=>exchange(s,'import_glb',source),source?'primary':'secondary']);
   if(!source)controls.push(['Utiliser',()=>chooseEditor(s),'primary']);
   actionRow(card,controls);pane.append(card);
 }
 if(!source&&e.editors.Blender.exe&&e.editors.Blender.script){
   const studio=el('button','studio');
   const desc=el('span');desc.append(el('strong','','Créer avec Blender'),el('small','','Scène indépendante, rendu PNG, fichier .blend et GLB'));
   studio.append(icon('cube'),desc,icon('arrow'));
   studio.onclick=()=>{modal.close();connectTo('atelier','Atelier Blender')};pane.append(studio)
 }
 if(!e.sessions.length)pane.append(el('p','no-sessions','Aucun projet connecté. Ouvre un éditeur ci-dessous ou relie une fenêtre existante, puis clique sur Actualiser.'));
 const cards=el('div','editors');
 for(const name of ['Blender','Unreal']){
   const {exe,script}=e.editors[name],bl=name==='Blender';
   const card=el('section','connector');
   const title=el('div','connector-title');
   title.append(el('strong','',bl?'Blender':'Unreal Editor'),el('small','',exe?'Détecté':'À localiser'));card.append(title);
   const desc=el('p','',bl?'À partir de Blender 4.2. Sélectionne un .blend ou crée une scène vide.':'Choisis un projet .uproject de confiance et la bonne version d’Unreal Engine 5.');
   if(exe){const loc=el('small','editor-path',exe);loc.title=exe;desc.append(loc)}
   card.append(desc);
   const cmd=op=>send('editor',{op,editor:name});
   const buttons=[['Localiser',()=>cmd('locate')]];
   if(exe&&script){
     if(bl)buttons.push(['Vide',()=>cmd('blank')]);
     buttons.push(['Ouvrir',()=>cmd('launch'),'primary'])
   }
   actionRow(card,buttons);
   if(script){
     const details=el('details','manual');details.append(el('summary','','Projet déjà ouvert'));
     details.append(el('p','',bl?'Dans l’espace Scripting, ouvre ce fichier dans l’éditeur de texte puis clique sur Exécuter le script.':'Active Python Editor Script et Editor Scripting Utilities. Utilise Exécuter un script Python dans le menu Fichier. Pour les GLB, active aussi Interchange et glTF Exporter.'),
        el('code','',script),button('copy','Copier le chemin',()=>copy(script),'secondary',true));card.append(details)
   }else card.append(el('p','','Le connecteur est absent ou modifié. Répare l’installation.'));
   cards.append(card)
 }
 pane.append(cards);
 const note=el('p','local-note','La connexion expire après huit heures. Tu peux aussi la fermer ici sans quitter l’éditeur.');
 pane.append(note);
}
function scenePreview(data,root){
 if(!data.actions?.length)return;
 const targets=new Set(data.actions.map(a=>a.target).filter(Boolean));
 const all=data.actions[0].kind==='export_glb';
 const selection=(data.selection||[]).filter((_,i)=>all||targets.has(i+1));
 if(selection.length){
   const list=el('details','manual affected');
   list.open=selection.length<=4;
   list.append(el('summary','',selection.length>1?selection.length+' objets concernés':'Objet concerné'));
   for(const o of selection){
     const line=el('div','object-before');
     line.append(el('strong','',o.name),el('span','',o.type));
     const values=[];
     if(o.location)values.push('Position '+o.location.join(' / ')+' m');
     if(o.size)values.push('Taille '+o.size.join(' / ')+' m');
     if(o.energy!==undefined)values.push('Intensité '+o.energy);
     if(o.color)values.push('RVB '+o.color.map(n=>Number(n).toFixed(2)).join(' / '));
     line.append(el('small','',values.join(' · ')));list.append(line)
   }
   root.append(list)
 }
}
function documents(node,t){
 const files=el('div','docs');
 t.files.forEach((f,index)=>{
    const card=el('div','doc');const click=op=>send('file',{id:t.id,index,op});
    const preview=['code','md','pdf','html','png'].includes(f.kind),open=['pdf','html','md','png'].includes(f.kind);
    const main=button(null,preview?'Aperçu de '+f.name:'Afficher le dossier de '+f.name,()=>click(preview?'preview':'folder'),'');
    const words=el('span','meta');words.append(el('span','ellipsis',f.name),el('small','',humanSize(f.size)));
    main.append(el('span','type',f.kind==='code'?f.name.split('.').pop().toUpperCase():f.kind.toUpperCase()),words);card.append(main);
    if(f.kind==='glb')card.append(button('cube','Envoyer en 3D',()=>{glbSource={id:t.id,index,name:f.name};send('connections')},'send3d',true));
    card.append(button(open?'external':'folder',open?'Ouvrir':'Voir le dossier',()=>click(open?'open':'folder')),button('download','Enregistrer sous…',()=>click('save')));
    files.append(card)
 });
 if(t.files.length)node.append(files);
}
function checks(box,t){
 const notes=t.activity?.length?t.steps?.filter(s=>!t.activity.some(item=>item.label===s)):[];
 for(const message of notes||[])box.append(el('div','note',message));
 for(const [index,check] of (t.extra?.checks||[]).entries()){
   const log=el('details','run-check');
   const title=el('summary','',check.summary||check.stage||'Contrôle '+(index+1));
   title.dataset.result=check.ok?'passed':'failed';
   if(Number.isFinite(check.secs))title.append(el('small','',check.secs.toLocaleString('fr-FR',{maximumFractionDigits:2})+' s'));
   log.append(title,el('pre','plain-code',check.text||'Aucune sortie détaillée.'));box.append(log)
 }
 if(t.extra?.diff){
    const changes=el('div','diff');
    for(const f of t.extra.diff){
       const line=el(f.patch?.length?'summary':'small','',f.file+'   ');
       line.append(el('span','green','+'+f.added),el('span','red','  −'+f.removed));
       if(f.patch?.length){
         const file=el('details','change-file'),patch=el('pre','plain-code');
         for(const text of f.patch)patch.append(el('span',text.startsWith('+')?'green':'red',text+'\n'));
         if(f.partial)patch.append(el('small','','Aperçu limité. Ouvre la source pour la version complète.'));
         file.append(line,patch);changes.append(file)
       }else changes.append(line)
    }
    box.append(changes)
 }
}
function resume(t){
 if(restarted(t)){toast('Cette mission a déjà été reprise dans ce fil.');return}
 if(app.active||app.pending){toast('Une mission est déjà en cours.');return}
 storeDraft();
 restoreDraft={thread:app.thread,text:input.value,resumed:true};
 app.pending=true;updateButtons();
 const attachments=t.attachments?.length?(app.attachments.get(app.thread)||[]).map(f=>f.id):[];
 send('resume',{id:t.id,attachments,selection:MemoryPanel.selection()})
}
function restarted(t){return app.turns.some(next=>next.parent===t.id)}
function repeat(t){
 if(input.value&&input.value!==t.input){
   const box=dialog('Réutiliser la demande');
   box.append(el('p','','Ton brouillon contient déjà du texte. Tu peux conserver le brouillon ou le remplacer par cette demande.'));
   actionRow(box,[['Conserver le brouillon',()=>modal.close()],['Remplacer',()=>{modal.close();repeatText(t)},'primary']]);
 }else repeatText(t)
}
function repeatText(t){
 connectTo('');setMode(t.mode);input.value=t.input;resizeInput();input.focus();storeDraft()
}
function runDialog(t){
 const box=dialog('Lancer main.py');
 box.append(el('p','','Le programme s’exécute dans une copie temporaire de ce projet, sans accès Internet. Les fichiers produits pendant cet essai disparaissent à la fermeture.'));
 const controls=[];
 for(const [title,example,limit] of [
   ['Arguments du programme','Un argument par ligne, sans ajouter de guillemets',6400],
   ['Réponses aux questions du programme','Une ligne par appel à input()',16000]
 ]){
    const label=el('label','run-option',title);
    const field=el('textarea');field.rows=3;field.spellcheck=false;field.maxLength=limit;field.placeholder=example;
    field.setAttribute('aria-label',title);label.append(field);box.append(label);controls.push(field);
 }
 const launch=()=>{
    if(app.active||app.pending){toast('Une mission est déjà en cours.');return}
    const args=controls[0].value?controls[0].value.replace(/\n$/,'').split('\n'):[];
    modal.close();send('python',{id:t.id,tests:false,input:{args,stdin:controls[1].value}})
 };
 actionRow(box,[['Annuler',()=>modal.close()],['Exécuter',launch,'primary']]);
 box.onkeydown=e=>{if(e.ctrlKey&&e.key==='Enter'){e.preventDefault();launch()}};
}
function canRunPython(t){
 return !t.project && t.files.some(f=>f.kind==='code' && f.name==='main.py')
}
function replyActions(node,t){
 const row=el('div','tools-reply');
 if(t.answer)row.append(button('copy','Copier',()=>copy(t.answer),'',true));
 if(t.resumable&&!restarted(t))row.append(button('retry','Reprendre',()=>resume(t),'resume',true));
 else row.append(button('retry','Réutiliser la demande',()=>repeat(t),'repeat',true));
 if(t.sources.length)row.append(button('globe','Sources ('+t.sources.length+')',()=>sources(t),'',true));
 if(t.memory?.length)row.append(button('notebook','Mémoire ('+t.memory.length+')',()=>MemoryPanel.references(t),'',true));
 row.append(GmPanel.inspectButton(t));
 if(t.answer){
    const b=button('download','Exporter',()=>menu(b,['pdf','html','md'].map(format=>['file',format.toUpperCase(),()=>send('export',{id:t.id,format})])),'',true);row.append(b);
 }
 if(t.project&&t.extra?.verified&&t.extra.launch){
   row.append(button('play','Essayer le projet',()=>DevDesk.replay(t),'launch',true))
 }else if(canRunPython(t)){
   const animation=t.extra?.animation===true;
   row.append(button('play',animation?'Lancer l’animation':'Lancer',()=>{
     if(app.active||app.pending){toast('Une mission est déjà en cours.');return}
     if(!animation){runDialog(t);return}
     // La qualification ferme son propre aperçu après 20 secondes. En usage courant, la fenêtre reste ouverte.
     const args=window.diagnostic==='screw'?['--apercu']:[];
     send('python',{id:t.id,tests:false,input:{args,stdin:''}})
   },'launch',true),button('check','Tester',()=>{
     if(app.active||app.pending){toast('Une mission est déjà en cours.');return}
     send('python',{id:t.id,tests:true})
   },'test-run',true))
 }
 node.append(row);
}
function displayContext(node,context){
 if(!context||!(context.effective>0))return;
 const tokens=n=>n.toLocaleString('fr-FR')+' jetons';
 const detail=el('div','turn-context');
 const mode=context.requested===0?'Contexte automatique':'Contexte';
 const different=context.requested>0&&context.requested!==context.effective;
 const indication=context.confirmed?'':' (taille non confirmée)';
 detail.append(el('span','',mode+' · '+tokens(context.effective)+indication));
 if(different)detail.append(el('span','','Demandé · '+tokens(context.requested)));
 if(context.notice)detail.append(el('span','context-notice',context.notice));
 node.querySelector('.turn-context')?.remove();
 node.querySelector('.bot-head').after(detail)
}
function drawTurn(t){
 const row=el('article','exchange');row.id='msg-'+t.id;
 const user=el('div','user',t.input);
 if(t.attachments?.length)user.append(el('small','',t.attachments.join('   ·   ')));
 const node=el('div','bot'),head=el('div','bot-head'),logo=el('img');
 logo.alt='';logo.src='/panda.png';head.append(logo,el('strong','','Issou.AI'),el('small','',titleFor(t.model)+'  ·  '+modes[t.mode][1]));node.append(head);
 const route=Activity.route(t);
 if(route){
   const badge=el('span','reply-route '+(t.multi_agent?'team':'direct'));
   badge.dataset.mode=t.mode;
   if(t.multi_agent)badge.append(icon('team'));
   badge.append(route);
   badge.title=t.multi_agent?'Les agents se relaient sur un seul modèle local.':'Issou.AI utilise directement ses outils et ses contrôles.';
   head.append(badge)
 }
 displayContext(node,t.context_loaded);
 const running=['running','waiting'].includes(t.status);
 const active=running&&app.active?.id===t.id&&app.active.thread===t.thread&&!app.active.other?app.active:null;
 const panel=Activity.makePanel(node,t,active);
 if(active)active.panel=panel;
 else if(panel)checks(panel.trace,t);
 const content=el('div');
 if(running){
   content.className='streaming';content.textContent=active?.text||t.answer;
 }else rich(content,t.html||'',t);
 node.append(content);
 if(!running&&t.proposal)MemoryPanel.proposal(node,t);
 if(t.info)node.append(el('div','note',Activity.cause(t)));
 documents(node,t);
 if(!running)replyActions(node,t);
 else node.append(GmPanel.inspectButton(t));
 row.append(user,node);return row
}
function updateScroll(){
 // Quand je reviens à l’accueil, le défilement du fil précédent ne doit plus recouvrir les modes.
 const remaining=scrollArea.scrollHeight-scrollArea.scrollTop-scrollArea.clientHeight;
 $('#scroll').hidden=!app.thread||!scrollArea.clientHeight||remaining<170;
}
function bottom(force=false){
 if(force||scrollArea.scrollHeight-scrollArea.scrollTop-scrollArea.clientHeight<125)scrollArea.scrollTop=scrollArea.scrollHeight;
 updateScroll()
}
function renderHistory(page={}){
 if(app.active?.panel){app.active.panel.dispose();app.active.panel=null}
 document.body.classList.toggle('home',!app.thread);
 const rows=app.turns.map(drawTurn);
 if(page.previous)rows.unshift(button(null,'Messages précédents',()=>gotoThread(page.thread,page.turns[0].id,'before'),'history-page secondary',true));
 if(page.next){
   const links=el('div','history-links');
   links.append(button(null,'Messages suivants',()=>gotoThread(page.thread,page.turns.at(-1).id,'after'),'secondary',true),
     button(null,'Derniers messages',()=>gotoThread(page.thread),'secondary',true));
   rows.push(links)
 }
 messages.replaceChildren(...rows);threads();drawTags();updateButtons();particles();resizeInput();
 requestAnimationFrame(()=>{
   const focus=page.focus&&document.getElementById('msg-'+page.focus);
   if(focus){
     focus.classList.add('history-hit');focus.scrollIntoView({block:'start'});updateScroll()
   }else if(page.direction==='after'){scrollArea.scrollTop=0;updateScroll()}
   else bottom(true)
 })
}
function permissionDialog(e){
 const p=$('#permit');permission=e;$('#permit h2').textContent=e.title;$('#permit p').textContent=e.detail;
 $('#halt').hidden=app.active?.id!==e.id||!!app.active?.other;
 $('#halt').disabled=$('#deny').disabled=$('#accept').disabled=false;
 const proposal=$('#proposal');proposal.replaceChildren();
 if(e.data){
   if(e.kind==='scene')scenePreview(e.data,proposal);
   if(e.data.image){let img=el('img','preview');img.src='data:image/png;base64,'+e.data.image;img.alt='Aperçu du projet';proposal.append(img)}
   if(e.data.summary)proposal.append(el('pre','plain-code',e.data.summary))
   if(e.kind==='tools'){
     const list=el('div','dev-tools');
     for(const name of e.data.tools||[]){
       const row=el('label'),select=el('input');select.type='checkbox';select.value=name;
       select.onchange=()=>$('#accept').disabled=!list.querySelector(':checked');
       row.append(select,el('span','',name));list.append(row)
     }
     proposal.append(list);$('#accept').disabled=true
   }
 }
 $('#accept').textContent=e.kind==='scene'?'Appliquer':e.kind==='tools'?'Installer la sélection':'Autoriser';
 $('#deny').textContent='Refuser';
 if(!p.open)p.showModal();
 app.active?.panel?.sync();
 $('#deny').focus()
}
function answerPermission(allow){
 if(!permission||app.active?.stopping)return;
 let value='ok';
 if(allow&&permission.kind==='tools'){
   const selection=$$('#proposal .dev-tools input:checked').map(i=>i.value);
   if(!selection.length)return;
   value=JSON.stringify(selection)
 }
 send('consent',{key:permission.key,value:allow?value:null});permission=null;$('#permit').close();app.active?.panel?.sync()
}
function answerNow(active){
 if(!activeThread()||app.active!==active||active.stopping||active.answerNow!=='ready')return;
 // Le texte diffusé et le journal ont deux compteurs différents.
 const seq=active.activity.at(-1).seq;
 active.answerNow='pending';
 active.panel?.update();
 send('answerNow',{id:active.id,thread:active.thread,seq})
}
function submit(){
 if(app.opening)return;
 if(app.active){if(app.active.stopping)return;send('stop',{id:app.active.id});app.active.stopping=true;app.active.stoppedAt=performance.now();app.active.panel?.update();updateButtons();return}
 if(app.pending||!input.value.trim()){input.focus();return}
 if(!DevDesk.ready(input.value))return;
 if(!available()?.available){preferences();return}
 app.pending=true;updateButtons();clearTimeout(draftTimer);
 send('send',{thread:app.thread,selection:MemoryPanel.selection(),text:input.value,mode:app.prefs.mode,web:app.prefs.web,thinking:app.prefs.thinking,maximum:Boolean(app.maximum&&!app.connection),model:app.prefs.model,
    formats:app.prefs.mode==='work'?[...app.formats]:[],attachments:(app.attachments.get(app.thread)||[]).map(f=>f.id),connection:app.connection,project:app.connection?app.project||"":DevDesk.project()})
}
function preview(e){
 const box=dialog(e.title,true);
 if(e.image){const img=el('img','preview');img.src='data:image/png;base64,'+e.image;img.alt=e.title;box.append(img)}
 else if(e.html){const text=el('article','rich');rich(text,e.html);box.append(text)}
 else{box.append(el('pre','plain-code',e.text));actionRow(box,[['Copier',()=>copy(e.text)]])}
}
function onEvent(e){
 switch(e.type){
    case 'gm':case 'gmEnabled':GmPanel.receive(e);break;
    case 'memory':case 'memoryProgress':MemoryPanel.receive(e);break;
    case 'finalizing':Planning.finalize();if(app.ready&&!app.pending)storeDraft();send('close');break;
    case 'init':
      app.prefs=e.prefs;app.models=e.models;app.installed=e.installed;app.version=e.version;
      app.profiles=e.profiles;app.revision=e.revision;app.defaults=e.defaults;app.opening=e.opening;
      GmPanel.receive(e);
      if(e.problem)toast(e.problem+' · Ouvre Paramètres pour les rétablir.');
      setMode(app.prefs.mode,false);updateSidebar();updateButtons();break;
    case 'openingComplete':
      if(!e.success){send('close');break}
      app.opening=false;$('#firstLaunch')?.remove();updateButtons();input.focus();break;
    case 'profilesSaved':case 'gmProfiles':
      app.profiles=e.profiles;app.revision=e.revision;
      if(e.type==='profilesSaved'){savePrefs();ProfilePanel.saved()}
      else ProfilePanel.external();
      break;
    case 'history':
      app.ready=true;
      if(app.opening&&!$('#firstLaunch')){
        const status=el('div','', 'Chargement du modèle local…');
        status.id='firstLaunch';status.setAttribute('role','status');document.body.append(status);
        requestAnimationFrame(()=>send('interfaceReady'))
      }
      if(e.thread!==app.thread)app.maximum=false;
      if(e.thread!==app.thread){app.connection='';app.project=''}
      app.thread=e.thread;app.prefs.last=e.thread;app.turns=e.turns;input.value=e.draft;
      app.historyNext=!!e.next;app.historyPrevious=!!e.previous;
      if(e.turns.length)setMode(e.latestMode||e.turns.at(-1).mode,false);
      if(!app.opening)savePrefs();renderHistory(e);input.focus();break;
    case 'deleted':
      app.attachments.delete(e.thread);
      if(e.thread===app.thread){clearTimeout(draftTimer);send('load',{thread:''})}
      break;
    case 'list':
      if(!e.query){app.items=e.items;threads()}
      if(searchMode&&$('#modal input')?.value===e.query)filterResults(e.items);break;
    case 'started':{
      if(app.active)return;
      if(app.maximum){app.maximum=false;drawTags()}
      const resumed=e.resumed||restoreDraft?.resumed;
      const restored=resumed?input.value:restoreDraft?.thread===app.thread?restoreDraft.text:'';
      restoreDraft=null;
      app.pending=false;
      if(!resumed||e.turn.attachments?.length)app.attachments.delete(app.thread);
      input.value=restored;app.thread=e.turn.thread;app.prefs.last=app.thread;
      if(restored)storeDraft();
      const activity=e.turn.activity||[];
      app.turns.push(e.turn);app.active={id:e.turn.id,thread:e.turn.thread,project:e.turn.project||'',label:activity.at(-1)?.label||'Préparation du modèle…',seq:0,text:'',
        activity,since:activity.length?Activity.anchor(activity.at(-1)):performance.now(),freezeScene:!!app.freezeScene};
      savePrefs();
      if(app.historyNext||app.turns.length>100)send('load',{thread:app.thread});
      else renderHistory({previous:app.historyPrevious,thread:app.thread,turns:app.turns});
      input.focus();break
    }
    case 'contextLoaded':{
      if(app.active?.id!==e.id||e.thread!==app.thread)return;
      const turn=app.turns.find(t=>t.id===e.id);
      if(turn)turn.context_loaded=e;
      const node=$('#msg-'+e.id+' .bot');
      if(node){displayContext(node,e);bottom()}
      break
    }
    case 'activity':{
      if(!Activity.receive(app.active,e))return;
      app.active.panel?.update();updateButtons();bottom();break
    }
    case 'answerNow':{
      const a=app.active;
      if(!a||a.stopping||a.id!==e.id||a.thread!==e.thread||a.answerNow!=='pending'||
         a.activity.at(-1).seq!==e.seq||typeof e.accepted!=='boolean')return;
      a.answerNow=e.accepted?'accepted':null;
      a.panel?.update();
      if(!e.accepted&&activeThread()&&typeof e.message==='string'&&e.message.trim())toast(e.message);
      break
    }
    case 'step':case 'status':case 'delta':{
      const a=app.active;if(!a||a.id!==e.id||a.stopping||(e.thread&&e.thread!==a.thread))return;
      if(e.type==='delta'){if(e.seq<=a.seq)return;a.text=e.text;a.seq=e.seq}
      else {
        if(e.label)a.label=e.label;
        if(e.steps){a.steps=e.steps;a.extra=e.extra}
        a.panel?.update();updateButtons()
      }
      if(!activeThread())return;
      const node=$('#msg-'+e.id+' .bot');if(!node)return;
      const stream=node.querySelector('.streaming');
      if(e.type==='delta'&&stream)stream.textContent=e.text;
      bottom();break
    }
    case 'busy':app.active={...e,other:true};updateButtons();break;
    case 'finished':{
      if(!app.active||app.active.id!==e.turn.id)return;
      energy.finish(e.turn);
      app.active.panel?.dispose();
      app.active=null;app.pending=false;
      if(app.thread===e.turn.thread){
        const index=app.turns.findIndex(t=>t.id===e.turn.id);if(index>=0)app.turns[index]=e.turn;
        const stick=scrollArea.scrollHeight-scrollArea.scrollTop-scrollArea.clientHeight<160;
        $('#msg-'+e.turn.id)?.replaceWith(drawTurn(e.turn));bottom(stick)
      }else toast('Mission terminée dans un autre fil.');
      updateButtons();threads();break
    }
    case 'console':app.active=null;updateButtons();preview({title:'Console Python isolée',text:e.output});break;
    case 'permission':permissionDialog(e);break;
    case 'dismiss':if(e.key===permission?.key){permission=null;$('#permit').close();app.active?.panel?.sync()}break;
    case 'preview':preview(e);break;
    case 'attachment':{
      const owner=e.thread??app.thread;
      const list=app.attachments.get(owner)||[];list.push(e);app.attachments.set(owner,list);if(owner===app.thread)drawTags();
      break
    }
    case 'models':app.active=null;app.models=e.models;updateButtons();toast(e.message);break;
    case 'unloaded':if(e.manual)toast('Mémoire du modèle libérée.');break;
    case 'toast':toast(e.message);break;
    case 'error':app.pending=false;restoreDraft=null;updateButtons();ProfilePanel.error(e.message);toast(e.message);break;
    case 'connections':connections(e);break;
    case 'disconnected':
      if(e.id===app.connection)connectTo('');
      toast(e.message);if(modal.open)send('connections');break;
 }
}

window.issouEvent=e=>{onEvent(e);DevDesk.handle(e);window.dispatchEvent(new CustomEvent('issou',{detail:e}))};
windowChrome();
Planning.init();
MemoryPanel.init();
GmPanel.init();
DevDesk.init();
$('#collapse').onclick=()=>{document.body.classList.remove('expanded');app.prefs.collapsed=!narrow.matches;savePrefs();updateSidebar()};
$('#expand').onclick=()=>{app.prefs.collapsed=false;if(narrow.matches||document.body.classList.contains('dev-overlay'))document.body.classList.add('expanded');savePrefs();updateSidebar()};
$('#fresh').onclick=()=>gotoThread('');$('#search').onclick=searchDialog;$('#settings').onclick=preferences;
$('#running').onclick=$('#taskbar button').onclick=()=>{if(app.active)gotoThread(app.active.thread)};
$('#model').onclick=modelMenu;$('#more').onclick=moreMenu;$('#exports').onclick=()=>exportsMenu();
$('#links').onclick=()=>send('connections');
$('#attach').onclick=()=>send('attach',{thread:app.thread});
for(const key of ['thinking','web'])$('#'+key).onclick=()=>{app.prefs[key]=!app.prefs[key];if(key==='thinking'&&app.maximum){app.maximum=false;drawTags()}savePrefs();updateButtons();input.focus()};
$$('#modes button').forEach(b=>b.onclick=()=>{setMode(b.dataset.mode);if(b.dataset.mode!=='planning')input.focus()});
$('#go').onclick=e=>{if(e.detail<=1)submit()};$('#deny').onclick=()=>answerPermission(false);$('#accept').onclick=()=>answerPermission(true);
$('#halt').onclick=()=>{
 if(permission&&app.active?.id===permission.id&&!app.active.other){
   $('#halt').disabled=$('#deny').disabled=$('#accept').disabled=true;
   submit()
 }
};
$('#permit').oncancel=e=>{e.preventDefault();answerPermission(false)};
$('#modal header button').onclick=()=>modal.close();
modal.onclose=()=>{glbSource=null;searchMode=false;clearTimeout(filterTimer);app.active?.panel?.sync()};
modal.onclick=e=>{if(e.target===modal){const r=modal.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)modal.close()}};
input.oninput=()=>{energy.onInput();resizeInput();clearTimeout(draftTimer);draftTimer=setTimeout(storeDraft,180)};
input.onkeydown=e=>{
 if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();if(!app.active&&!app.pending)submit()}
};
scrollArea.onscroll=updateScroll;
$('#scroll').onclick=()=>bottom(true);
addEventListener('keydown',e=>{
 if(Planning.active())return;
 if(modal.open||permission||$('#memoryDialog').open)return;
 if(GmPanel.shortcut(e))return;
 if(DevDesk.shortcut(e))return;
 if(e.key==='Escape'){
   if(!popup.hidden)hideMenu();else if(app.active)submit();
 }
 if(e.ctrlKey&&['n','k'].includes(e.key.toLowerCase())){e.preventDefault();if(e.key.toLowerCase()==='n')gotoThread('');else searchDialog()}
});
addEventListener('pointerdown',e=>{
 if(!popup.contains(e.target)&&!menuOrigin?.contains(e.target))hideMenu();
 if(document.body.classList.contains('expanded')&&!$('#sidebar').contains(e.target)&&!$('#expand').contains(e.target))document.body.classList.remove('expanded')
});
addEventListener('resize',()=>{hideMenu();resizeInput();particles()});
function syncScene(){app.active?.panel?.sync()}
addEventListener('beforeunload',()=>{app.active?.panel?.dispose();storeDraft()});
reduced.onchange=updateSidebar;narrow.onchange=updateSidebar;
document.addEventListener('visibilitychange',()=>{particles();syncScene()});
addEventListener('focus',syncScene);addEventListener('blur',syncScene);
new MutationObserver(syncScene).observe(modal,{attributes:true,attributeFilter:['open']});
send('ready');
