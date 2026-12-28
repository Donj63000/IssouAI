'use strict';
// L’interface manipule des identifiants et des chemins relatifs. Rust revalide
// les droits et la révision pour chaque lecture, écriture et citation.
const MemoryPanel=(()=>{
 const maxBytes=2_000_000, encoder=new TextEncoder();
 const sortPaths=new Intl.Collator('fr',{numeric:true});
 const bytes=value=>encoder.encode(value).byteLength;
 const auto=()=>({mode:'auto',ids:[]});
 const base=path=>path.split('/').at(-1);
 const parent=path=>path.slice(0,Math.max(0,path.lastIndexOf('/')));
 const join=(dir,name)=>dir?dir+'/'+name:name;
 const normalize=s=>s.replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n');
 function restoreFormat(original,edited){
   const initial=normalize(original);
   if(initial===edited)return original;
   const bom=original.startsWith('\uFEFF')?'\uFEFF':'';
   if(!original.includes('\r'))return bom+edited;
   const eol=original.match(/\r\n?|\n/)[0];
   if(!original.replaceAll(eol,'').match(/[\r\n]/))return bom+edited.replace(/\n/g,eol);
   // Pour un document mixte, garder aussi les séparateurs des lignes inchangées
   // après une insertion ou une suppression au milieu du texte.
   let last=0;
   while(last<initial.length&&initial.at(-1-last)===edited.at(-1-last))last++;
   const suffix=edited.length-last,offset=initial.length-edited.length;
   let cursor=bom.length,normalized=0;
   return bom+edited.replace(/\n/g,(_,i)=>{
     if(i<suffix&&i>=initial.length-last)return eol;
     const pos=i>=suffix?i+offset:i;
     if(initial[pos]!=='\n')return eol;
     while(normalized<pos){
       cursor+=original.startsWith('\r\n',cursor)?2:1;
       normalized++
     }
     return original.startsWith('\r\n',cursor)?'\r\n':original[cursor]
   })
 }
 function decode(buffer){
   if(buffer.byteLength>maxBytes)throw new Error('La limite est de 2 000 000 octets par fiche.');
   let text;
   try{text=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(buffer)}
   catch{throw new Error('Encodage incompatible. Enregistre le fichier en UTF-8.')}
   if(/[\0-\x08\x0B\x0C\x0E-\x1F]/.test(text))throw new Error('Ce fichier semble contenir des données binaires.');
   return text
 }
 function alternative(path,entries){
   const taken=new Set(entries.map(e=>e.path.toLowerCase()));
   const extension=path.match(/\.(md|txt)$/i)?.[0]||'';
   const stem=path.slice(0,path.length-extension.length);
   for(let i=2;;i++){
     const next=stem+' ('+i+')'+extension;
     if(!taken.has(next.toLowerCase()))return next
   }
 }
 // Une tranche de 64 000 unités UTF-16 tient dans les 550 000 octets du
 // pont même avec des caractères échappés. Ne jamais couper une paire Unicode.
 function* chunks(text){
   for(let start=0;start<text.length;){
     let end=Math.min(start+64000,text.length);
     if(end<text.length&&/[\uD800-\uDBFF]/.test(text[end-1]))end--;
     yield text.slice(start,end);start=end
   }
 }
 const pending=new Map();
 let sequence=0;
 const ticket=()=>Date.now()+'-'+(++sequence);
 function rpc(op,data={},request=ticket()){
   return new Promise((resolve,reject)=>{
     const finish=error=>{pending.delete(request);clearTimeout(timeout);if(error)reject(new Error(error))};
     const timeout=setTimeout(()=>finish('La mémoire locale ne répond pas. Actualise avant de réessayer.'),60000);
     pending.set(request,event=>{
       if(event.op!==op)return;
       finish(event.error);
       if(!event.error)resolve(event)
     });
     try{send('memory',{op,request,...data})}catch(e){finish(e.message)}
   })
 }
 // Le préchargement appartient au profil. Son état survit à la fermeture
 // du gestionnaire et ne prend jamais le verrou des actions sur les fiches.
 let preload={current:0,total:0,done:true,paused:false},indexAction='';
 function renderProgress(){
   const {current,total,done,paused}=preload;
   const row=$('#memoryProgress'),control=$('#memoryIndexToggle'),bar=$('#memoryIndexBar');
   row.hidden=done&&!paused;
   if(row.hidden)return;
   const amount=current.toLocaleString('fr-FR')+' / '+total.toLocaleString('fr-FR');
   $('#memoryIndexLabel').textContent=(paused?'Préchargement en pause':'Préchargement des fiches')+' · '+amount;
   bar.max=Math.max(1,total);bar.value=current;
   control.disabled=Boolean(indexAction);
   control.textContent=paused?'Reprendre':'Suspendre';
   $('#memoryIndexHint').hidden=!paused
 }
 async function toggleIndex(report=warn){
   if(indexAction||preload.done&&!preload.paused)return;
   const initial=preload;
   indexAction=preload.paused?'startIndex':'stopIndex';
   renderProgress();
   try{
     await rpc(indexAction);
     // La suspension reste active pour le profil même si le dernier lot
     // s’est terminé entre le clic et l’accusé de réception.
     if(indexAction==='stopIndex')preload={...preload,done:true,paused:true};
     // Un index déjà à jour ne produit aucun événement au redémarrage.
     // Si le moteur a répondu avant l’accusé, son état reste prioritaire.
     if(preload===initial&&indexAction==='startIndex')preload={...initial,paused:false,done:true}
   }catch(e){report(e)}
   finally{indexAction='';renderProgress()}
 }
 function receive(event){
   if(event.type==='memory')pending.get(event.request)?.(event);
   if(event.type==='memoryProgress'){
     const {current,total}=event;
     if(!Number.isSafeInteger(current)||!Number.isSafeInteger(total)||current<0||total<0)return;
     preload={current:Math.min(current,total),total,done:event.done===true,paused:event.done===true&&event.paused===true};
     renderProgress()
   }
 }
 async function write(data,text,signal){
   if(bytes(text)>maxBytes)throw new Error('La limite est de 2 000 000 octets par fiche.');
   if(signal?.aborted)throw new Error('Import annulé.');
   if(text.length<=64000)return rpc('save',{...data,text});
   const request=ticket();
   let total=0;
   try{
     for(const part of chunks(text)){
       if(signal?.aborted)throw new Error('Import annulé.');
       const ack=await rpc('chunk',{index:total,text:part},request);
       if(ack.index!==total)throw new Error('Envoi incomplet. La fiche reste inchangée.');
       total++
     }
     if(signal?.aborted)throw new Error('Import annulé.');
     return await rpc('save',{...data,total},request)
   }catch(e){
     rpc('cancel',{},request).catch(()=>{});
     throw e
   }
 }

 // Aucun lien, code HTML ou chargement distant dans cet aperçu. Le balisage
 // pris en charge est reconstruit uniquement avec des nœuds de texte.
 function preview(text,markdown){
   const root=el('article','mem-preview selectable');
   if(!markdown){root.append(el('pre','',text));return root}
   const lines=normalize(text.slice(0,120000)).split('\n');
   let fence=null;
   for(const line of lines.slice(0,2000)){
     if(/^\s*(?:\x60{3}|~~~)/.test(line)){
       if(fence)fence=null;
       else {fence=el('pre');root.append(fence)}
     }else if(fence)fence.append(line+'\n');
     else{
       const heading=line.match(/^(#{1,6})\s+(.+)/),bullet=/^\s*[-*+]\s+/.test(line);
       const p=el(heading?'h'+Math.min(6,heading[1].length+1):'p');
       const content=heading?heading[2]:bullet?line.replace(/^\s*[-*+]\s+/,'• '):line;
       for(const part of content.split(/(\*\*[^*]+\*\*|\x60[^\x60]+\x60)/g)){
         if(/^\*\*[^*]+\*\*$/.test(part))p.append(el('strong','',part.slice(2,-2)));
         else if(/^\x60[^\x60]+\x60$/.test(part))p.append(el('code','',part.slice(1,-1)));
         else p.append(part)
       }
       root.append(p)
     }
   }
   if(lines.length>2000||text.length>120000)root.append(el('small','','Aperçu abrégé. Le texte intégral reste disponible dans l’éditeur.'));
   return root
 }
 // Les deux versions sont consultables en entier. Je souligne la zone
 // modifiée sans effectuer une comparaison quadratique sur de gros fichiers.
 function diff(before,after,oldTitle='Avant',newTitle='Après'){
   const a=normalize(before),b=normalize(after);
   let first=0,last=0;
   while(first<a.length&&a[first]===b[first])first++;
   while(last<a.length-first&&last<b.length-first&&a[a.length-last-1]===b[b.length-last-1])last++;
   const layout=el('div','mem-diff');
   for(const [text,title] of [[a,oldTitle],[b,newTitle]]){
     const column=el('section'),view=el('pre','selectable');
     view.append(text.slice(0,first),el('mark','',text.slice(first,text.length-last)),text.slice(text.length-last));
     column.append(el('strong','',title),view);layout.append(column)
   }
   return layout
 }
 const act=(key,title,handler,cls='secondary')=>button(key,title,handler,cls,true);
 function select(label,values,current){
   const control=el('select');control.setAttribute('aria-label',label);
   for(const [key,title] of values)control.append(Object.assign(el('option','',title),{value:key}));
   control.value=current;return control
 }
 function field(title,control){
   const label=el('label','mem-field');
   label.append(el('span','',title),control);return label
 }
 function box(label,checked){
   const input=Object.assign(el('input'),{type:'checkbox',checked});
   const row=el('label','mem-check');row.append(input,el('span','',label));
   return {row,input}
 }
 function ask(title,content,verb,validate=()=>true,danger=false){
   const dlg=$('#memoryAction'),body=$('#memoryAction > div'),error=el('small','mem-error');
   const buttons=el('div','actions');
   return new Promise(resolve=>{
     let result=null;
     const cancel=()=>dlg.close();
     const accept=()=>{
       try{result=validate();dlg.close()}catch(e){error.textContent=e.message}
     };
     const ok=act(null,verb,accept,danger?'primary mem-danger':'primary');
     buttons.append(act(null,'Annuler',cancel),ok);
     $('#memoryActionTitle').textContent=title;
     $('#memoryAction header button').onclick=cancel;
     body.replaceChildren(content,error,buttons);
     dlg.onclose=()=>{body.replaceChildren();resolve(result)};
     dlg.onkeydown=e=>{
       if(e.key==='Enter'&&e.target.tagName==='INPUT'&&!e.isComposing){e.preventDefault();accept()}
     };
     dlg.showModal();
     const first=body.querySelector('input,select')||buttons.firstElementChild;
     first.focus();
     if(first.tagName==='INPUT')first.setSelectionRange(0,first.value.replace(/\.(md|txt)$/i,'').length)
   })
 }
 const question=(title,text,label,danger)=>ask(title,el('p','',text),label,undefined,danger);
 function status(text='',error=false){
   const node=$('#memoryStatus');
   node.textContent=text;node.classList.toggle('mem-error',error)
 }
 function warn(e){status(e.message||String(e),true)}
 const panel=()=>$('#memoryDialog'),content=()=>$('#memoryContent');
 let scope=null,scopeKey='',draft=auto(),scopeSerial=0;
 const target=()=>({thread:app.thread,project:DevDesk.project()});
 function selection(){
   if(!app.thread)return draft;
   return scopeKey===JSON.stringify(target())?scope?.selection:undefined
 }
 function describe(state,dirs){
   if(!state||state.mode==='auto')return 'Automatique';
   if(state.mode==='off')return 'Désactivée';
   const names=dirs.filter(d=>state.ids.includes(d.id)&&d.rules.enabled).map(d=>d.path||'Tous les dossiers');
   return names.length?names.join(' · '):'Aucun dossier disponible'
 }
 function badge(){
   const b=$('#memoryScope'),dirs=scope?.entries||[],state=selection();
   const project=state?.mode==='auto'&&scope?.projectSelection?.mode!=='auto'&&scope?.projectSelection;
   const current=project||state,disabled=dirs.some(d=>!d.path&&!d.rules.enabled)||current?.mode==='off';
   const label=disabled?'Désactivée':describe(current,dirs);
   b.title='Mémoire permanente · '+(project?'Projet · ':'')+label;
   b.setAttribute('aria-label',b.title);
   b.dataset.mode=disabled?'off':current?.mode||'auto';
   b.querySelector('span').textContent=disabled?'Sans mémoire':current?.mode==='custom'?label:'Mémoire · Auto'
 }
 async function sync(force=false){
   if(!app.ready)return;
   const who=target(),key=JSON.stringify(who);
   if(!force&&scopeKey===key)return;
   const serial=++scopeSerial;scopeKey=key;scope=null;badge();
   try{
     const answer=await rpc('scope',who);
     if(serial!==scopeSerial||key!==JSON.stringify(target()))return;
     scope=answer;badge()
   }catch(e){
     if(serial!==scopeSerial)return;
     scopeKey='';$('#memoryScope').title=e.message;
     if(panel().open)warn(e)
   }
 }
 let busy=false,dirty=false,saveCurrent=null,view=0,catalog=[],selected='',tree,body,searchBox;
 let expanded=new Set(['']),filterIds=null,searchId=0,searchTimer;
 const find=id=>catalog.find(e=>e.id===id);
 const byPath=path=>catalog.find(e=>e.path===path);
 const directories=()=>catalog.filter(e=>e.dir).sort((a,b)=>sortPaths.compare(a.path,b.path));
 function run(action){
   return async()=>{
     if(busy)return;
     busy=true;status();content().inert=true;
     try{await action()}catch(e){warn(e)}
     finally{busy=false;content().inert=false}
   }
 }
 async function leave(){
   if(!dirty)return true;
   if(!await question('Abandonner les modifications ?','Tes changements n’ont pas encore été enregistrés. Annuler permet de revenir au brouillon.','Abandonner',true))return false;
   return true
 }
 async function close(){
   if(!busy&&await leave())panel().close()
 }
 function start(kind){
   view++;dirty=false;saveCurrent=null;
   panel().dataset.view=kind;status();content().replaceChildren();
   if(!panel().open)panel().showModal()
 }
 async function choose(){
   if(busy||!await leave())return;
   start('scope');
   const expected=view,where=target();
   status('Lecture des dossiers…');
   await sync(true);
   if(view!==expected||!scope)return;
   status();
   const area=content(),options=el('div','mem-options');
   const tabs=el('div','prefs-pick'),dirs=scope.entries.filter(e=>e.dir);
   const names={thread:'Ce fil',project:'Projet Dev'};
   const selectionText={auto:'Automatique',off:'Désactivée',custom:'Dossiers choisis'};
   function render(kind){
     tabs.querySelectorAll('button').forEach(b=>b.setAttribute('aria-pressed',String(kind===b.dataset.target)));
     const state=kind==='project'?scope.projectSelection:selection()||auto();
     const picker=select('Utilisation de la mémoire',Object.entries(selectionText),state.mode);
     picker.id='memoryMode';
     const hint=el('p'),list=el('div','mem-choice');
     const checked=new Set(state.ids);
     const refresh=()=>{
       list.hidden=picker.value!=='custom';
       hint.textContent=picker.value==='auto'?
         kind==='thread'&&where.project?'Réglage du projet · '+describe(scope.projectSelection,dirs):'Issou cherche les passages utiles dans les dossiers actifs.':
         picker.value==='off'?'Issou ne consultera aucune fiche.':
         'Seuls les dossiers cochés et leurs sous-dossiers actifs seront consultés. Sans sélection, aucune fiche ne sera utilisée.';
     };
     picker.onchange=refresh;refresh();
     for(const d of dirs){
       const {row,input}=box((d.path||'Tous les dossiers')+(d.rules.enabled?'':' · désactivé'),checked.has(d.id));
       input.disabled=!d.rules.enabled;
       input.onchange=()=>input.checked?checked.add(d.id):checked.delete(d.id);
       list.append(row)
     }
     if([...checked].some(id=>!dirs.some(d=>d.id===id&&d.rules.enabled))){
       list.append(el('small','mem-error','Un dossier choisi est désactivé ou introuvable. Il reste exclu de la recherche.'))
     }
     const apply=act('check','Appliquer',run(async()=>{
       if(JSON.stringify(target())!==JSON.stringify(where))throw new Error('Le fil ou le projet a changé. Rouvre la sélection.');
       const next={mode:picker.value,ids:picker.value==='custom'?[...checked]:[]};
       if(kind==='thread'&&!where.thread)draft=next;
       else scope=await rpc('select',{...where,target:kind,selection:next});
       badge();panel().close()
     }),'primary');
     apply.id='memoryApply';
     const actions=el('div','mem-actions');
     actions.append(act('gear','Gérer les fiches',()=>open()),apply);
     options.replaceChildren(picker,hint,list);
     if(kind==='project')options.append(el('small','','Cette association s’applique aux fils du projet laissés en automatique.'));
     options.append(actions)
   }
   for(const [kind,name] of Object.entries(names)){
     if(kind==='project'&&!where.project)continue;
     const b=act(null,name,()=>render(kind),'');b.dataset.target=kind;tabs.append(b)
   }
   area.append(tabs,options);render('thread')
 }
 function setCatalog(entries){
   catalog=entries;
   if(scope){scope.entries=directories();badge()}
 }
 function renderTree(limit=160){
   const active=find(selected);
   const children=new Map();
   for(const item of catalog)if(item.path){
     const key=parent(item.path);
     if(!children.has(key))children.set(key,[]);
     children.get(key).push(item)
   }
   const fragment=document.createDocumentFragment(),query=searchBox.value.trim().toLowerCase();
   const order=(a,b)=>Number(b.dir)-Number(a.dir)||sortPaths.compare(a.path,b.path);
   let count=0;
   function add(item,depth){
     if(++count>limit)return;
     const row=el('div','mem-tree-row');
     row.style.paddingInlineStart=Math.min(depth,6)*12+'px';
     if(!query&&item.dir&&children.has(item.path)){
       const expandedNow=expanded.has(item.path);
       const toggle=button(expandedNow?'down':'right',expandedNow?'Replier':'Déplier',()=>{
         if(expandedNow)expanded.delete(item.path);else expanded.add(item.path);renderTree(limit)
       });
       toggle.setAttribute('aria-expanded',String(expandedNow));row.append(toggle)
     }
     const label=(query?item.path:base(item.path))||'Bibliothèque';
     const entry=act(item.dir?'folder':'file',label,run(async()=>{
       if(!await leave())return;
       if(item.dir)expanded.add(item.path);
       await show(item)
     }),'mem-entry');
     entry.title=item.path||'Bibliothèque';
     entry.setAttribute('aria-current',String(active?.id===item.id));
     row.classList.toggle('mem-current',active?.id===item.id);
     if(item.error||item.pending||!item.rules.enabled){
       entry.append(icon(item.error?'notice':item.pending?'shield':'pause'));
       entry.title+=' · '+(item.error||(item.pending?'Droits limités':'Désactivé'))
     }
     row.append(entry);fragment.append(row);
     if(!query&&item.dir&&expanded.has(item.path)){
       for(const child of (children.get(item.path)||[]).sort(order)){
         add(child,depth+1);
         if(count>limit)break
       }
     }
   }
   if(query){
     for(const item of catalog.filter(e=>e.path.toLowerCase().includes(query)||filterIds?.has(e.id)).sort(order)){
       add(item,0);if(count>limit)break
     }
   }else if(byPath(''))add(byPath(''),0);
   if(count>limit)fragment.append(act('down','Voir la suite',()=>renderTree(limit+160),'mem-entry'));
   if(!count)fragment.append(el('small','','Aucun résultat.'));
   tree.replaceChildren(fragment)
 }
 async function refresh(entry){
   // Un catalogue volumineux peut attendre la fin d’une indexation. Je laisse
   // le fil accessible et j’ignore les résultats d’un panneau déjà fermé.
   const expected=view;
   clearTimeout(searchTimer);searchId++;
   status('Lecture de la bibliothèque…');
   content().inert=true;
   try{
     const result=await rpc('list');
     if(view!==expected||!panel().open)return;
     setCatalog(result.entries);filterIds=null;searchBox.value='';
     await run(()=>show(find(entry?.id)||byPath('')))()
   }catch(e){if(view===expected)warn(e)}
   finally{if(view===expected)content().inert=false}
 }
 function actions(...items){
   const group=el('div','mem-actions');group.append(...items);return group
 }
 async function open(id){
   if(busy||!await leave())return;
   start('library');expanded=new Set(['']);filterIds=null;
   const nav=el('section','mem-nav');
   body=el('section','mem-pane');tree=el('nav','mem-tree');
   tree.setAttribute('aria-label','Bibliothèque de fiches');
   searchBox=Object.assign(el('input'),{type:'search',placeholder:'Nom ou contenu…'});
   searchBox.setAttribute('aria-label','Rechercher une fiche');
   const searching=el('small','mem-searching');searching.setAttribute('role','status');
   searching.hidden=true;
   searchBox.oninput=()=>{
     clearTimeout(searchTimer);
     const serial=++searchId,query=searchBox.value.trim();
     filterIds=null;renderTree();searching.hidden=!query;
     if(!query)return;
     searching.textContent='Recherche dans les fiches…';
     searchTimer=setTimeout(async()=>{
       try{
         const result=await rpc('search',{query});
         if(searchId!==serial||!tree.isConnected)return;
         filterIds=new Set(result.ids);renderTree()
       }catch(e){if(serial===searchId)warn(e)}
       finally{if(serial===searchId)searching.hidden=true}
     },220)
   };
   const update=button('retry','Actualiser',async()=>{
     if(!busy&&await leave()){searching.hidden=true;await refresh(find(selected))}
   });
   const trash=act('trash','Corbeille',run(async()=>{if(await leave())await versions(null)}),'mem-entry');
   const explorer=act('external','Explorateur',run(()=>rpc('open')),'mem-entry');
   const filter=el('div','mem-filter');filter.append(searchBox,searching);
   nav.append(actions(filter,update),tree,actions(trash,explorer));
   content().append(nav,body);
   panel().ondragover=e=>{e.preventDefault();if(!busy)panel().classList.add('mem-drop')};
   panel().ondragleave=e=>{if(!panel().contains(e.relatedTarget))panel().classList.remove('mem-drop')};
   panel().ondrop=e=>{
     e.preventDefault();panel().classList.remove('mem-drop');
     if(panel().dataset.view!=='library'||busy)return;
     const destination=find(selected);
     if(destination?.dir)run(()=>importFiles(destination,[...e.dataTransfer.files]))();
     else status('Sélectionne le dossier de destination avant de déposer les fichiers.',true)
   };
   await refresh({id})
 }
 function pathPrompt(entry,dir,verb,initial,kind='file'){
   const fields=el('div','mem-stack');
   const name=Object.assign(el('input'),{value:initial,placeholder:kind==='file'?'Ma fiche.md':'Mon dossier',autocomplete:'off'});
   const destinations=directories().filter(d=>!entry?.dir||d.path!==entry.path&&!d.path.startsWith(entry.path+'/'));
   const directory=select('Dossier de destination',destinations.map(d=>[d.path,d.path||'Bibliothèque']),dir.path);
   fields.append(field(kind==='file'?'Nom de la fiche (.txt ou .md)':'Nom du dossier',name),field('Dossier de destination',directory));
   return ask(verb,fields,'Continuer',()=>{
     const file=name.value.trim();
     if(!file||/[/\\:*?"<>|\x00-\x1f]/.test(file)||file.endsWith('.'))throw new Error('Choisis un nom de fichier ou de dossier valide.');
     if(kind==='file'&&!/\.(txt|md)$/i.test(file))throw new Error('Ajoute l’extension .txt ou .md.');
     const path=join(directory.value,file);
     if(catalog.some(e=>e.path.toLowerCase()===path.toLowerCase()&&e.id!==entry?.id))throw new Error('Ce nom existe déjà dans le dossier.');
     return path
   })
 }
 async function create(dir,isFolder){
   if(!await leave())return;
   const path=await pathPrompt(null,dir,isFolder?'Nouveau dossier':'Nouvelle fiche',isFolder?'':'Nouvelle fiche.md',isFolder?'folder':'file');
   if(!path)return;
   if(isFolder){
     const result=await rpc('mkdir',{path});setCatalog(result.entries);await show(byPath(path))
   }else edit({path,id:'',rev:''},'')
 }
 async function relocate(item,copy){
   if(!await leave())return;
   const path=await pathPrompt(item,byPath(parent(item.path)),copy?'Dupliquer':'Renommer ou déplacer',
     base(copy?alternative(item.path,catalog):item.path),item.dir?'folder':'file');
   if(!path||path===item.path)return;
   const result=await rpc(copy?'copy':'move',{id:item.id,rev:item.rev,path});
   setCatalog(result.entries);await show(byPath(path)||byPath(''))
 }
 async function remove(item){
   if(!await leave())return;
   if(!await question('Déplacer dans la corbeille ?',item.path+(item.dir?' et tout son contenu':'')+' ne sera plus consulté par Issou.','Mettre à la corbeille',true))return;
   const result=await rpc('remove',{id:item.id,rev:item.rev});
   setCatalog(result.entries);await show(byPath(parent(item.path))||byPath(''))
 }
 function heading(item){
   const bar=el('div','mem-heading');bar.append(el('h3','',item.path||'Bibliothèque'));
   if(item.path)bar.append(
     button('edit','Renommer ou déplacer',run(()=>relocate(item,false))),
     button('copy','Dupliquer',run(()=>relocate(item,true))),
     button('trash','Mettre à la corbeille',run(()=>remove(item)))
   );
   return bar
 }
 async function show(item){
   if(!item)throw new Error('Dossier introuvable. Actualise la bibliothèque.');
   dirty=false;saveCurrent=null;selected=item.id;
   let path=parent(item.path);
   while(path){expanded.add(path);path=parent(path)}
   expanded.add('');renderTree();
   body.replaceChildren(heading(item));body.scrollTop=0;
   if(item.error)body.append(el('p','mem-error',item.error));
   if(item.dir)folder(item);
   else{
     const answer=await rpc('read',{id:item.id,rev:item.rev});
     edit({...item,rev:answer.rev},answer.text)
   }
 }
 function folder(dir){
   const files=catalog.filter(e=>!e.dir&&(!dir.path||e.path.startsWith(dir.path+'/')));
   const pendingFiles=files.filter(e=>e.pending&&!e.error);
   const pick=Object.assign(el('input'),{type:'file',multiple:true,accept:'.txt,.md',hidden:true});
   pick.onchange=run(async()=>{const files=[...pick.files];pick.value='';await importFiles(dir,files)});
   const add=act('plus','Fiche',run(()=>create(dir,false)),'primary');add.id='memoryNewFile';
   const mkdir=act('folder','Dossier',run(()=>create(dir,true)));mkdir.id='memoryNewFolder';
   const upload=act('download','Importer',()=>pick.click());upload.id='memoryImport';
   const tools=actions(add,mkdir,upload,pick);
   body.append(el('small','',files.length+' fiche'+(files.length>1?'s':'')+' · '+humanSize(files.reduce((sum,e)=>sum+e.size,0))),tools,
     el('p','mem-intro','Dépose ici des fichiers TXT ou Markdown en UTF-8. Les originaux restent à leur emplacement. Limite de 2 Mo par fiche.'));
   if(pendingFiles.length){
     const details=el('details','mem-grant');
     details.append(el('summary','',pendingFiles.length+' fiche(s) aux droits limités'),
       el('p','','Ces fiches restent privées et en lecture seule pour Issou. Sélectionne celles qui peuvent adopter les droits de leur dossier.'));
     // Chaque accord porte sur la révision que l’utilisateur a vue. Le
     // serveur rejette le lot entier si une fiche a changé entre-temps.
     const revisions=new Map();
     const apply=act('shield','Appliquer les droits des dossiers',run(async()=>{
       if(!revisions.size||!await leave())return;
       const grant={ids:[...revisions.keys()],revisions:Object.fromEntries(revisions)};
       if(bytes(JSON.stringify(grant))>540000)throw new Error('Choisis moins de fiches pour les valider en un seul lot.');
       if(!await question('Accorder les droits des dossiers ?',revisions.size+' fiche(s) pourront contribuer au Web ou être modifiées si leur dossier le permet.','Accorder'))return;
       const result=await rpc('grant',grant);
       setCatalog(result.entries);await show(find(dir.id))
     }));
     // Le dossier peut contenir des milliers de fiches importées. Je crée les
     // cases à cocher à l’ouverture, une page à la fois.
     const rows=el('div','mem-choice'),page=el('div','mem-actions'),count=el('small');
     const size=200;
     function render(start){
       const current=pendingFiles.slice(start,start+size);
       const all=box(pendingFiles.length>size?'Sélectionner la page':'Tout sélectionner',false);
       const update=()=>{
         const n=current.filter(file=>revisions.has(file.id)).length;
         all.input.checked=n===current.length;all.input.indeterminate=n>0&&n<current.length;
         apply.disabled=!revisions.size;count.textContent=revisions.size+' sélectionnée(s)'
       };
       const check=(file,yes)=>{if(yes)revisions.set(file.id,file.rev);else revisions.delete(file.id)};
       all.input.onchange=()=>{
         for(const file of current)check(file,all.input.checked);
         render(start)
       };
       page.replaceChildren(all.row,count);
       if(pendingFiles.length>size){
         const prev=button('left','Page précédente',()=>render(start-size)),next=button('right','Page suivante',()=>render(start+size));
         prev.disabled=!start;next.disabled=start+size>=pendingFiles.length;
         page.append(prev,el('small','',(start+1)+'–'+(start+current.length)+' / '+pendingFiles.length),next)
       }
       rows.replaceChildren();
       for(const file of current){
         const {row,input}=box(file.path,revisions.has(file.id));
         input.onchange=()=>{check(file,input.checked);update()};
         rows.append(row)
       }
       update()
     }
     details.ontoggle=()=>{if(details.open&&!rows.children.length)render(0)};
     apply.disabled=true;details.append(page,rows,apply);body.append(details)
   }
   const rules=dir.rules,settings=el('section','mem-settings');
   const enabled=box(dir.path?'Dossier actif':'Activer la mémoire permanente',rules.enabled);
   const priority=select('Priorité',[['smart','Intelligente'],['high','Haute'],['extra','Complémentaire']],rules.priority);
   const writing=select('Écriture par Issou',[['read','Lecture seule'],['confirm','Après validation'],['auto','Sur demande explicite']],rules.write);
   const web=select('Recherche Internet',[['private','Privé'],['list','Termes autorisés'],['auto','Termes publics automatiques']],!rules.web?'private':rules.keywords==null?'auto':'list');
   const terms=Object.assign(el('textarea','mem-keywords'),{rows:2,value:rules.keywords?.join('\n')||'',placeholder:'Un terme ou groupe de mots par ligne'});
   const termRow=field('Liste autorisée',terms);
   const webNote=el('small');
   web.onchange=()=>{
     termRow.hidden=web.value!=='list';
     webNote.textContent=web.value==='private'?'Les fiches de ce dossier ne fournissent aucun terme au Web.':
        web.value==='list'?'Seuls les termes de cette liste pourront contribuer à une recherche. Une liste vide n’autorise aucun terme.':
        'Issou peut reprendre des termes publics de ce dossier pour une recherche via Exa. Les fiches restent sur ce PC.'
   };web.onchange();
   const retention=(value,max)=>Object.assign(el('input'),{type:'number',min:1,max,step:1,value,required:true});
   const versions=retention(rules.versions,1000),days=retention(rules.days,3650);
   const save=act('check','Enregistrer les réglages',run(async()=>{
     if(!versions.checkValidity()||!days.checkValidity())throw new Error('Choisis de 1 à 1 000 versions et de 1 à 3 650 jours de corbeille.');
     const next={enabled:enabled.input.checked,web:web.value!=='private',priority:priority.value,write:writing.value,
       keywords:web.value==='auto'?null:web.value==='private'?rules.keywords:[...new Set(terms.value.split('\n').map(s=>s.trim()).filter(Boolean))],
       versions:versions.valueAsNumber,days:days.valueAsNumber};
     const result=await rpc('rules',{id:dir.id,rules:next});
     setCatalog(result.entries);await show(find(dir.id));status('Réglages enregistrés.')
   }),'primary');
   save.disabled=true;
   settings.oninput=()=>{dirty=true;save.disabled=false};
   saveCurrent=()=>{if(!save.disabled)save.click()};
   const controls=actions(save);
   if(dir.path&&!dir.inherited)controls.append(act('retry','Hériter du parent',run(async()=>{
     if(!await question('Reprendre les réglages du parent ?','Ces réglages remplaceront les droits et les limites de conservation de ce dossier.','Hériter'))return;
     const result=await rpc('rules',{id:dir.id,rules:null});
     setCatalog(result.entries);await show(find(dir.id))
   })));
   settings.append(el('h4','',dir.inherited?'Réglages hérités du dossier parent':'Réglages du dossier'),enabled.row,
     field('Priorité',priority),field('Écriture par Issou',writing),
     el('small','','Par exemple, « Mets à jour Cuisine/Recette.md : sucre = 120 g » ou « Crée une fiche Cuisine/Test.md : recette de compote ».'),
     field('Recherche Internet',web),termRow,webNote,
     field('Versions à garder',versions),field('Corbeille en jours',days),
     el('small','','Les versions épinglées sont conservées au-delà de ces limites.'),controls);
   body.append(settings)
 }
 async function importFiles(dir,files){
   if(!files.length||!await leave())return;
   const controller=new AbortController(),stop=$('#memoryStop');
   stop.hidden=false;stop.onclick=()=>{controller.abort();stop.disabled=true;status('Arrêt de l’import…')};
   let imported=0,skipped=0;
   const errors=[];
   try{
     for(const [index,file] of files.entries()){
       if(controller.signal.aborted)break;
       status('Import '+(index+1)+' / '+files.length+' · '+file.name);
       try{
         if(!/\.(txt|md)$/i.test(file.name)||/[/\\]/.test(file.name))throw new Error('Format non accepté. Choisis TXT ou MD.');
         if(file.size>maxBytes)throw new Error('La limite est de 2 Mo par fiche.');
         let path=join(dir.path,file.name);
         if(catalog.some(item=>item.path.toLowerCase()===path.toLowerCase())){
           const suggestion=alternative(path,catalog);
           path=await pathPrompt(null,dir,'Ce nom existe déjà',base(suggestion));
           if(!path){skipped++;continue}
         }
         const text=decode(await file.arrayBuffer());
         const result=await write({id:'',rev:'',path,origin:'import'},text,controller.signal);
         setCatalog(result.entries);imported++
       }catch(e){if(!controller.signal.aborted)errors.push(file.name+' · '+e.message)}
     }
   }finally{
     stop.hidden=true;stop.disabled=false;stop.onclick=null
   }
   await show(find(dir.id)||byPath(''));
   status((controller.signal.aborted?'Import interrompu. ':'')+imported+' import(s) · '+skipped+' ignoré(s) · '+errors.length+' erreur(s)',errors.length>0);
   if(errors.length){
     const list=el('div','mem-errors selectable');
     errors.forEach(message=>list.append(el('p','mem-error',message)));
     body.prepend(list)
   }
 }
 function edit(item,original){
   const fresh=!item.id,editor=Object.assign(el('textarea','mem-editor'),{value:normalize(original),spellcheck:true});
   editor.id='memoryText';editor.setAttribute('aria-label','Contenu de la fiche');
   const pane=el('div','mem-edit'),container=el('div','mem-document');
   const format=el('small'),save=act('save','Enregistrer',run(async()=>{
     const updated=restoreFormat(original,editor.value);
     let result;
     try{result=await write({id:item.id,rev:item.rev,path:item.path,origin:'user'},updated)}
     catch(e){
       if(!fresh){
         try{
           const list=await rpc('list');
           const current=list.entries.find(entry=>entry.id===item.id);
           if(!current||current.rev!==item.rev||current.path!==item.path){
             pane.querySelector('.mem-conflict')?.remove();
             const notice=el('div','mem-conflict');
             notice.append(el('p','mem-error','La fiche a changé dans Windows. Ton brouillon est conservé. Enregistre-le sous un autre nom ou recharge la fiche.'));
             if(current){
               const existing=await rpc('read',{id:current.id,rev:current.rev});
               notice.append(diff(existing.text,updated,'Sur le disque','Ton brouillon'))
             }
             notice.append(act('copy','Enregistrer une copie',run(async()=>{
               const dest=list.entries.find(d=>d.path===parent(item.path))||list.entries.find(d=>!d.path);
               const path=await pathPrompt(null,dest,'Enregistrer une copie',base(alternative(item.path,list.entries)));
               if(!path)return;
               const result=await write({id:'',rev:'',path,origin:'import'},restoreFormat(original,editor.value));
               setCatalog(result.entries);await show(byPath(path))
             })));
             pane.prepend(notice)
           }
         }catch{/* L’erreur d’origine reste affichée, le texte de l’éditeur est intact. */}
       }
       throw e
     }
     setCatalog(result.entries);const active=find(result.id)||byPath(item.path);
     if(!active)throw new Error('Fiche enregistrée. Actualise la bibliothèque pour la retrouver.');
     await show(active);status('Fiche enregistrée.')
   }),'primary');save.id='memorySave';
   const info=()=>{
     const text=restoreFormat(original,editor.value),size=bytes(text);
     dirty=fresh||text!==original;
     format.textContent=humanSize(size)+' · UTF-8'+(original.startsWith('\uFEFF')?' BOM':'')+(original.includes('\r\n')?' · CRLF':'')+(dirty?' · Modifiée':'');
     save.disabled=!dirty||size>maxBytes;
     if(size>maxBytes)status('La fiche dépasse la limite de 2 Mo.',true);
     else status()
   };
   saveCurrent=()=>{if(!save.disabled)save.click()};
   editor.oninput=info;info();
   const toggle=act('file','Aperçu',()=>{
     const active=!editor.hidden;
     editor.hidden=active;
     toggle.querySelector('span').textContent=active?'Éditer':'Aperçu';
     toggle.setAttribute('aria-pressed',String(active));
     container.querySelector('.mem-preview')?.remove();
     if(active)container.append(preview(editor.value,/\.md$/i.test(item.path)));
     else editor.focus()
   });
   toggle.id='memoryPreview';
   const bar=actions(toggle);
   if(!fresh){
     const history=act('retry','Versions',run(async()=>{if(await leave())await versions(item)}));history.id='memoryHistory';bar.append(history)
   }
   bar.append(save);container.append(editor);pane.append(bar,container,format);
   if(fresh){
     const title=el('h3','',item.path);
     const rename=button('edit','Modifier le nom ou la destination',run(async()=>{
       const path=await pathPrompt(null,byPath(parent(item.path)),'Nouvelle fiche',base(item.path));
       if(path)item.path=title.textContent=path
     }));
     dirty=true;body.replaceChildren(actions(title,rename));body.scrollTop=0;
     requestAnimationFrame(()=>editor.focus())
   }
   body.append(pane)
 }
 async function versions(item){
   const {items}=item?await rpc('history',{id:item.id}):await rpc('trash');
   dirty=false;saveCurrent=null;
   if(!item){selected='';renderTree()}
   const list=el('div','mem-versions');
   const title=el('h3','',item?'Historique · '+item.path:'Corbeille');
   body.replaceChildren(actions(button('left','Retour',run(()=>show(item||byPath('')))),title),list);
   if(!items.length)list.append(el('p','',item?'Aucune version enregistrée.':'La corbeille est vide.'));
   const origin={user:'Édition',import:'Import',assistant:'Issou',copy:'Copie',restore:'Restauration',windows:'Windows'};
   for(const revision of items){
     const {id,rev,stamp,pinned,path}=revision;
     const row=el('section','mem-version'),current=item?.rev===rev;
     const label=new Date(stamp).toLocaleString('fr-FR')+' · '+(origin[revision.origin]||revision.origin||'Locale');
     row.append(el('strong','',item?label:path),el('small','',item?(current?'Version actuelle':path):label));
     if(!item&&revision.expires)row.append(el('small','',pinned?'Conservé par épinglage':'Conservé jusqu’au '+new Date(revision.expires).toLocaleDateString('fr-FR')));
     const bar=actions();
     if(!revision.dir)bar.append(act('file',item?'Comparer':'Voir',run(async()=>{
       const existing=row.querySelector('.mem-version-text');
       if(existing){existing.remove();return}
       const old=await rpc('read',{id,rev});
       const result=el('div','mem-version-text');
       if(item){
         const now=await rpc('read',{id:item.id,rev:item.rev});
         result.append(diff(old.text,now.text,'Version choisie','Actuelle'))
       }else result.append(preview(old.text,false));
       row.append(result)
     })));
     if(!current)bar.append(act('retry','Restaurer',run(async()=>{
       if(!await question('Restaurer cette version ?',path+' · '+label+'. Les droits actuels seront conservés.','Restaurer'))return;
       const result=await rpc('restore',{id,rev,current:item?.rev||''});
       setCatalog(result.entries);await show(find(id)||byPath(path)||byPath(''));status('Version restaurée.')
     })));
     if(item){
       const pin=button('pin',pinned?'Détacher':'Épingler',run(async()=>{
         await rpc('pin',{id,rev,pinned:!pinned});await versions(item)
       }));
       pin.setAttribute('aria-pressed',String(pinned));bar.append(pin)
     }
     row.append(bar);list.append(row)
   }
   if(item&&items.length)list.append(purgeButton(item,true));
   else if(!item)items.forEach((revision,i)=>list.children[i].querySelector('.mem-actions').append(purgeButton(revision,false)))
 }
 function purgeButton(item,history){
   const title=history?'Effacer l’historique':'Supprimer définitivement';
   return act('trash',title,run(async()=>{
     const explanation=history?'Toutes les anciennes versions de '+item.path+' seront effacées. La fiche actuelle sera conservée.':
       item.path+' et ses versions seront effacées définitivement.';
     if(!await question(title+' ?',explanation,'Effacer définitivement',true))return;
     await rpc('purge',{id:item.id});await versions(history?item:null)
   }),'secondary mem-delete')
 }

 // Le numéro local est résolu à l’ouverture, depuis la révision du tour.
 // Une fiche supprimée ou non autorisée ne peut pas être remplacée par une homonyme.
 function references(turn,index=0){
   const root=dialog('Mémoire utilisée',true),list=el('div','ref-list');
   root.append(el('small','','Passages locaux consultés pour cette réponse.'),list);
   turn.memory.forEach((ref,i)=>{
     const card=el('section','refcard mem-reference'),meta=el('div','ref-meta');
     card.tabIndex=-1;
     const details=el('div'),load=act(null,'Afficher le passage',()=>expand(),'mem-load');
     const location=ref.start===ref.end?'Ligne '+ref.start:'Lignes '+ref.start+' à '+ref.end;
     meta.append(el('b','ref-index','M'+(i+1)),el('span','ref-host',location),load);
     card.append(meta,details);list.append(card);
     async function expand(){
       if(load.disabled)return;
       load.disabled=true;
       try{
         const passage=await rpc('citation',{turn:turn.id,index:i});
         if(!card.isConnected||!modal.open)return;
         details.append(el('strong','',passage.path));
         if(passage.section)details.append(el('small','ref-detail',passage.section));
         const version=el('small','ref-detail',(passage.changed?'Une version plus récente existe':'Version actuelle')+' · '+ref.rev.slice(0,8));
         version.title=ref.rev;
         details.append(version,
           el('p','ref-match',passage.text))
       }catch{details.append(el('strong','mem-error','Version indisponible'))}
       load.hidden=true
     }
     if(i===index){
       card.classList.add('ref-current');expand();
       requestAnimationFrame(()=>{if(card.isConnected&&modal.open){card.focus({preventScroll:true});card.scrollIntoView({block:'start'})}})
     }
   })
 }
 function proposal(node,turn){
   const proposal=turn.proposal;
   if(!proposal)return;
   const {status:state,path,before='',after=''}=proposal;
   const card=el('section','mem-proposal');
   node.append(card);
   if(state!=='pending'){
     card.append(el('strong','',(state==='applied'?'Fiche enregistrée':'Proposition ignorée')+(path?' · '+path:'')));
     if(state==='applied')card.append(act('file','Ouvrir',()=>open(proposal.id)));
     return
   }
   const input=Object.assign(el('textarea','mem-editor'),{value:normalize(after),hidden:true});
   input.setAttribute('aria-label','Ajuster le contenu de la fiche');
   const changes=diff(before,after),message=el('small','mem-error');
   const edit=act('edit','Ajuster',()=>{
     input.hidden=!input.hidden;
     if(!input.hidden)input.focus()
   });
   input.oninput=()=>{
     changes.replaceChildren(...diff(before,input.value).children);
     save.disabled=bytes(restoreFormat(after,input.value))>60000;
     message.textContent=save.disabled?'Limite de 60 000 octets dépassée.':''
   };
   const submit=async op=>{
     if(card.dataset.busy)return;
     card.dataset.busy='yes';
     controls.inert=true;input.readOnly=true;
     try{
       const result=await rpc(op,{turn:turn.id,...(op==='approve'?{text:restoreFormat(after,input.value)}:{})});
       const index=app.turns.findIndex(t=>t.id===turn.id);
       if(index<0)return;
       app.turns[index]=result.turn;
       $('#msg-'+turn.id)?.replaceWith(drawTurn(result.turn))
     }catch(e){message.textContent=e.message}
     finally{delete card.dataset.busy;controls.inert=false;input.readOnly=false}
   };
   const save=act('check','Valider',()=>submit('approve'),'primary');
   const controls=actions(edit,act('close','Ignorer',()=>submit('ignore')),save);
   card.append(el('strong','','Modification proposée · '+path),changes,input,message,controls)
 }
 function init(){
   $('#memoryScope').onclick=choose;
   $('#memoryClose').onclick=close;
   $('#memoryIndexToggle').onclick=()=>toggleIndex();
   renderProgress();
   panel().oncancel=e=>{e.preventDefault();close()};
   panel().onclose=()=>{
     view++;searchId++;clearTimeout(searchTimer);catalog=[];selected='';saveCurrent=null;dirty=false;
     content().inert=false;
     content().replaceChildren();panel().ondragover=panel().ondrop=panel().ondragleave=null;
     tree=body=searchBox=null;
   };
   panel().onkeydown=e=>{
     if(e.ctrlKey&&e.key.toLowerCase()==='s'){
       e.preventDefault();if(!busy)saveCurrent?.()
     }
   };
   addEventListener('issou',({detail:event})=>{
     if(event.type==='started')draft=auto();
     if(event.type==='history'||event.type==='started')sync()
   })
 }
 return {init,open,choose,selection,sync,references,proposal,receive,write,decode,restoreFormat,alternative,preview,describe,diff,
   toggleIndex,indexState:()=>({...preload,busy:!!indexAction})}
})();
if(typeof module!=='undefined')module.exports=MemoryPanel;
else glyphs.notebook='M6 3h12a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM8 3v18M12 8h4m-4 4h3';
