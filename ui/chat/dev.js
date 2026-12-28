'use strict';
// L’IDE ne contient aucun chemin absolu ni droit implicite. Je ne demande à
// Rust que des opérations relatives au projet ou aux dossiers qu’il a accordés.
glyphs.save='M4 3h12l5 5v13H3V3h1Zm3 0v7h9V3M7 21v-7h10v7';
const DevDesk=(()=>{
 const levels={
   project:['Projet autonome','Lire et modifier ce projet. Le terminal, la compilation et les tests utilisent une copie isolée des sources.'],
   extended:['Étendu','Inclure uniquement les dossiers supplémentaires autorisés pour ce projet. Ils restent mémorisés et révocables.'],
   full:['Complet','Accès aux outils Windows pour la prochaine mission ou commande uniquement. Les actions sensibles conservent leurs demandes d’accord.']
 };
 const languages={py:'Python',rs:'Rust',js:'JavaScript',mjs:'JavaScript',ts:'TypeScript',tsx:'TSX',jsx:'JSX',html:'HTML',css:'CSS',json:'JSON',toml:'TOML',cs:'C#',cpp:'C++',c:'C',md:'Markdown',java:'Java',go:'Go',sh:'Shell',ps1:'PowerShell',yaml:'YAML',yml:'YAML',sql:'SQL'};
 const sessions=new Map(),filename=path=>path.split('/').at(-1),maxTabs=12;
 const enabled=()=>app.prefs.mode==='dev'&&!app.connection;
 const dirty=doc=>Boolean(doc&&(doc.revision===''||doc.text!==doc.base));
 const active=()=>desk?.tabs.get(desk.focus);
 let desk=null,shown=false,thread='',pending='',ratio=.55,wasDirty=false;
 let visual=null,searchHit=-1,searchRows=[],paintFrame=0,importButton;
 let sourceSearch=null,searchSequence=0;
 const transitions=new Set(['open','new','import','current','close','sample']);
 function project(){return enabled()&&desk?desk.id:''}
 function fresh(id){
   return {id,name:'Projet',level:'project',grants:[],tabs:new Map(),focus:'',target:'',view:'code',pane:'checks',
     filter:'',explorer:true,folded:false,pages:new Map(),expanded:new Set(['']),reads:new Map(),refresh:new Set(),
     patch:'',log:'',command:'',running:false,notice:'',error:false,restored:false,lastTabs:''}
 }
 function request(op,data={}){
   if(transitions.has(op))pending=op;
   send('workspace',{op,thread:app.thread,project:desk?.id||'',...data})
 }
 function ready(text=''){
   if(enabled()&&pending){toast('Le projet est en cours d’ouverture. Réessaie dans un instant.');return false}
   // Sans projet, l'ancien parcours crée une archive Python. J'évite d'y
   // envoyer une demande qui vise un autre langage ou le PC lui-même.
   if(enabled()&&!desk&&!/\bpython\b/i.test(text)
     && /(?:\b(?:rust|cargo|typescript|javascript|node(?:\.js)?|npm|react|vue\.js|java|swift|kotlin|php|golang|dotnet|powershell|terminal|pilotes?|winget|dépôt|html|css)\b|\bc(?:\+\+|#)|\.rs\b)/i.test(text)){
     const current=app.thread,box=dialog('Choisir le projet');
     box.append(el('p','','Ton message est conservé. Choisis où Issou peut travailler, puis envoie ta demande. Les commandes et les tests utilisent une copie isolée par défaut.'));
     const choose=op=>{modal.close();if(enabled()&&current===app.thread&&!desk&&!pending)request(op)};
     actionRow(box,[['Annuler',()=>modal.close()],['Ouvrir un dossier',()=>choose('open')],['Nouveau projet',()=>choose('new'),'primary']]);
     return false
   }
   if(project()&&[...desk.tabs.values()].some(dirty)){
     toast('Enregistre tes modifications avant de confier la version sur disque à Issou.');visible(true);return false
   }
   return true
 }
 function announceDirty(){
   const value=[...sessions.values()].some(s=>[...s.tabs.values()].some(dirty));
   if(value!==wasDirty){wasDirty=value;request('dirty',{dirty:value})}
 }
 function geometry(width,sidebar,portion){
   const single=width<1008,overlay=!single&&width-sidebar<1008;
   const available=width-(overlay?0:sidebar)-8;
   return {single,overlay,width:single?width:Math.max(520,Math.min(available-480,Math.round(available*portion))),available}
 }
 function layout(){
   const show=enabled()&&shown,body=document.body;
   // Même replié à la main, l’historique doit pouvoir se rouvrir par-dessus le fil.
   const slot=Math.max(218,Math.min(278,innerWidth*.202)),overlay=innerWidth-slot<1008;
   const g=geometry(innerWidth,app.prefs.collapsed?0:slot,ratio);
   body.classList.toggle('dev-only',show&&g.single);
   body.classList.toggle('dev-overlay',show&&!g.single&&overlay);
   body.classList.toggle('dev-split',show&&!g.single);
   body.style.setProperty('--ide-width',g.width+'px');
   const split=$('#devSplit');
   split.hidden=!show||g.single;
   split.setAttribute('aria-valuemin',520);
   split.setAttribute('aria-valuemax',Math.max(520,Math.floor(g.available-480)));
   split.setAttribute('aria-valuenow',Math.round(g.width));
   $('#workspace').hidden=!show;
   $('#workspaceToggle').hidden=!enabled();
   $('#workspaceToggle').setAttribute('aria-expanded',String(show));
   $('#workspaceToggle span').textContent=desk?.name||'Projet et code';
   $('#workspaceToggle').title=desk?'Projet et code · '+desk.name:'Projet et code';
   $('#devHint').hidden=!enabled()||!!desk;
   $('#devProject strong').textContent=desk?.name||'Projet';
   $('#devProject').title=desk?.name||'Ouvrir ou créer un projet';
   $('#devWelcome').hidden=!!desk;
   if(importButton)importButton.hidden=!!desk||!app.turns.some(legacy);
   $('#devDesk').hidden=!desk;
   if(show&&desk){
     $('#devExplorer').hidden=!desk.explorer;
     $('#devExplore').setAttribute('aria-expanded',String(desk.explorer));
     $('#devAccess span').textContent=levels[desk.level][0];
     $('#devAccess').title=levels[desk.level].join(' · ');
     $('#devAccess').dataset.level=desk.level
   }
   return g
 }
 function mode(){layout()}
 function visible(value){
   shown=value;
   document.body.classList.remove('expanded');
   const g=layout();
   if(value&&desk){draw();if(!desk.pages.has(''))list('')}
   if(!value)input.focus();else if(g.single)$('#devBack').focus();
   resizeInput();particles();syncScene()
 }
 function widthTo(px){
   const size=layout();
   if(size.single)return;
   ratio=Math.max(520,Math.min(size.available-480,px))/size.available;
   layout();resizeInput()
 }
 // Je garde curseur, sélection et défilement dans chaque onglet, même si
 // l’utilisateur revient à un autre fil pendant une sauvegarde.
 function remember(){
   if(!visual)return;
   const box=$('#devSource');
   Object.assign(visual,{start:box.selectionStart,end:box.selectionEnd,direction:box.selectionDirection,
     x:box.scrollLeft,y:box.scrollTop});
 }
 // Je confie au profil chiffré du projet uniquement les chemins sur disque.
 // Les brouillons, les commandes et les extraits de code restent en mémoire.
 function rememberTabs(){
   if(!desk?.restored||desk.restoring)return;
   const files=[...desk.tabs.values()].filter(d=>d.revision&&levelAllowed(d.path)).map(d=>d.path);
   const focus=files.includes(desk.focus)?desk.focus:files.at(-1)||'';
   const tabs=files.slice(-maxTabs);
   if(focus&&!tabs.includes(focus))tabs[0]=focus;
   const key=JSON.stringify([tabs,focus]);
   if(key===desk.lastTabs)return;
   desk.lastTabs=key;
   request('tabs',{tabs,focus})
 }
 function reopen(e){
   if(desk.restored||desk.restoring)return;
   const paths=Array.isArray(e.tabs)?e.tabs.slice(0,maxTabs):[];
   const names=[...new Set(paths.filter(p=>typeof p==='string'&&validPath(p)&&levelAllowed(p)))];
   const pending=new Set(names.filter(path=>!desk.tabs.has(path)));
   desk.lastTabs=JSON.stringify([paths,e.focus||'']);
   desk.restoring={names,focus:e.focus,pending};
   for(const path of pending)read(path);
   finishReopen()
 }
 function finishReopen(){
   const state=desk.restoring;
   if(!state||state.pending.size)return;
   desk.restoring=null;desk.restored=true;
   if(state.names.length){
     const order=new Set([...state.names,...desk.tabs.keys()]);
     desk.tabs=new Map([...order].filter(p=>desk.tabs.has(p)).map(p=>[p,desk.tabs.get(p)]));
     if(!desk.focus&&desk.tabs.size&&!desk.target){
       const path=desk.tabs.has(state.focus)?state.focus:desk.tabs.keys().next().value;
       select(path,undefined,true)
     }else tabs()
   }
   rememberTabs()
 }
 function use(next){
   if(next!==desk){
     dismissSourceSearch();
     remember();visual=null;desk=next;endSearch(false);
     $('#devSource').value='';$('#devHighlight').replaceChildren();$('#devConsole').textContent=''
   }
   layout();drawTags();resizeInput();particles();
   if(desk){
     $('#devFilter').value=desk.filter;$('#devCommand').value=desk.command;
     if(!desk.pages.has(''))list('');
     draw()
   }
 }
 function levelAllowed(path){
   return !path.startsWith('@')||(desk.base_level||desk.level)==='extended'&&desk.grants.some(g=>path==='@'+g.id||path.startsWith('@'+g.id+'/'))
 }
 function label(path){
   if(!path.startsWith('@'))return path;
   const root=path.split('/')[0],name=desk.grants.find(g=>root==='@'+g.id)?.name;
   return name?name+path.slice(root.length):path
 }
 function dirtyOutside(level,grant=''){
   return [...desk.tabs.values()].some(d=>dirty(d)&&d.path.startsWith(grant?'@'+grant+'/':'@')&&(level==='project'||grant))
 }
 function legacy(t){
   return t.mode==='dev'&&t.thread===app.thread&&!t.project&&t.id&&
     t.files?.some(f=>f.kind==='zip')&&t.files.some(f=>f.kind==='code'&&f.name==='main.py')
 }
 function importArchive(){
   if(desk||!enabled()||pending||app.active||app.pending)return toast('Attends la fin de la mission et détache le projet actif.');
   const editions=app.turns.filter(legacy).reverse();
   if(!editions.length)return;
   const current=app.thread,box=dialog('Importer une archive Python');
   box.append(el('p','','Choisis une réponse de ce fil, puis le dossier qui accueillera le nouveau projet. Issou vérifie la copie et conserve l’archive d’origine.'));
   const select=el('select');select.setAttribute('aria-label','Version du programme');
   for(const t of editions){
     const title=t.files.find(f=>f.kind==='zip').name+' · '+String(t.input||'').slice(0,72);
     const option=el('option','',title);option.value=t.id;select.append(option)
   }
   select.value=editions[0].id;
   box.append(select);
   actionRow(box,[['Annuler',()=>modal.close()],['Choisir le dossier',()=>{
     const turn=select.value;
     modal.close();
     if(!enabled()||current!==app.thread||desk||pending||app.pending||app.active||!editions.some(t=>t.id===turn))return;
     request('import',{turn})
   },'primary']])
 }
 function projectMenu(){
   const entries=[['folder','Ouvrir un dossier',()=>request('open')],['plus','Nouveau projet',()=>request('new')]];
   if(!desk&&app.turns.some(legacy))entries.push(['code','Importer une archive Python',importArchive]);
   if(desk)entries.push(['search','Rechercher dans les sources',()=>searchSources()],['shield','Droits du projet',permissions],['close','Détacher ce projet',()=>{
     if(desk.running)return toast('Arrête la commande avant de détacher le projet.');
     if([...desk.tabs.values()].some(dirty))return toast('Enregistre ou ferme les onglets modifiés avant de détacher le projet.');
     request('close')
   }]);
   menu($('#devProject'),entries,'Projet local')
 }
 function dismissSourceSearch(){
   const state=sourceSearch;
   sourceSearch=null;
   if(state?.waiting&&state.owner===desk&&state.thread===app.thread)request('cancelSearch',{ticket:state.ticket})
 }
 function searchSources(initial=''){
   if(!desk||!enabled()||pending)return;
   if(desk.running||app.active||app.pending)return toast('Attends la fin de la commande ou de la mission pour explorer les sources.');
   dismissSourceSearch();
   const box=dialog('Rechercher dans les sources',true);
   const field=el('input'),status=el('p','','Texte exact, majuscules comprises. Recherche dans les fichiers enregistrés du projet et des dossiers autorisés.');
   field.type='search';field.placeholder='Fonction, variable ou texte…';field.maxLength=80;
   field.setAttribute('aria-label','Rechercher dans les sources');field.value=initial;
   const hits=el('div','dev-hits');status.setAttribute('role','status');
   const state=sourceSearch={owner:desk,thread:app.thread,field,status,hits};
   function runSearch(){
     if(sourceSearch!==state||state.waiting||state.owner!==desk||state.thread!==app.thread)return;
     const query=field.value;
     if(!query.trim()||[...query].length>80||/[\x00-\x1f]/.test(query)){status.textContent='Saisis entre 1 et 80 caractères sur une ligne.';return}
     hits.replaceChildren();status.textContent='Lecture des sources autorisées…';
     state.ticket=++searchSequence;state.waiting=true;field.readOnly=true;
     request('search',{ticket:state.ticket,query})
   }
   field.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();runSearch()}};
   field.oninput=()=>{hits.replaceChildren();status.textContent='Entrée pour chercher dans les sources.'};
   box.append(field,status,hits);
   actionRow(box,[['Fermer',()=>modal.close()],['Rechercher',runSearch,'primary']]);
   modal.addEventListener('close',()=>{if(sourceSearch===state)dismissSourceSearch()},{once:true});
   field.focus();field.select();
   if(initial)runSearch()
 }
 function showSourceHits(e){
   const state=sourceSearch;
   if(!state?.waiting||state.owner!==desk||state.ticket!==e.ticket||state.thread!==app.thread)return;
   state.waiting=false;state.field.readOnly=false;
   if(e.error||!e.success){state.status.textContent=e.error||'Recherche interrompue.';return}
   const rows=(e.results?.hits||[]).filter(r=>validPath(r.path)&&levelAllowed(r.path)&&Number.isSafeInteger(r.line)&&r.line>0);
   state.status.textContent=e.results?.truncated?'60 premières lignes trouvées. Précise la recherche pour voir la suite.':
     rows.length?(rows.length===1?'1 ligne trouvée.':rows.length+' lignes trouvées.'):'Aucun résultat dans les sources enregistrées.';
   for(const hit of rows){
     const title=label(hit.path)+' · '+hit.line;
     const entry=button(null,title,()=>{
       if(sourceSearch!==state||state.owner!==desk||state.thread!==app.thread||!levelAllowed(hit.path))return;
       modal.close();
       // Un onglet modifié reste prioritaire sur la copie disque.
       const doc=desk.tabs.get(hit.path);
       if(dirty(doc))toast('Brouillon conservé. Le numéro de ligne correspond à la version enregistrée.');
       openFile(hit.path,hit.line)
     },'dev-hit',true);
     entry.append(el('code','',hit.excerpt));state.hits.append(entry)
   }
 }
 function permissions(){
   const current=desk,box=dialog('Droits du projet');
   const apply=(op,data)=>{if(current===desk)request(op,data)};
   box.append(el('p','',desk.name+' · Les droits sont contrôlés par Issou.AI à chaque opération.'));
   for(const [key,[name,description]] of Object.entries(levels)){
     const selected=key===desk.level,b=button(selected?'check':'circle',name,()=>{
       if(dirtyOutside(key))return toast('Enregistre ou ferme les fichiers externes modifiés avant de réduire les droits.');
       modal.close();
       if(key==='extended'&&!current.grants.length)apply('grant',{});
       else apply('access',{level:key})
     },'dev-level');
     const text=el('span','',name);text.append(el('small','',description));b.append(text);
     b.setAttribute('aria-pressed',String(selected));b.dataset.level=key;box.append(b)
   }
   box.append(el('h3','','Dossiers supplémentaires'));
   for(const grant of desk.grants){
     const row=el('div','dev-grant');row.append(el('span','',grant.name),button(null,'Révoquer',()=>{
       if(dirtyOutside('',grant.id))return toast('Enregistre ou ferme les fichiers modifiés dans ce dossier avant de le révoquer.');
       choice('Révoquer cet accès ?',grant.name,()=>apply('revoke',{grant:grant.id}),'Révoquer')
     },'secondary',true));box.append(row)
   }
   actionRow(box,[['Fermer',()=>modal.close()],['Ajouter un dossier',()=>{modal.close();apply('grant',{})},'primary']])
 }
 function list(path,offset=0){
   if(!desk||!levelAllowed(path))return;
   const page=desk.pages.get(path);
   if(page?.pending){if(!offset)desk.refresh.add(path);return}
   desk.pages.set(path,{...page,pending:true,offset});
   request('list',{path,offset})
 }
 function refresh(){
   if(!desk)return;
   for(const path of desk.expanded)if(levelAllowed(path))list(path);
   for(const doc of desk.tabs.values())if(!dirty(doc)&&!doc.saving)read(doc.path);
 }
 function mergePage(page,e){
   const items=new Map((page.offset?page.entries:[])?.map(it=>[it.path,it]));
   for(const it of e.entries||[])items.set(it.path,it);
   return {entries:[...items.values()],more:!!e.more,offset:page.offset+(e.entries||[]).length,pending:false}
 }
 function tree(){
   const root=$('#devTree'),q=desk.filter.trim().toLowerCase();
   root.replaceChildren();
   function row(item,depth){
     const {dir,path,name}=item,open=desk.expanded.has(path);
     const b=button(dir?(open?'down':'right'):'file',name,()=>{
       if(!dir){openFile(path);return}
       if(open)desk.expanded.delete(path);
       else {desk.expanded.add(path);if(!desk.pages.has(path))list(path)}
       tree()
     },'dev-entry',true);
     b.title=label(path);b.dataset.path=path;
     b.style.setProperty('--depth',Math.min(depth,6));
     if(dir){b.setAttribute('aria-expanded',String(open));b.insertBefore(icon('folder'),b.lastChild)}
     else if(desk.focus===path)b.setAttribute('aria-current','true');
     root.append(b);if(dir&&open&&!q)branch(path,depth+1)
   }
   function branch(path,depth){
     const page=desk.pages.get(path);
     for(const item of page?.entries||[])row(item,depth);
     if(page?.pending)root.append(el('small','','Chargement…'));
     else if(page?.error)root.append(button('retry','Réessayer',()=>list(path,page.offset),'dev-entry',true));
     else if(page?.more)root.append(button('plus','Afficher la suite',()=>{list(path,page.offset);tree()},'dev-entry dev-more',true));
     else if(!page?.entries?.length)root.append(el('small','','Dossier vide'))
   }
   if(q){
     for(const page of desk.pages.values())for(const item of page.entries||[])if(label(item.path).toLowerCase().includes(q))row(item,0);
     if(!root.childElementCount)root.append(el('small','','Aucun chemin chargé ne correspond.'));
     return
   }
   branch('',0);
   if((desk.base_level||desk.level)==='extended')for(const g of desk.grants)row({dir:true,path:'@'+g.id,name:g.name},0)
 }
 function file(path,raw,revision){
   const bom=raw.startsWith('\ufeff')?'\ufeff':'',body=raw.slice(bom.length);
   const separators=body.match(/\r\n|\n|\r/g)||[],eol=separators[0]||'\n';
   const text=body.replace(/\r\n?/g,'\n');
   return {path,text,base:text,revision,bom,eol,mixed:separators.some(s=>s!==eol),x:0,y:0,start:0,end:0}
 }
 function content(doc){return doc.bom+doc.text.replace(/\n/g,doc.eol)}
 function read(path,reload=false){
   if(!levelAllowed(path)||desk.reads.has(path))return;
   const doc=desk.tabs.get(path);
   desk.reads.set(path,{doc,text:doc?.text,revision:doc?.revision,reload});
   request('read',{path})
 }
 function openFile(path,line){
   if(!desk||!path||!levelAllowed(path))return;
   if(desk.tabs.has(path)){select(path,line);return}
   desk.target=path;desk.line=line;
   read(path)
 }
 function select(path,line,passive=false){
   if(path&&!desk.tabs.has(path))return;
   remember();desk.focus=path;desk.target='';desk.view='code';endSearch(false);
   if(!passive&&$('#workspace').clientWidth<510)desk.explorer=false;
   layout();tree();editor();rememberTabs();
   if(!path||passive)return;
   const box=$('#devSource');
   box.focus({preventScroll:true});
   if(line){
     const rows=box.value.split('\n'),n=Math.max(0,Math.min(rows.length-1,Number(line)-1));
     const start=n?rows.slice(0,n).join('\n').length+1:0;
     box.setSelectionRange(start,start+rows[n].length);
     box.scrollTop=Math.max(0,n*lineHeight()-box.clientHeight/3);box.scrollLeft=0;updatePosition()
   }
 }
 function closeTab(doc){
   const current=desk;
   const remove=()=>{
     if(current!==desk||desk.tabs.get(doc.path)!==doc)return;
     desk.tabs.delete(doc.path);desk.reads.delete(doc.path);
     if(desk.focus===doc.path)select([...desk.tabs.keys()].at(-1)||'');else tabs();
     announceDirty();rememberTabs()
   };
   if(doc.saving)return toast('L’enregistrement est en cours.');
   if(dirty(doc))choice('Fermer sans enregistrer ?',label(doc.path)+' contient des modifications non enregistrées.',remove,'Fermer sans enregistrer');
   else remove()
 }
 function newFile(){
   const current=desk,box=dialog('Nouveau fichier');
   box.append(el('p','','Indique un chemin relatif dans le projet ou dans un dossier autorisé.'));
   const root=el('select');root.setAttribute('aria-label','Dossier de création');
   const option=el('option','',desk.name);option.value='';root.append(option);
   if((desk.base_level||desk.level)==='extended')for(const g of desk.grants){
     const opt=el('option','',g.name);opt.value='@'+g.id+'/';root.append(opt)
   }
   if(root.options.length>1)box.append(root);
   const input=el('input');input.placeholder='src/main.rs';input.setAttribute('aria-label','Chemin du fichier');box.append(input);
   const create=()=>{
     if(current!==desk)return modal.close();
     const path=input.value.trim().replace(/\\/g,'/');
     if(!validPath(path)||path.startsWith('@')){input.setCustomValidity('Indique un chemin relatif sans remonter au dossier parent.');input.reportValidity();return}
     const name=root.value+path;
     if(!levelAllowed(name))return;
     modal.close();
     if(!desk.tabs.has(name))desk.tabs.set(name,file(name,'',''));
     select(name);announceDirty()
   };
   input.oninput=()=>input.setCustomValidity('');
   input.onkeydown=e=>{if(e.key==='Enter')create()};
   actionRow(box,[['Annuler',()=>modal.close()],['Créer un onglet',create,'primary']]);input.focus()
 }
 function validPath(path){
   return !!path&&!/[<>:"\\|?*\x00-\x1f]/.test(path)&&path.split('/').every(part=>part&&part!=='.'&&part!=='..')
 }
 function reload(){
   const doc=active(),current=desk;
   if(!doc||doc.saving)return;
   const go=()=>{if(current===desk&&desk.tabs.get(doc.path)===doc)read(doc.path,true)};
   if(dirty(doc))choice('Relire la version sur disque ?', 'Les modifications non enregistrées de '+label(doc.path)+' seront remplacées si la lecture aboutit.',go,'Relire');
   else go()
 }
 function save(doc=active()){
   if(!doc||doc.saving||!dirty(doc)||!levelAllowed(doc.path))return;
   if(doc.mixed)return toast('Les fins de ligne de ce fichier sont mixtes. Enregistrement suspendu pour préserver les autres lignes.');
   doc.saving={text:doc.text,thread:app.thread};
   request('save',{path:doc.path,content:content(doc),revision:doc.revision});
   status()
 }
 function tabs(){
   const strip=$('#devTabs');
   strip.replaceChildren();
   for(const [path,doc] of desk.tabs){
     const row=el('div','dev-tab');
     row.dataset.dirty=String(dirty(doc));row.dataset.active=String(path===desk.focus);
     const b=button(null,filename(path),()=>select(path),'dev-tab-name',true);
     b.title=label(path);b.setAttribute('aria-pressed',String(path===desk.focus));
     row.append(b,button('close','Fermer '+filename(path),()=>closeTab(doc)));
     strip.append(row)
   }
   const item=strip.querySelector('[data-active=true]');
   if(item&&item.offsetLeft+item.offsetWidth>strip.scrollLeft+strip.clientWidth)strip.scrollLeft=item.offsetLeft+item.offsetWidth-strip.clientWidth;
   if(item&&item.offsetLeft<strip.scrollLeft)strip.scrollLeft=item.offsetLeft
 }
 function currentTurn(){
   return app.turns.findLast(t=>t.mode==='dev'&&t.project===desk.id)
 }
 function status(){
   const d=active(),turn=currentTurn();
   const running=turn&&app.active?.id===turn.id;
   const state=$('#devState'),language=d?languages[d.path.split('.').at(-1).toLowerCase()]||'Texte':'';
   const msg=d?.saving?'Enregistrement…':dirty(d)?(d.revision?'Modifié · non enregistré':'Nouveau · non enregistré'):
     d?'Révision '+d.revision.slice(0,8)+' · sur disque':'Projet local';
   state.textContent=desk.notice||msg+(running?' · '+(app.active.label||'En cours'):'');
   state.title=state.textContent;
   state.dataset.tone=desk.error?'error':dirty(d)?'dirty':'';
   $('#devFormat').textContent=d?[language,'UTF-8'+(d.bom?' BOM':''),d.mixed?'Mixte':d.eol==='\r\n'?'CRLF':d.eol==='\r'?'CR':'LF'].join(' · '):'';
   $('#devSave').disabled=!dirty(d)||!!d?.saving||!!d?.mixed;
   $('#devRevert').disabled=!d||!!d.saving;
   updatePosition()
 }
 function updatePosition(){
   const box=$('#devSource'),d=active();
   const before=d&&desk.view==='code'?box.value.slice(0,box.selectionStart):null;
   $('#devPosition').textContent=before===null?'':'Ln '+(before.split('\n').length)+' · Col '+(before.length-before.lastIndexOf('\n'))
 }
 function lineHeight(){return parseFloat(getComputedStyle($('#devSource')).lineHeight)||21}
 function syncScroll(){
   const box=$('#devSource'),pre=$('#devHighlight');
   $('#devLines').scrollTop=pre.scrollTop=box.scrollTop;
   pre.scrollLeft=box.scrollLeft
 }
 // Les jetons colorés sont des nœuds texte. Même le HTML fourni par un
 // fichier non fiable reste inerte, tout comme les sorties du terminal.
 function paint(){
   const doc=active(),source=$('#devSource'),pre=$('#devHighlight');
   if(!doc||visual!==doc)return;
   const text=doc.text,n=text.split('\n').length;
   if($('#devLines').dataset.count!==String(n)){
     $('#devLines').dataset.count=String(n);
     $('#devLines').textContent=Array.from({length:n},(_,i)=>i+1).join('\n')
   }
   const plain=text.length>120000||n>5000;
   source.classList.toggle('dev-plain',plain);
   pre.replaceChildren();
   if(!plain){
     const frag=document.createDocumentFragment(),regex=/(?:\/\/|#)[^\n]*|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|\b(?:pub|use|mod|fn|def|from|import|self|crate|let|mut|int|void|bool|string|enum|trait|type|impl|struct|class|static|async|await|function|const|var|interface|for|in|while|if|else|elif|match|case|break|continue|return|yield|raise|try|except|catch|new|None|Some|True|False|true|false|null|export|package|public|private|switch)\b|\b\d+(?:\.\d+)?\b|\b[a-zA-Z_]\w*(?=\s*\()/g;
     let cursor=0,count=0;
     for(const m of text.matchAll(regex)){
       if(++count>6500)break;
       const s=m[0],cls=/^(#|\/\/)/.test(s)?'comment':/^["']/.test(s)?'string':/^\d/.test(s)?'number':
         /^\s*\(/.test(text.slice(m.index+s.length,m.index+s.length+12))?'call':'keyword';
       frag.append(text.slice(cursor,m.index),el('span','syntax-'+cls,s));
       cursor=m.index+s.length
     }
     frag.append(text.slice(cursor),'\n');pre.append(frag)
   }
   syncScroll()
 }
 function edit(){
   const doc=active();
   if(!doc||visual!==doc)return;
   const was=dirty(doc);
   doc.text=$('#devSource').value;
   if(!desk.error)desk.notice='';
   if(was!==dirty(doc)){tabs();announceDirty()}
   status();
   if(!$('#devSearchBar').hidden)find(false);
   cancelAnimationFrame(paintFrame);
   paintFrame=requestAnimationFrame(paint)
 }
 function previewChange(before,after,isNew=false){
   const a=isNew?[]:before.split('\n'),b=after.split('\n');
   let start=0,end=0;
   while(start<a.length&&start<b.length&&a[start]===b[start])start++;
   while(end<a.length-start&&end<b.length-start&&a[a.length-1-end]===b[b.length-1-end])end++;
   const left=a.slice(start,a.length-end),right=b.slice(start,b.length-end);
   return ['@@ -'+(start+1)+','+left.length+' +'+(start+1)+','+right.length+' @@',
     ...left.map(v=>'- '+v),...right.map(v=>'+ '+v)].join('\n')
 }
 function patch(){
   const root=$('#devPatch'),doc=active();
   const diff=currentTurn()?.extra?.diff;
   const fromTurn=Array.isArray(diff)?diff.map(f=>'--- '+f.file+'\n'+(Array.isArray(f.patch)?f.patch.join('\n'):f.patch||'')+(f.partial?'\nAperçu limité.':'')).join('\n'):'';
   const text=dirty(doc)?'Brouillon de '+label(doc.path)+' · comparaison avec la révision ouverte\n'+previewChange(doc.base,doc.text,!doc.revision):
     desk.patch||fromTurn||'Aucune modification à comparer.';
   root.replaceChildren();
   const lines=text.split('\n');
   for(const line of lines.slice(0,2000)){
     const cls=line[0]==='+'?'plus':line[0]==='-'?'minus':line.startsWith('@@')?'range':'';
     root.append(el('span',cls,line+'\n'))
   }
   if(lines.length>2000)root.append(el('span','range','Aperçu limité à 2 000 lignes.'))
 }
 function editor(){
   const doc=active(),box=$('#devSource'),code=desk.view==='code';
   for(const b of $$('.dev-choice[data-view]'))b.setAttribute('aria-pressed',String(desk.view===b.dataset.view));
   $('#devCrumbs').hidden=!doc;
   $('#devPath').textContent=$('#devPath').title=doc?label(doc.path):'';
   $('#devSearch').disabled=!code;
   $('#devBlank').hidden=!!doc||!code;
   $('#devBlank').replaceChildren(el('span','','Choisis un fichier dans l’explorateur.'),button('plus','Nouveau fichier',newFile,'secondary',true));
   $('#devPatch').hidden=code;$('#devCode').hidden=!code||!doc;
   if(!code)patch();
   if(doc&&code){
     if(visual!==doc){
       visual=doc;box.value=doc.text;box.readOnly=doc.mixed;
       box.setSelectionRange(doc.start,doc.end,doc.direction);
       paint();box.scrollLeft=doc.x;box.scrollTop=doc.y
     }
     syncScroll()
   }else visual=null;
   tabs();status()
 }
 function find(jump=true){
   const q=$('#devFind').value,body=active()?.text||'';
   searchHit=-1;searchRows=[];
   if(q)for(let i=body.indexOf(q);i>=0;i=body.indexOf(q,i+q.length))searchRows.push(i);
   $('#devMatches').textContent=q?'0 / '+searchRows.length:'';
   if(jump&&searchRows.length)next(1)
 }
 function next(direction){
   if(!searchRows.length)return;
   searchHit=searchHit<0?(direction>0?0:searchRows.length-1):(searchHit+direction+searchRows.length)%searchRows.length;
   const box=$('#devSource'),start=searchRows[searchHit],end=start+$('#devFind').value.length;
   box.setSelectionRange(start,end);
   box.scrollTop=Math.max(0,(box.value.slice(0,start).split('\n').length-1)*lineHeight()-box.clientHeight/3);
   const prefix=box.value.slice(box.value.lastIndexOf('\n',start-1)+1,start);
   const col=prefix.replace(/\t/g,'    ').length;
   box.scrollLeft=Math.max(0,col*parseFloat(getComputedStyle(box).fontSize)*.59-box.clientWidth/3);
   $('#devMatches').textContent=(searchHit+1)+' / '+searchRows.length;
   updatePosition()
 }
 function startSearch(){
   if(!active())return;
   if(desk.view!=='code'){desk.view='code';editor()}
   $('#devSearchBar').hidden=false;
   const box=$('#devSource'),selection=box.value.slice(box.selectionStart,box.selectionEnd);
   if(selection&&!selection.includes('\n'))$('#devFind').value=selection;
   $('#devFind').select();find()
 }
 function endSearch(focus=true){
   $('#devSearchBar').hidden=true;searchHit=-1;searchRows=[];
   if(focus)$('#devSource').focus()
 }
 // Seuls les emplacements relatifs subissent une demande de lecture.
 // Je n’interprète jamais les codes de contrôle de la sortie d’un outil.
 function diagnostic(line){
   const py=/File "([^"\n]{1,1024})", line (\d+)/.exec(line);
   const ref=py||/^(?:\s*(?:-->|:::)\s*)?\s*([^:\n]{1,1024}?)(?::|\()(\d+)(?:[:,)]|$)/.exec(line);
   if(!ref)return;
   const path=ref[1].trim().replace(/\\/g,'/').replace(/^\.\//,''),num=Number(ref[2]);
   if(validPath(path)&&num>0&&num<=1e7)return {path,line:num}
 }
 function reportLog(root,text){
   for(const line of text.split('\n')){
     const link=diagnostic(line);
     if(link&&levelAllowed(link.path))root.append(button(null,line,()=>openFile(link.path,link.line),'dev-link',true));
     else root.append(line+'\n')
   }
 }
 function evidence(){
   if(!desk)return;
   const turn=currentTurn(),live=turn&&app.active?.id===turn.id?app.active:null;
   const list=live?.activity||turn?.activity||[];
   const items=live?.extra?.checks||turn?.extra?.checks||[];
   const checks=$('#devChecks'),actors=$('#devAgents');
   const opened=new Set([...checks.querySelectorAll('details[open]')].map(r=>r.dataset.index));
   checks.replaceChildren();actors.replaceChildren();
   $('[data-pane=agents]').textContent=turn?.multi_agent?'Agents':'Activité';
   const proof=turn?.extra;
   if(proof?.workspace&&!live&&proof.revision){
     const n=proof.tests||0;
     const summary=el('div','dev-proof');
     summary.dataset.result=proof.verified?'passed':'partial';
     summary.append(icon(proof.verified?'check':'notice'),
       el('b','',proof.verified?'Contrôles réussis':'Validation incomplète'),
       el('span','',n+' test'+(n>1?'s':'')+' · révision '+proof.revision.slice(0,10)));
     checks.append(summary)
   }
   if(!items.length&&(!proof?.workspace||live||turn.info)){
     const note=el('div','dev-note');
     reportLog(note,live?.label||turn?.info||'Les résultats des contrôles du projet apparaîtront ici.');
     checks.append(note)
   }
   for(const [i,item] of items.entries()){
     const row=el('details'),head=el('summary','',item.summary||item.stage||'Contrôle '+(i+1));
     head.prepend(icon(item.ok?'check':'notice'));head.dataset.ok=String(item.ok);
     if(Number.isFinite(item.secs))head.append(el('small','',item.secs.toLocaleString('fr-FR')+' s'));
     const pre=el('pre');reportLog(pre,item.text||'Aucune sortie détaillée.');
     row.dataset.index=String(i);row.open=opened.has(String(i))||!item.ok&&i===items.length-1;
     row.append(head,pre);checks.append(row)
   }
   if(!list.length)actors.append(el('div','dev-note','Aucune action enregistrée pour ce projet dans ce fil.'));
   for(const step of [...list].reverse()){
     const row=el('div','dev-step');
     row.append(el('time','',Activity.clock(step.active_ms||0)),el('b','',Activity.actor(turn,step)),el('span','',step.label||''));
     actors.append(row)
   }
   status()
 }
 function pane(){
   const folded=desk.folded;
   for(const b of $$('[data-pane]'))b.setAttribute('aria-pressed',String(!folded&&desk.pane===b.dataset.pane));
   $('#devChecks').hidden=folded||desk.pane!=='checks';
   $('#devTerminal').hidden=folded||desk.pane!=='terminal';
   $('#devAgents').hidden=folded||desk.pane!=='agents';
   $('#devDesk').classList.toggle('dev-folded',folded);
   const btn=$('#devFold');btn.setAttribute('aria-expanded',String(!folded));
   btn.title=folded?'Afficher le volet inférieur':'Réduire le volet inférieur';
   btn.setAttribute('aria-label',btn.title);
   if(!folded&&desk.pane==='terminal')terminal()
 }
 function terminal(){
   const box=$('#devConsole'),input=$('#devCommand');
   const stick=box.scrollHeight-box.scrollTop-box.clientHeight<48;
   box.textContent=desk.log;
   if(stick)box.scrollTop=box.scrollHeight;
   $('#devStop').disabled=!desk.running;
   input.placeholder=desk.running?'Entrée du processus…':desk.level==='full'?'Commande sur le PC · accord requis…':'Commande sur une copie isolée…';
   input.setAttribute('aria-label',input.placeholder);
   $('#devRun').title=desk.running?'Envoyer une ligne · Entrée':'Lancer la version sur disque · Entrée';
   $('#devRun').setAttribute('aria-label',$('#devRun').title);
   $('#devRun').replaceChildren(icon(desk.running?'send':'play'))
 }
 function log(s,text){
   s.log=(s.log+text).slice(-180000);
   if(s===desk)terminal()
 }
 function replay(turn){
   if(!project()||project()!==turn.project||turn.thread!==app.thread||!turn.extra?.verified||!turn.extra.launch){
     toast('Rouvre le projet correspondant à cette réponse.');return
   }
   if(app.active||app.pending||desk.running){toast('Une opération est déjà en cours.');return}
   if(!ready())return;
   const current=desk;
   choice('Essayer cette version ?', 'Le programme s’ouvrira dans une copie isolée. Les données saisies pendant cet essai disparaîtront à sa fermeture.',()=>{
     if(desk!==current||turn.thread!==app.thread||desk.running||!ready())return;
     desk.running=true;desk.runThread=app.thread;desk.pane='terminal';desk.folded=false;
     visible(true);pane();log(desk,'\n❯ Essai de la version vérifiée\n');request('run',{turn:turn.id})
   },'Lancer la copie')
 }
 function run(){
   const current=desk,box=$('#devCommand'),command=box.value;
   if(!command.trim()&&!current.running)return;
   function execute(){
     if(current!==desk||desk.running)return;
     current.running=true;current.runThread=app.thread;box.value=current.command='';
     log(current,'\n❯ '+command+'\n');request('run',{command})
   }
   if(current.running){
     request('input',{content:command});
     box.value=current.command='';return
   }
   if([...current.tabs.values()].some(dirty)){
     choice('Quelle version exécuter ?','Les brouillons restent ouverts. Pour exécuter tes modifications, annule et enregistre-les d’abord.',execute,'Lancer la version sur disque')
   }else execute()
 }
 function draw(){
   tree();editor();evidence();pane()
 }
 function fail(message,path=''){
   if(desk){desk.error=true;desk.notice=message;desk.problem=path;status()}
   toast(message)
 }
 function clearNotice(s,path=''){
   if(s.problem&&path&&s.problem!==path)return;
   const notice=$('#toast');
   if(s.notice&&notice.textContent===s.notice)notice.hidden=true;
   s.error=false;s.notice='';s.problem=''
 }
 function fileRead(e){
   const saved=desk.reads.get(e.path);
   if(!saved)return;
   desk.reads.delete(e.path);
   if(desk.restoring?.pending.delete(e.path)){
     // Un fichier supprimé, non textuel ou inaccessible ne doit pas empêcher
     // l’ouverture des autres onglets ni écraser un brouillon créé entre-temps.
     if(!e.error&&e.success!==false&&e.revision&&typeof e.content==='string'&&levelAllowed(e.path)&&!desk.tabs.has(e.path)){
       desk.tabs.set(e.path,file(e.path,e.content,e.revision));
       if(desk.target===e.path)select(e.path,desk.line)
     }else if(desk.target===e.path)desk.target='';
     finishReopen();return
   }
   if(e.error||e.success===false)return fail(e.error||'Lecture impossible.',e.path);
   if(!levelAllowed(e.path)||typeof e.content!=='string'||!e.revision)return;
   const old=desk.tabs.get(e.path);
   if(old!==saved.doc||old&&(old.saving||old.text!==saved.text||old.revision!==saved.revision||dirty(old)&&!saved.reload))return;
   const doc=file(e.path,e.content,e.revision);
   if(old){
     remember();
     for(const key of ['start','end','direction','x','y'])doc[key]=old[key]
   }
   desk.tabs.set(e.path,doc);
   clearNotice(desk,e.path);
   if(desk.target===e.path)select(e.path,desk.line);
   else if(desk.focus===e.path){endSearch(false);editor()}else tabs();
   announceDirty();rememberTabs()
 }
 function savedFile(s,e){
   const doc=s.tabs.get(e.path);
   if(!doc?.saving||doc.saving.thread!==e.thread)return;
   const pendingSave=doc.saving;
   doc.saving=null;
   if(e.error||e.success===false||!e.revision){
     s.notice=e.error||'Impossible de vérifier la version enregistrée.';s.error=true;
     if(s===desk)fail(s.notice,e.path);else toast(s.name+' · '+s.notice);
     return
   }
   doc.base=pendingSave.text;doc.revision=e.revision;
   clearNotice(s,e.path);s.patch=typeof e.patch==='string'?e.patch:'';
   announceDirty();
   if(s!==desk){s.pages.clear();return}
   if(s.view==='patch')patch();
   status();tabs();rememberTabs();
   const parent=e.path.includes('/')?e.path.slice(0,e.path.lastIndexOf('/')):'';
   if(!desk.pages.has(parent))list('');else list(parent)
 }
 function workspace(e){
   if(e.op==='dirty')return;
   const session=sessions.get(e.project);
   // Les accusés d’écriture et les sorties asynchrones vont uniquement
   // à l’onglet ou au processus à leur origine, même après un changement de fil.
   if(e.op==='save'&&session&&e.path)return savedFile(session,e);
   if(e.id&&['run','patch'].includes(e.op)){
     if(!session||!app.active||app.active.id!==e.id||app.active.thread!==e.thread||app.active.project!==e.project)return;
     if(e.op==='run'){
       const fin=e.error?'\n'+e.error+'\n':e.done&&typeof e.success==='boolean'?
         (e.success?'\nCommande terminée.\n':'\nCommande en échec.\n'):'';
       log(session,(e.output||'')+fin)
     }
     else if(typeof e.patch==='string'){
       session.patch=e.patch;
       if(session===desk){if(desk.view==='patch')patch();refresh()}
     }
     return
   }
   if(e.op==='run'&&session?.running&&session.runThread===e.thread){
     if(e.done||e.error)session.running=false;
     log(session,(e.output||'')+(e.error?'\n'+e.error+'\n':'')+(e.done&&!e.error?(e.success===false?'\nCommande en échec.\n':'\nCommande terminée.\n'):''));
     if(session===desk&&!session.running){request('current');refresh()}
     return
   }
   if(e.thread!==app.thread)return;
   const transition=transitions.has(e.op);
   if(transition){
     if(e.op!==pending)return;
     pending='';
     if(e.cancelled)return
   }else if(!desk||e.project!==desk.id)return;
   if(e.op==='search')return showSourceHits(e);
   if(e.op==='tabs'){
     if(e.error){desk.lastTabs='';toast('Les onglets n’ont pas pu être mémorisés dans le profil du projet.')}
     return
   }
   if(e.op==='read'&&e.path)return fileRead(e);
   if(e.op==='list'&&typeof e.path==='string'){
     const page=desk.pages.get(e.path);
     if(!page?.pending||!levelAllowed(e.path)||Number.isInteger(e.offset)&&page.offset!==e.offset)return;
     if(!e.error&&e.success!==false)desk.pages.set(e.path,mergePage(page,e));
     else{page.pending=false;page.error=true;fail(e.error||'Dossier indisponible.')}
     if(desk.refresh.delete(e.path))list(e.path);
     tree();return
   }
   if(e.error||e.success===false){
     if(desk){
       if(e.op==='run'){desk.running=false;log(desk,(e.error||'Commande refusée.')+'\n')}
       if(e.op==='save')for(const doc of desk.tabs.values())doc.saving=null;
       if(e.op==='read')desk.reads.clear();
       if(e.op==='list')for(const page of desk.pages.values())if(page.pending){page.pending=false;page.error=true}
     }
     fail(e.error||'Opération interrompue.');return
   }
   if(transition&&(!e.project||e.op==='close')){shown=false;use(null);return}
   if(transition||['access','grant','revoke'].includes(e.op)){
     const s=session||fresh(e.project);
     if(e.name)s.name=e.name;
     if(typeof e.patch==='string')s.patch=e.patch;
     if(Array.isArray(e.entries))s.pages.set('',mergePage({offset:0},e));
     if(e.base_level)s.base_level=e.base_level;else if(e.level!=='full')s.base_level=e.level;
     if(Object.hasOwn(levels,e.level))s.level=e.level;
     if(Array.isArray(e.grants))s.grants=e.grants;
     sessions.set(s.id,s);
     if(['open','new','sample','import'].includes(e.op)||transition&&desk!==s&&innerWidth>=1008)shown=true;
     use(s);
     for(const path of s.pages.keys())if(!levelAllowed(path))s.pages.delete(path);
     for(const path of s.tabs.keys())if(!levelAllowed(path)&&!dirty(s.tabs.get(path)))s.tabs.delete(path);
     if(!levelAllowed(s.focus))s.focus='';
     if(!transition){refresh();rememberTabs()}
     else reopen(e);
     draw()
   }
 }
 function handle(e){
   if(e.type==='workspace')return workspace(e);
   if(e.type==='history'||e.type==='started'){
     if(thread!==app.thread){
       thread=app.thread;
       if(desk){
         desk.reads.clear();desk.refresh.clear();desk.restoring=null;
         for(const [path,page] of desk.pages)if(page.pending)desk.pages.delete(path)
       }
       if(e.type==='history'||e.turn.project!==desk?.id)use(null);
       request('current')
     }else if(e.type==='history')request('current');
     if(desk&&enabled())evidence();
     return
   }
   if(!desk){
     if(e.type==='finished'&&importButton)importButton.hidden=!app.turns.some(legacy);
     return
   }
   if(e.type==='finished'&&e.turn.project===desk.id){
     if(!pending)request('current');
     refresh();evidence()
   }else if(['activity','step','status'].includes(e.type)&&app.active?.thread===app.thread&&app.active?.id===e.id)evidence()
 }
 function shortcut(e){
   if(!desk||!shown||!enabled())return false;
   if(e.key==='Escape'&&!$('#devSearchBar').hidden){e.preventDefault();endSearch();return true}
   if(!$('#workspace').contains(e.target)||!e.ctrlKey)return false;
   if(e.shiftKey&&e.key.toLowerCase()==='f'){e.preventDefault();searchSources();return true}
   const handlers={s:()=>save(),f:()=>startSearch(),n:newFile};
   const command=handlers[e.key.toLowerCase()];
   if(!command)return false;
   e.preventDefault();command();return true
 }
 function init(){
   $('#workspaceToggle').onclick=()=>visible(!shown);
   $('#devHint').onclick=()=>visible(true);
   $('#devBack').onclick=$('#devHide').onclick=()=>visible(false);
   $('#devProject').onclick=projectMenu;
   $('#devAccess').onclick=permissions;
   $('#devOpen').onclick=()=>request('open');
   $('#devNew').onclick=()=>request('new');
   importButton=button('code','Importer une archive Python',importArchive,'secondary',true);
   importButton.hidden=true;
   $('#devWelcome').append(importButton);
   $('#devCreate').onclick=newFile;
   $('#devRefresh').onclick=()=>{clearNotice(desk);refresh();status()};
   $('#devExplore').onclick=()=>{desk.explorer=!desk.explorer;layout()};
   $('#devFilter').oninput=e=>{desk.filter=e.target.value;tree()};
   $('#devFilter').title='Filtrer les chemins chargés · Entrée pour rechercher dans les sources';
   $('#devFilter').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing&&e.target.value.trim()){e.preventDefault();searchSources(e.target.value)}};
   $('#devSave').onclick=()=>save();
   $('#devRevert').onclick=reload;
   $('#devSearch').onclick=startSearch;
   $('#devEndSearch').onclick=()=>endSearch();
   $('#devFind').oninput=()=>find();
   $('#devFind').onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();next(e.shiftKey?-1:1)}};
   $('#devNext').onclick=()=>next(1);
   $('#devPrev').onclick=()=>next(-1);
   $('#devSource').oninput=edit;
   $('#devSource').onscroll=syncScroll;
   $('#devSource').onselect=$('#devSource').onkeyup=$('#devSource').onclick=updatePosition;
   for(const b of $$('.dev-choice[data-view]'))b.onclick=()=>{
     remember();endSearch(false);desk.view=b.dataset.view;editor()
   };
   for(const b of $$('[data-pane]'))b.onclick=()=>{
     desk.pane=b.dataset.pane;desk.folded=false;pane();
     if(desk.pane==='terminal')$('#devCommand').focus()
   };
   $('#devFold').onclick=()=>{desk.folded=!desk.folded;pane()};
   $('#devCommand').oninput=e=>desk.command=e.target.value;
   $('#devCommand').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();run()}};
   $('#devRun').onclick=run;$('#devStop').onclick=()=>request('stop');
   const split=$('#devSplit');
   split.onpointerdown=e=>{if(!e.button)split.setPointerCapture(e.pointerId)};
   split.onpointermove=e=>{if(split.hasPointerCapture(e.pointerId))widthTo(innerWidth-e.clientX-4)};
   split.onlostpointercapture=()=>particles();
   split.ondblclick=()=>{ratio=.55;layout();resizeInput();particles()};
   split.onkeydown=e=>{
     const dx={ArrowLeft:24,ArrowRight:-24,Home:-Infinity,End:Infinity}[e.key];
     if(dx){e.preventDefault();widthTo($('#workspace').clientWidth+dx);particles()}
   };
   addEventListener('resize',layout)
 }
 return {init,mode,layout,visible,project,ready,handle,request,openFile,select,save,shortcut,replay}
})();
