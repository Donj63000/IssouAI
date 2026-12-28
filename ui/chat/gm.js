'use strict';
// Le panneau lit les mêmes profils que le chat. Seul Rust confirme une écriture,
// une annulation ou la fin d’un essai. Les aperçus restent dans cette fenêtre.
const GmPanel=(()=>{
 const sections={
   overview:['pulse','Vue d’ensemble','lenteur ressources processeur ram carte gpu courbes'],
   model:['brain','Modèle et contexte','jetons longueur température rédaction réflexion processeur'],
   profiles:['sliders','Profils et essais','optimiser comparer conserver restaurer historique laboratoire'],
   inspect:['chat','Réponses','examiner cette réponse diagnostic étapes lenteur arrêt références jetons'],
   web:['globe','Internet','web quota profondeur recherche versions pages extraits'],
   memory:['notebook','Mémoire','fiches passage index réparer dossiers'],
   work:['case','Working','agents appels documents export reprendre'],
   dev:['code','Dev et 3D','agents python tests blender unreal sélection'],
   maintenance:['shield','Maintenance et journaux','réparer installation incidents rapport assistance']
 };
 const modelLabel=key=>({large:'27B',small:'9B',light:'4B'})[key]||absent;
 const shortMode={chat:'Chat',work:'Working',dev:'Dev'};
 const absent='Indisponible';
 const num=n=>Number.isFinite(n)?n.toLocaleString('fr-FR',{maximumFractionDigits:3}):absent;
 const unit=(n,suffix)=>Number.isFinite(n)?num(n)+' '+suffix:absent;
 const ms=n=>n>=1000?unit(n/1000,'s'):unit(n,'ms');
 const bytes=n=>Number.isFinite(n)?humanSize(n):absent;
 const date=n=>Number.isFinite(n)?new Date(1000*n).toLocaleString('fr-FR'):absent;
 const fold=s=>s.toLowerCase().normalize('NFD').replace(/\p{M}/gu,'').replace(/[^a-z0-9]+/g,' ').trim();
 const equal=(a,b)=>ProfilePanel.snapshot(a)===ProfilePanel.snapshot(b);
 const active=()=>app.prefs.gm===true&&!changing;
 const panel=()=>$('#gmDialog'),content=()=>$('#gmContent'),palette=()=>$('#gmPalette');
 const text=t=>el('p','',t),hint=t=>el('small','',t);
 const group=(cls,...children)=>{const div=el('div',cls);div.append(...children);return div};
 const row=(...children)=>group('gm-row',...children);
 const card=(title,...children)=>group('gm-box',el('h3','',title),...children);
 const action=(glyph,name,fn,primary=false)=>button(glyph,name,fn,primary?'primary':'secondary',true);
 function list(pairs){
   const dl=el('dl','gm-list');
   for(const [label,value] of pairs){
     const result=el('dd','',value===true?'Oui':value===false?'Non':value??absent);
     dl.append(group('',el('dt','',label),result))
   }
   return dl
 }
 function details(title,...children){
   const box=el('details','gm-fold');
   box.append(el('summary','',title),...children);return box
 }
 function select(label,values,selected,onchange){
   const control=el('select');control.setAttribute('aria-label',label);
   for(const [id,title] of values)control.append(Object.assign(el('option','',title),{value:id}));
   control.value=String(selected);control.onchange=()=>onchange(control.value);return control
 }
 function status(message,error=false){
   const node=$('#gmStatus');
   node.textContent=message;node.classList.toggle('gm-error',error)
 }
 function confirmAction(title,body,label,fn){
   const box=$('#gmConfirm'),yes=$('#gmConfirm .primary');
   $('#gmQuestion').textContent=title;
   $('#gmConfirm .gm-detail').replaceChildren(...body);
   yes.textContent=label;
   yes.onclick=()=>{if(!box.open||!active()||job)return;box.close();fn()};
   box.showModal();$('#gmConfirm .secondary').focus({preventScroll:true})
 }

 // Je reconnais chaque réponse par sa commande et sa requête. Une notification
 // arrivée après la fin, ou plus ancienne que la dernière, n’a plus d’effet.
 const pending=new Map(),drafts=new Map();
 let counter=0,changing=false,job=null,epoch=0,reading=0,state,draft,model,page,target,returnTo;
 let timer=null,paused=false,sample=null,commands=[],lastReport=null,hardware=null;
 const ticket=()=>'gm-'+Date.now()+'-'+(++counter);
 function request(op,args={},id=ticket()){
   return new Promise((resolve,reject)=>{
     if(!active())return reject(new Error('Le mode GM est désactivé.'));
     const finish=(error,data)=>{
       pending.delete(id);clearTimeout(entry.timeout);
       if(error)reject(new Error(error));else resolve(data)
     };
     const entry={op,seq:-1,finish};
     pending.set(id,entry);
     if(job?.id!==id){
       entry.timeout=setTimeout(()=>finish('Le service local ne répond pas. Réessaie dans un instant.'),30000)
     }
     try{send('gm',{op,request:id,model:model||app.prefs.model,...args})}
     catch(e){finish(e.message)}
   })
 }
 function receive(e){
   if(e.type==='init'||e.type==='gmEnabled'){
     if(e.type==='gmEnabled'){app.prefs.gm=e.enabled===true;changing=false}
     syncEnabled(e.error);return
   }
   const entry=pending.get(e.request);
   if(!entry||entry.op!==e.op||!Number.isSafeInteger(e.sequence)||e.sequence<=entry.seq)return;
   entry.seq=e.sequence;
   if(e.status==='progress'){
     if(e.request===job?.id&&!job.stopping)status(e.data?.message||'En cours…')
   }else if(e.status==='ok')entry.finish(null,e.data);
   else entry.finish(e.error||'Résultat de la commande inconnu.')
 }
 function administration(root){
   const toggle=Object.assign(el('input'),{type:'checkbox',id:'gmToggle'});
   const info=el('small');info.id='gmFeedback';info.setAttribute('role','status');
   const label=el('label','setting'),description=el('span','','Activer le mode Debug / GM');
   description.append(hint('Sur ce compte Windows, pour le 4B, le 9B et le 27B. Les droits de chaque projet restent inchangés.'));
   label.append(description,toggle);
   const launch=action('sliders','Ouvrir le centre d’administration',()=>{modal.close();open()},true);
   launch.id='gmLaunch';
   root.replaceChildren(el('h3','','Administration'),label,
     text('Examine les réponses et les ressources du PC. Compare des réglages avant de choisir ceux à conserver.'),
     group('gm-options',launch,info,hint('Ctrl + Maj + P ouvre les commandes GM depuis la conversation.')));
   toggle.onchange=()=>{
     if(changing)return;
     changing=true;toggle.disabled=true;launch.disabled=true;info.textContent='Enregistrement…';
     try{send('prefs',{gmToggle:true,prefs:{...app.prefs,gm:toggle.checked}})}
     catch(e){changing=false;syncEnabled(e.message)}
   };
   syncEnabled()
 }
 function syncEnabled(error){
   const enabled=active();
   $('#gmOpen').hidden=!enabled;
   for(const b of $$('.gm-inspect'))b.hidden=!enabled;
   const toggle=$('#gmToggle');
   if(toggle){
     toggle.checked=app.prefs.gm===true;toggle.disabled=changing;
     $('#gmLaunch').hidden=!enabled;$('#gmLaunch').disabled=!enabled;
     const info=$('#gmFeedback');
     info.textContent=error||(changing?'Enregistrement…':enabled?'Mode GM actif.':'Mode GM désactivé.');
     info.classList.toggle('gm-error',!!error)
   }else if(error)toast(error);
   if(!enabled&&!changing){
     $('#gmConfirm').close();palette().close();close(true);
     for(const entry of pending.values())entry.finish('Mode GM désactivé.');
     commands=[];drafts.clear();lastReport=sample=hardware=state=draft=null;
     points.length=0;paused=false
   }
 }
 function inspectButton(turn){
   const b=button('pulse','Examiner cette réponse',()=>open('inspect',turn),'gm-inspect',true);
   b.hidden=!active();b.setAttribute('aria-haspopup','dialog');return b
 }
 function currentTurn(){
   return app.turns.find(t=>t.id===target&&t.thread===app.thread)
 }
 function open(section='overview',turn,op){
   if(!active())return;
   hideMenu();
   if(panel().open){navigate(section,op);return}
   returnTo={thread:app.thread,top:scrollArea.scrollTop,focus:document.activeElement};
   const selected=turn||app.turns.at(-1);
   target=selected?.id;model=selected?.model||app.prefs.model||'small';
   if(!turn)model=app.prefs.model||model;
   panel().showModal();load(section,op)
 }
 function close(force=false){
   if(!panel().open)return;
   if(job&&!force){
     status(job.cancellable?'Arrête l’essai ou attends sa fin avant de fermer.':'Attends le résultat de l’opération avant de fermer.');return
   }
   epoch++;stopPolling();panel().close();content().replaceChildren();
   if(returnTo?.thread===app.thread){
     if(returnTo.focus?.isConnected)returnTo.focus.focus({preventScroll:true});
     scrollArea.scrollTop=returnTo.top
   }
   returnTo=null
 }
 function shortcut(e){
   if($('#gmConfirm').open||palette().open)return true;
   if(e.ctrlKey&&e.shiftKey&&e.key.toLowerCase()==='p'&&active()){
     e.preventDefault();if(!job&&!e.repeat)find();return true
   }
   return panel().open
 }
 function init(){
   $('#gmOpen').onclick=()=>open();$('#gmClose').onclick=()=>close();
   $('#gmFind').onclick=find;$('#gmStop').onclick=cancel;$('#gmReview').onclick=review;
   panel().oncancel=e=>{e.preventDefault();close()};
   for(const b of $$('#gmConfirm button:not(.primary)'))b.onclick=()=>$('#gmConfirm').close();
   $('#gmPalette header button').onclick=()=>palette().close();
   $('#gmSearch').oninput=search;
   palette().onkeydown=paletteKey;
   document.addEventListener('visibilitychange',polling)
   addEventListener('issou',({detail:e})=>{
     if(!panel().open||!state||!active())return;
     if(e.type==='memoryProgress'&&page==='memory')indexControl();
     if(e.type==='finished'&&e.turn.id===target&&$('#gmReport'))readDiagnostic()
   })
 }


 // La palette ouvre l’action et laisse son déclenchement à l’utilisateur.
 // Même une recherche qui correspond exactement au libellé ne lance rien.
 let matches=[],cursor=0;
 function lookup(input,registry){
   const parts=fold(input).split(' ');
   const entries=Object.entries(sections).map(([section,[,label,keywords]])=>({section,label,keywords}));
   for(const cmd of registry)if(sections[cmd.section]&&cmd.op!=='cancel')entries.push(cmd);
   return entries.filter(({label,keywords,section})=>{
     const title=fold([label,keywords,sections[section][1]].join(' '));
     return parts.every(part=>title.includes(part))
   }).sort((a,b)=>Number(fold(b.label).includes(fold(input)))-Number(fold(a.label).includes(fold(input))))
 }
 async function find(){
   if(!active()||job)return;
   hideMenu();$('#gmSearch').value='';palette().showModal();$('#gmSearch').focus();search();
   if(!commands.length){
     try{
       const data=await request('state',{model:app.prefs.model});
       if(active())commands=data.commands;
       if(palette().open)search()
     }catch(e){if(palette().open)$('#gmResults').append(text(e.message))}
   }
 }
 function search(){
   const list=$('#gmResults');list.replaceChildren();cursor=0;
   matches=lookup($('#gmSearch').value,commands.filter(c=>!c.exclusive||(!app.active&&!app.pending)));
   for(const {section,label,op,sensitive} of matches){
     const b=button(sections[section][0],label,()=>{
       const focus=panel().open?currentTurn():null;
       palette().close();open(section,focus,op)
     },'',true);
     b.append(hint(sensitive?'Confirmation':op?sections[section][1]:'Rubrique'));
     list.append(b)
   }
   if(!matches.length)list.append(text('Aucune commande. Essaie « mémoire », « jetons » ou « réparer ».'));
   else list.firstChild.setAttribute('aria-current','true')
 }
 function paletteKey(e){
   if(e.isComposing)return;
   if(e.key==='Escape'){e.preventDefault();palette().close();return}
   if(!matches.length)return;
   const buttons=$$('#gmResults button');
   if(e.key==='Enter'&&e.target===$('#gmSearch')){e.preventDefault();buttons[cursor].click();return}
   if(!['ArrowDown','ArrowUp'].includes(e.key))return;
   e.preventDefault();buttons[cursor].removeAttribute('aria-current');
   cursor=(cursor+(e.key==='ArrowDown'?1:-1)+buttons.length)%buttons.length;
   buttons[cursor].setAttribute('aria-current','true');buttons[cursor].scrollIntoView({block:'nearest'});
   $('#gmSearch').focus({preventScroll:true})
 }
 function resetVariant(){
   draft={tuning:{...state.tuning},limits:{...state.limits},id:state.active,revision:state.revision,
     baseline:{tuning:state.tuning,limits:state.limits}};
   drafts.set(model,draft)
 }
 function changed(from=state,to=draft){
   return ['tuning','limits'].flatMap(group=>Object.entries(to[group])
     .filter(([key,value])=>!equal(from[group][key],value))
     .map(([key,value])=>[names[key]||key,format(key,from[group][key])+' → '+format(key,value)]))
 }
 function syncDraft(){
   const n=changed().length;
   $('#gmReview').hidden=!n&&draft.id===state.active;
   $('#gmReview').disabled=!!job;
   $('#gmReview').title=n?n+' modification'+(n>1?'s':''):'Changer le profil actif';
   $('#gmModel').disabled=!!job
 }
 async function load(section,op){
   const token=++epoch;
   stopPolling();state=null;
   $('#gmReview').hidden=true;
   content().replaceChildren(text('Lecture des réglages locaux…'));
   status('');$('#gmNav').replaceChildren();
   try{
     const data=await request('state');
     if(token!==epoch||data.model!==model)return;
     state=data;commands=state.commands;draft=drafts.get(model);
     let conflict=false;
     if(!draft||!changed(draft.baseline,draft).length)resetVariant();
     else if(draft.revision!==data.revision){
       conflict=changed(draft.baseline,data).length>0;
       if(!conflict)draft.revision=data.revision
     }
     navigation();navigate(section,op)
     if(conflict)status('Le profil a changé depuis la préparation du brouillon. Relis les valeurs dans Profils et essais.',true)
   }catch(e){
     if(token!==epoch)return;
     status(e.message,true);
     content().replaceChildren(card('Réglages indisponibles',text(e.message),
       row(action('retry','Relire',()=>load(section,op)),recovery())))
   }
 }
 function navigation(){
   const nav=$('#gmNav');
   const selector=select('Modèle à administrer',state.models.map(m=>[m.key,m.name]),model,id=>{
     model=id;hardware=null;load(page)
   });
   selector.id='gmModel';selector.title='Modèle à administrer, sans changer celui du chat';
   const compact=select('Rubrique',Object.entries(sections).map(([id,[,title]])=>[id,title]),page,navigate);
   compact.id='gmSection';
   nav.replaceChildren(el('div','gm-kicker','Administration'),selector,compact);
   for(const [id,[glyph,name]] of Object.entries(sections)){
     const b=button(glyph,name,()=>navigate(id),'',true);
     b.dataset.gmTo=id;nav.append(b)
   }
   const activeProfile=state.profiles.find(p=>p.id===state.active);
   nav.append(group('gm-model-info',el('b','',activeProfile?.name||'Profil personnel'),
     hint('Révision '+state.revision+' · '+modelLabel(model))))
 }
 function navigate(section,op){
   if(!active()||!state||job||!sections[section])return;
   epoch++;stopPolling();page=section;$('#gmSection').value=page;
   for(const b of $$('#gmNav button'))b.setAttribute('aria-pressed',String(b.dataset.gmTo===page));
   const root=content(),title=el('h2','',sections[page][1]);
   root.replaceChildren(group('gm-heading',el('div','gm-kicker',modelLabel(model)+' · '+(model===app.prefs.model?'Modèle du chat':'Autre modèle')),title));
   root.dataset.section=page;
   status('');syncDraft();
   ({overview,model:modelView,profiles,inspect:diagnostic,web,memory,work:tools,dev:tools,maintenance})[page](root);
   root.scrollTop=0;root.focus({preventScroll:true});
   if(op){
     const b=op==='save'?$('#gmReview'):[...root.querySelectorAll('[data-op]')].find(b=>b.dataset.op===op);
     if(b){
       const box=b.closest('details');if(box)box.open=true;
       if(b.hidden){status('Modifie un réglage pour afficher les changements.');return}
       b.focus({preventScroll:true});b.scrollIntoView({block:'nearest'})
     }
   }
   polling()
 }
 // Les opérations qui modifient une ressource sont exclusives. J’attends leur
 // propre résultat, même après l’acquittement d’une demande d’arrêt.
 const cancellable=['preload','restart','compare','try','optimize','qualify','verify','webTest','reindex','repairModel','memory','connectors','installation'];
 function lock(){
   const busy=!!job;
   for(const node of [content(),$('#gmNav')])node.inert=busy;
   $('#gmFind').disabled=$('#gmClose').disabled=$('#gmReview').disabled=busy;
   $('#gmStop').hidden=!job?.cancellable;$('#gmStop').disabled=!!job?.stopping;
   $('#gmStop').textContent=job?.stopping?'Arrêt en cours…':'Arrêter';
   polling()
 }
 async function cancel(){
   if(!job?.cancellable||job.stopping)return;
   const current=job;current.stopping=true;lock();
   status('Arrêt demandé. Attente du résultat…');
   try{await request('cancel',{target:current.id})}
   catch(e){if(current===job){current.stopping=false;lock();status(e.message,true)}}
 }
 async function run(op,args={},done){
   if(job||!active())return;
   const id=ticket(),token=epoch;
   job={id,cancellable:cancellable.includes(op)};
   lock();status('Opération en cours…');
   try{
     const data=await request(op,{revision:state?.revision??app.revision,...args},id);
     job=null;lock();
     if(!active()||token!==epoch)return;
     status(data?.message||'');
     if(done)done(data)
   }catch(e){
     job=null;lock();
     if(token===epoch)status(e.message,true)
   }
 }
 function command(op,label,fn,primary=false,glyph){
   const b=action(glyph,label,e=>{if(!job&&!(e?.detail>1))fn()},primary);
   b.dataset.op=op;return b
 }
 function persist(op,args,message){
   run(op,args,data=>{
     state=data;commands=data.commands;
     if(['save','restore','recover'].includes(op))resetVariant();
     else{
       if(!changed(draft.baseline,data).length)draft.revision=data.revision;
       if(draft.id&&!data.profiles.some(p=>p.id===draft.id))draft.id=''
     }
     navigation();navigate(page||'profiles');status(message)
   })
 }
 function recovery(){
   return command('recover','Revenir au dernier profil valide',()=>persist('recover',{},'Réglages restaurés.'),false,'retry')
 }
 function review(){
   if(!draft||job||!valid())return;
   const profile=state.profiles.find(p=>p.id===draft.id&&!changed(p,draft).length);
   const name=profile?'« '+profile.name+' »':'le profil personnel';
   confirmAction('Conserver ces réglages ?',[
     text('Appliquer '+name+' au '+modelLabel(model)+' à partir de la révision '+state.revision+'.'),
     list(changed()),hint('Les consignes communes et les autres modèles restent inchangés. La configuration précédente reste dans l’historique.')
   ],'Conserver',()=>persist('save',{tuning:draft.tuning,limits:draft.limits,...(profile?{id:profile.id}:{})},'Réglages enregistrés et relus.'))
 }

 // J’échantillonne uniquement la vue visible. Le cycle suivant attend la
 // réponse du précédent pour éviter toute accumulation sur un PC chargé.
 const points=[];
 function addSample(series,value){
   if(series.length&&value.engine?.pid!==series.at(-1).engine?.pid)series.length=0;
   series.push(value);if(series.length>120)series.shift()
 }
 function stopPolling(){clearTimeout(timer);timer=null}
 function polling(){
   stopPolling();
   if(!active()||job||!panel().open||document.hidden||!state)return;
   const watching=page==='overview'&&!paused;
   const following=['inspect','web','memory','work','dev'].includes(page)&&app.active?.id===target&&!!target;
   if(watching||following)timer=setTimeout(()=>watching?measure():readDiagnostic(),1000)
 }
 function curve(key){
   const plot=el('div','gm-plot');
   plot.setAttribute('aria-hidden','true');
   const peak=Math.max(1,...points.map(point=>point[key]??0));
   for(const point of points){
     const bar=el('i');
     bar.style.height=(100*(point[key]??0)/peak)+'%';plot.append(bar)
   }
   return plot
 }
 function meter(label,key,formatter){
   return group('gm-meter',hint(label),el('strong','',formatter(sample[key])),curve(key))
 }
 function engineDetails(engine){
   const rows=[['Modèle chargé',engine?titleFor(engine.model):'Aucun moteur chargé']];
   if(engine){
     rows.push(['Processus',engine.pid],['Calcul',engine.hardware],
       ['Choix du profil',format('context',engine.tuning?.context)],['Besoin calculé',unit(engine.demand,'jetons')],
       ['Fenêtre demandée',engine.requested===0?'Auto':unit(engine.requested,'jetons')],
       ['Fenêtre chargée',unit(engine.context,'jetons')],['Confirmation du serveur',engine.confirmed],
       ['Réserve vidéo',unit(engine.reserveMib,'Mio')],['Plafond de réflexion',unit(engine.reasoningLimit,'jetons')],
       ['Chargement',ms(engine.loadMs)],['Appels au moteur',num(engine.calls)]);
     if(engine.notice)rows.push(['Ajustement',engine.notice])
   }
   return list(rows)
 }
 function showSample(){
   const target=$('#gmMetrics');
   if(!target||!sample)return;
   const {engine}=sample,last=engine?.last;
   if(!engine){
     // Je garde le bouton en place pour conserver le focus pendant les relevés.
     let idle=target.querySelector('#gmIdle');
     if(!idle){
       const selected=state.models.find(item=>item.key===model);
       const available=selected?.available;
       const next=available?'Accéder au préchargement':'Vérifier le modèle';
       idle=group('gm-stack');idle.id='gmIdle';
       target.replaceChildren(card('Moteur au repos',
         text(available?selected.name+' se chargera à la prochaine demande. Tu peux aussi le préparer maintenant.':
           selected.name+' est absent ou incomplet. Vérifie les fichiers ou gère les modèles dans les paramètres.'),
         row(action(available?'play':'shield',next,()=>navigate('model',available?'preload':'verify'),true))),idle);
     }
     const cpu=sample.appCpu==null&&points.length<2?'Mesure en cours…':unit(sample.appCpu,'%');
     idle.replaceChildren(group('gm-meters',meter('RAM disponible','ramAvailable',bytes),meter('RAM d’Issou.AI','appRam',bytes),
       meter('CPU d’Issou.AI','appCpu',()=>cpu)),
       hint('RAM totale du PC · '+bytes(sample.ramTotal)+'   /   Jusqu’à 120 relevés. Chaque courbe suit sa propre échelle.'));
     return
   }
   target.replaceChildren(
     group('gm-meters',meter('RAM du moteur','engineRam',bytes),meter('CPU du moteur','engineCpu',n=>unit(n,'%')),meter('RAM d’Issou.AI','appRam',bytes)),
     hint('Jusqu’à 120 relevés depuis le dernier changement de processus. Chaque courbe suit sa propre échelle.'),
     group('gm-columns',
       card('Moteur actif',engineDetails(engine)),
       card('Ressources du PC',list([
         ['RAM disponible',bytes(sample.ramAvailable)],['RAM totale',bytes(sample.ramTotal)],
         ['CPU d’Issou.AI',unit(sample.appCpu,'%')],['Pic RAM du moteur',bytes(sample.enginePeak)],
         ['GPU du moteur',unit(sample.gpu,'%')],['VRAM du moteur',bytes(sample.vram)],
         ['Carte au chargement',engine?.card?.name],['VRAM libre au chargement',unit(engine?.card?.free,'Mio')]
       ]),hint('Une mesure absente peut dépendre du pilote ou de l’attribution au processus.'))));
   if(last)target.append(card(last.running?'Appel en cours':last.interrupted?'Appel interrompu':'Dernier appel du moteur',list([['Entrée',unit(last.promptTokens,'jetons')],
     ['Production',unit(last.tokens,'jetons')],['Premier texte généré',ms(last.firstMs)],['Durée',ms(last.ms)],
     ['Débit',unit(last.tps,'jetons/s')],['Sortie tronquée',last.truncated]])))
 }
 async function measure(){
   const token=epoch;
   try{
     const data=await request('metrics');
     if(token!==epoch||paused||!panel().open)return;
     addSample(points,data);sample=data;showSample()
   }catch(e){
     if(token===epoch)$('#gmMetrics')?.replaceChildren(text(e.message))
   }finally{if(token===epoch)polling()}
 }
 function overview(root){
   const toggle=action(paused?'play':'pause',paused?'Reprendre les mesures':'Suspendre les mesures',()=>{
     paused=!paused;navigate('overview')
   });
   const info=group('gm-stack',text(paused?'Mesures suspendues.':'Lecture des compteurs…'));info.id='gmMetrics';
   root.append(row(toggle,action('trash','Effacer les courbes',()=>{points.length=0;showSample()})),
     row(action('pulse',app.active?'Suivre la demande':'Examiner la dernière réponse',()=>{
       target=app.turns.at(-1)?.id;navigate('inspect')
     }),action('brain','Gérer le modèle',()=>navigate('model'))),info);
   if(paused)showSample();else measure()
 }

 // Les unités, bornes et explications servent aux champs, à la comparaison
 // et à l’aperçu du fichier. Rust valide de nouveau la configuration entière.
 const depths={auto:'Automatique',short:'Courte demande',comparison:'Comparaison ou version',deep:'Recherche détaillée',custom:'Personnalisée'};
 const names={
   context:'Contexte',cpu:'Processeur seul',device:'Carte de calcul',threads:'Fils CPU',batch:'Lot',ubatch:'Sous-lot',
   reserveMib:'Réserve vidéo',idleMinutes:'Libération automatique',temperature:'Température',topP:'Top P',topK:'Top K',
   repeatPenalty:'Pénalité de répétition',chatTokens:'Réponse en Chat',workTokens:'Réponse en Working',devTokens:'Réponse en Dev',
   reasoningTokens:'Réflexion',webDepth:'Profondeur',webQueries:'Requêtes',webSources:'Sources',webSeconds:'Temps Web',
   memoryPassages:'Passages maximum',chatCycle:'Chat par cycle',chatTotal:'Chat au total',workCycle:'Working par cycle',
   workTotal:'Working au total',devCycle:'Dev par cycle',devTotal:'Dev au total'
 };
 const ranges={
   temperature:[0.05,1.2,0.01],topP:[0.1,1,0.01],topK:[1,100],repeatPenalty:[1,1.3,0.01],
   threads:[1,64],reserveMib:[0,8192,1,512],idleMinutes:[0,120],
   chatTokens:[0,32768,1,64],workTokens:[0,32768,1,64],devTokens:[0,32768,1,64],reasoningTokens:[0,12288,1,64],
   webQueries:[1,8],webSources:[1,24],webSeconds:[10,90],memoryPassages:[0,8],
   chatCycle:[1,14],chatTotal:[1,14],workCycle:[1,14],workTotal:[1,28],devCycle:[1,20],devTotal:[1,72]
 };
 function format(key,value){
   if(value==null)return absent;
   if(key==='cpu')return value?'Oui':'Non';
   if(key==='device')return value||'Automatique';
   if(key==='webDepth')return depths[value]||absent;
   if(key==='context')return ProfilePanel.contextLabel(value);
   if(!value&&key==='idleMinutes')return 'Maintien en mémoire';
   if(!value&&(ranges[key]?.[3]||key==='memoryPassages'))return 'Auto';
   const suffix=key.endsWith('Tokens')?'jetons':{webSeconds:'s',reserveMib:'Mio',idleMinutes:'min'}[key];
   return suffix?unit(value,suffix):num(value)
 }
 function validate({tuning,limits},maxThreads){
   const values={...tuning,...limits};
   for(const [key,[min,max,step=1,lower]] of Object.entries(ranges)){
     const n=ProfilePanel.decimal(values[key]);
     if(!Number.isFinite(n)||n<min||n>max||n&&n<lower||step===1&&!Number.isInteger(n)){
       return names[key]+' · Choisis '+(lower?'0 ou ':'')+'une valeur entre '+num(lower||min)+' et '+num(max)+'.'
     }
   }
   if(tuning.threads>maxThreads)return 'Ce PC propose '+maxThreads+' fils de calcul.';
   if(tuning.ubatch>tuning.batch)return 'Le sous-lot ne peut pas dépasser le lot.';
   for(const mode of Object.keys(shortMode)){
     if(limits[mode+'Cycle']>limits[mode+'Total'])return shortMode[mode]+' · Le nombre d’appels par cycle dépasse le total.'
   }
   return ''
 }
 function valid(){
   const message=draft.revision!==state.revision?'Le profil de départ a changé. Relis les différences dans Profils et essais.':validate(draft,hardware?.maxThreads);
   if(message)status(message,true);return !message
 }
 function field(key,description,options){
   const area=Object.hasOwn(draft.tuning,key)?'tuning':'limits';
   const values=draft[area],saved=state[area],wrap=el('label','gm-field');
   const help=hint(''),title=el('strong','',names[key]);
   const selected=(obj)=>key==='device'&&obj.cpu?'cpu':obj[key];
   const display=obj=>selected(obj)==='cpu'?'Processeur seul':format(key,obj[key]);
   function update(){
     const parts=['Enregistré · '+display(saved)];
     if(!equal(selected(saved),selected(values)))parts.push('Essai · '+display(values));
     const engine=sample?.engine;
     if(engine?.model===model&&engine.tuning&&area==='tuning'){
       if(key==='context')parts.push('Chargé · '+unit(engine.context,'jetons'));
       else if(key==='device')parts.push('Calcul · '+(engine.hardware||absent));
       else if(key==='reserveMib')parts.push('Appliqué · '+unit(engine.reserveMib,'Mio'));
       else parts.push('Moteur · '+display(engine.tuning))
     }
     help.textContent=parts.join('   /   ');
     wrap.classList.toggle('gm-edited',!equal(selected(saved),selected(values)))
   }
   function assign(value){
     if(key==='device'){
       values.cpu=value==='cpu';values.device=values.cpu?'':value
     }else values[key]=value;
     update();syncDraft();status('');
     if(key==='webDepth')$('#gmCustom').hidden=value!=='custom'
   }
   let control;
   if(options)control=select(names[key],options,selected(values),value=>assign(typeof saved[key]==='number'?Number(value):value));
   else{
     const [min,max,step=1]=ranges[key];
     control=Object.assign(el('input'),{type:'number',min,max,step,value:ProfilePanel.decimal(values[key])});
     if(key==='threads'&&hardware)control.max=Math.min(max,hardware.maxThreads);
     control.setAttribute('aria-label',names[key]);control.oninput=()=>assign(control.valueAsNumber)
   }
   control.dataset.field=key;
   wrap.append(group('gm-copy',title,hint(description),help),control);
   wrap.refresh=update;update();return wrap
 }
 function reset(){
   resetVariant();lastReport=null;navigate(page);status('Réglages personnels rétablis dans le brouillon.')
 }
 function engineAction(op,label,result){
   const button=command(op,label,()=>run(op,{},data=>{
     refreshEngine();
     result.replaceChildren(text(data.message||[data.valid?'Réponse validée.':'Réponse non validée.',ms(data.ms),unit(data.tokens,'jetons')].join(' · ')));
     if(data.engine)result.append(engineDetails(data.engine))
   }));
   const installed=state.models.some(m=>m.key===model&&m.available);
   if(!installed&&!['unload','verify'].includes(op)){button.disabled=true;button.title='Installe le modèle via Paramètres → Général.'}
   return button
 }
 async function refreshEngine(){
   const token=epoch;
   try{
     const current=await request('metrics');
     if(token!==epoch)return;
     sample=current;
     for(const wrap of $$('#gmContent .gm-field'))wrap.refresh()
   }catch(e){if(token===epoch)status(e.message,true)}
 }
 function modelView(root){
   const m=state.models.find(item=>item.key===model),result=group('gm-stack');
   const device=group('gm-stack');
   function calculation(){
     const choices=[['','Automatique'],['cpu','Processeur seul']];
     for(const c of hardware?.cards||[])choices.push([c.device,c.device+' · '+c.name]);
     if(draft.tuning.device&&!choices.some(([id])=>id===draft.tuning.device))choices.push([draft.tuning.device,draft.tuning.device+' · non vérifiée']);
     device.replaceChildren(field('device','Choix Vulkan vérifié au démarrage. En cas d’absence, consulte la carte réellement utilisée.',choices),
       command('cards','Détecter les cartes Vulkan',()=>run('cards',{},data=>{hardware=data;calculation()}),false,'retry'));
     if(hardware)device.append(hint(hardware.cards.length?hardware.cards.map(c=>c.name+' · '+unit(c.free,'Mio libres')+' sur '+unit(c.total,'Mio')).join(' / '):'Aucune carte Vulkan détectée. Vérifie le pilote ou utilise le processeur.'))
   }
   calculation();
   const batches=[32,64,128,256,512,1024].map(n=>[n,num(n)]);
   root.append(card(m.name,
     hint((m.available?'Disponible sur ce PC':'Absent ou incomplet')+' · '+bytes(m.bytes)+' attendus. La vérification contrôle les fichiers locaux.'),
     row(...[['verify','Vérifier'],['preload','Précharger'],['restart','Redémarrer'],['unload','Libérer']].map(([op,name])=>engineAction(op,name,result))),result),
     card('Fenêtre de contexte',field('context','Au rechargement. Le moteur peut réduire cette fenêtre selon la mémoire disponible.',ProfilePanel.contexts.map(n=>[n,ProfilePanel.contextLabel(n)])),
       row(action('up','Préparer le palier suivant',()=>{
         const base=draft.tuning.context||(sample?.engine?.model===model?sample.engine.context:0);
         const next=ProfilePanel.contexts.find(n=>n>base);
         if(!next){status('Le plus grand palier est déjà sélectionné.');return}
         draft.tuning.context=next;navigate('model');status('Palier préparé. Lance un essai pour le vérifier.')
       }),action('pulse','Où passent mes jetons ?',()=>navigate('inspect')))),
     card('Rédaction · prochain message',
       field('temperature','De 0,05 à 1,20. Une valeur élevée varie davantage le vocabulaire.'),
       field('topP','De 0,10 à 1. Réduis cette valeur pour privilégier les mots les plus probables.'),
       field('topK','De 1 à 100 mots candidats à chaque étape.'),
       field('repeatPenalty','De 1 à 1,30. Une valeur élevée décourage les répétitions.'),
       action('edit','Voir les consignes communes',()=>{close();preferences();$('.prefs-tab[data-id="instructions"]').click()})),
     details('Longueur de réponse et réflexion',
       hint('Pour le prochain message. La réponse et la réflexion partagent le budget de chaque passe. Si la réflexion est courte, le texte visible peut dépasser sa réserve. La place dépend aussi de l’entrée, des outils et de la fenêtre chargée.'),
       ...['chatTokens','workTokens','devTokens'].map(key=>field(key,'0 pour Auto, ou 64 à 32 768 jetons par passe.')),
       field('reasoningTokens','0 pour Auto, ou 64 à 12 288 jetons dans la limite du serveur. Le raisonnement active l’équipe en Working et Dev.')),
     details('Calcul, mémoire et rechargement',device,
       field('threads','Fils CPU au prochain chargement, de 1 à '+(hardware?.maxThreads||64)+'.'),
       field('batch','Jetons traités par lot au rechargement.',batches),field('ubatch','Jetons par sous-lot, dans la limite du lot.',batches),
       field('reserveMib','De 512 à 8 192 Mio réservés au chargement. 0 pour Auto, soit '+unit(state.reserveAutoMib,'Mio')+'.'),
       field('idleMinutes','Au repos, de 1 à 120 minutes. 0 maintient le modèle en mémoire.')),
     row(...(m.available?[trial('try','Tester ces réglages')]:[]),action('retry','Annuler les changements',reset)));
   refreshEngine()
 }

 function summary(data){
   return list([['Contrôle réussi',data.valid],['Durée',ms(data.ms)],['Premier texte',ms(data.firstMs)],
     ['Production',unit(data.tokens,'jetons')],['Pic RAM',bytes(data.peakRam)]])
 }
 function measurements(title,m){
   const results=card(title,list([['Médiane',ms(m.medianMs)],['Dispersion',ms(m.spreadMs)],
     ['Premier texte médian',ms(m.medianFirstMs)],['Débit médian',unit(m.medianTps,'jetons/s')],
     ['Chargement',ms(m.loadMs)],['Pic RAM',bytes(m.peakRam)],['Contrôles réussis',num(m.success)+' / '+m.attempts.length],
     ['Troncatures',num(m.truncated)]]));
   for(const a of m.attempts){
     results.append(details(a.name+' · '+ms(a.ms),summary(a),text(a.answer),hint(a.truncated?'Réponse écourtée':unit(a.tps,'jetons/s'))))
   }
   return results
 }
 function diagnosis(d,preview){
   const states={nonTeste:'Non testé',memoire:'Marge mémoire insuffisante',repli:'Repli du moteur',
     nonConfirme:'Contexte non confirmé',mesureAbsente:'Mesure absente',echec:'Échec',valide:'Validé',
     partiel:'Partiel',annule:'Annulé',erreur:'Erreur',restaure:'Restauré',decharge:'Déchargé',incomplet:'Incomplet'};
   const result=group('gm-stack',list([['Bilan des essais',states[d.status]],['Dernière étape',d.stage],
     ['Mémoire disponible au départ',bytes(d.initialFreeRamBytes)],['Moteur chargé au départ',d.initiallyLoaded],
     ['Profil intact',d.profileUnchanged],
     ['Moteur après essai',states[d.restoration]],['Réglages et redémarrage',states[d.control]],
     ['Interruption vérifiée',d.interruptionChecked]]),
     hint('La capacité confirmée est celle du moteur. Le volume lu est celui de la question de test. Un palier non testé reste à vérifier.'),
     ...d.levels.map(l=>details(num(l.requested)+' jetons · '+states[l.state],list([
       ['Capacité confirmée',unit(l.confirmed,'jetons')],['Volume lu',unit(l.exercised,'jetons')],['Chargement',ms(l.loadMs)]]))));
   for(const a of d.checks)result.append(details(a.test+' · '+(a.correct?'Réussi':'À vérifier')+' · '+ms(a.ms),
     list([['Moteur',a.backend+' · '+a.gpuFamily],['Contexte confirmé',num(a.confirmed)],['Chargement',ms(a.loadMs)],
       ['Premier texte',ms(a.firstMs)],['Débit',unit(a.tokensPerSecond,'jetons/s')],['Entrée',num(a.promptTokens)],
       ['Production totale',num(a.totalTokens)],['Texte visible recompté',num(a.visibleTokens)],
       ['Budget de réflexion',num(a.reasoningBudget)],['Réflexion observée',a.reasoning],['Réflexion mesurée',num(a.reasoningTokens)],
       ['Réponse écourtée',a.truncated],['Pic RAM',bytes(a.peakRamBytes)],['Mémoire graphique',bytes(a.vramBytes)]])));
   if(preview){
     const area=group('gm-stack');
     const show=()=>area.replaceChildren(el('pre','gm-json',preview.report),
       row(command('exportSupport','Enregistrer le diagnostic…',()=>run('exportSupport',{token:preview.token}),true,'download')));
     area.append(row(action('file','Afficher le diagnostic avant export',show)));
     result.append(hint('Questions de test locales. Le fichier ne contient ni questions, ni réponses, ni chemins. Aucun envoi automatique.'),area)
   }
   return result
 }
 function showReport(){
   if(!lastReport||lastReport.model!==model)return;
   const {op,data}=lastReport;
   const result=card('Dernier essai · '+modelLabel(model),hint('Révision de départ '+lastReport.revision+'.'));
   if(data.baseline&&data.candidate)result.append(list(changed({tuning:data.baseline,limits:{}},{tuning:data.candidate,limits:{}})));
   if(op==='qualify'){
     if(data.diagnostic)result.append(diagnosis(data.diagnostic,data.preview));
     else result.append(text(data.valid?'Contrôles réussis.':'Qualification incomplète.'));
     for(const [key,title] of [['reference','Référence'],['writing','Rédaction'],['startup','Rechargement'],['reloaded','Retour au profil']]){
       const m=data[key];if(m)result.append(details(title,summary(m),text(m.answer)))
     }
   }else if(op==='try'){
     result.append(summary(data),text(data.answer),engineDetails(data.engine))
   }else{
     result.append(text(data.decision),list([['Gain médian',unit(data.gainPct,'%')],['Paires favorables',num(data.favorable)+' / '+data.a.attempts.length]]),
       group('gm-columns',measurements('Profil personnel',data.a),measurements('Variante',data.b)));
     if(data.recommended&&data.candidate&&state.revision===lastReport.revision){
       result.append(action('check','Préparer cette variante',()=>{
         draft.tuning={...data.candidate};syncDraft();review()
       },true))
     }
   }
   for(const n of data.notes||[])result.append(hint(n));
   return result
 }
 function trial(op,label){
   return command(op,label,()=>{
     if(!valid())return;
     const testing=op==='try'||op==='compare';
     const args=testing?{tuning:draft.tuning}:{};
     if(op==='compare'&&equal(draft.tuning,state.tuning)){
       status('Choisis un autre profil ou modifie au moins un réglage du modèle.',true);return
     }
     run(op,args,data=>{
       lastReport={op,data,model,revision:state.revision};
       navigate('profiles');$('#gmTrialResult')?.scrollIntoView({block:'start'})
     })
   },op==='try','play')
 }
 function profilePreview(profile){
   return list(Object.entries({...profile.tuning,...profile.limits}).map(([key,v])=>[names[key]||key,format(key,v)]))
 }
 function profiles(root){
   const installed=state.models.find(item=>item.key===model)?.available;
   const delta=changed();
   const intro=card('Optimiser mon IA',
     hint('Les essais locaux utilisent les réglages du modèle. Les limites du Web, de la mémoire et des agents ne changent pas pendant ces essais.'),
     delta.length?list(delta):text('Le brouillon reprend les réglages personnels.'));
   if(draft.revision!==state.revision){
     intro.append(text('Le profil enregistré a changé. Vérifie les différences avant de réutiliser ce brouillon.'),
       action('retry','Repartir de la révision '+state.revision,()=>{
         draft.revision=state.revision;draft.baseline={tuning:state.tuning,limits:state.limits};navigate('profiles')
       }))
   }
   if(installed)intro.append(
     row(trial('try','Tester ces réglages'),trial('compare','Comparer au profil personnel'),trial('optimize','Optimiser mon IA'),trial('qualify','Vérifier mon '+modelLabel(model))),
     hint('La comparaison alterne cinq paires après chauffe. Le modèle peut se recharger plusieurs fois. L’optimisation et la vérification partent des réglages enregistrés. La vérification teste les paliers jusqu’à la limite matérielle et prépare un bilan exportable.'));
   else intro.append(hint('Installe ce modèle dans Paramètres → Général pour lancer un essai sur ce PC.'));
   intro.append(row(action('brain','Modifier les valeurs',()=>navigate('model')),action('retry','Revenir au profil personnel',reset)));
   root.append(intro);
   const report=showReport();
   if(report){report.id='gmTrialResult';root.append(report)}
   const name=Object.assign(el('input'),{type:'text',placeholder:'Nom du profil',maxLength:64});
   name.setAttribute('aria-label','Nom du profil');
   function saveAs(op){
     const label=name.value.trim();
     if(!label){name.focus();status('Donne un nom à la nouvelle copie.',true);return}
     if(op==='create'&&!valid())return;
     persist(op,{name:label,...(op==='create'?{tuning:draft.tuning,limits:draft.limits}:{})},'Copie ajoutée sans changer le profil actif.')
   }
   const exportProfile=()=>{
     if(!valid())return;
     confirmAction('Exporter le profil '+modelLabel(model)+' ?',[
       text('Le fichier JSON contient les réglages du brouillon et les limites de ce modèle. Les textes, les accès et les journaux restent sur ce PC.'),
       profilePreview(draft)
     ],'Choisir le fichier',()=>run('export',{tuning:draft.tuning,limits:draft.limits}))
   };
   root.append(card('Capturer mon '+modelLabel(model),
     hint('Crée une copie du brouillon ou importe un fichier JSON du même modèle. La copie reste inactive.'),
     name,row(command('create','Créer la copie',()=>saveAs('create'),false,'plus'),
       command('import','Importer…',()=>saveAs('import')),command('export','Exporter le brouillon…',exportProfile,false,'download'))));
   function rename(op,item){
     const edit=Object.assign(el('input'),{value:item.name+(op==='duplicate'?' (copie)':''),maxLength:64});
     edit.setAttribute('aria-label','Nouveau nom');
     const label=op==='duplicate'?'Dupliquer':'Renommer';
     confirmAction(label+' le profil',[edit],label,()=>persist(op,{id:item.id,name:edit.value.trim()},'Catalogue des profils actualisé.'));
     edit.select()
   }
   if(state.profiles.length){
     const catalog=card('Profils enregistrés');
     for(const item of state.profiles){
       const active=item.id===state.active;
       const diff=changed(state,item);
       const actions=row(action('edit','Charger dans le brouillon',()=>{
         Object.assign(draft,{tuning:{...item.tuning},limits:{...item.limits},id:item.id});
         navigate('profiles');status('Brouillon chargé. Rien n’a été appliqué.')
       }),command('rename','Renommer',()=>rename('rename',item)),
         command('duplicate','Dupliquer',()=>rename('duplicate',item)));
       if(!active)actions.append(command('delete','Retirer',()=>persist('delete',{id:item.id},'Profil retiré.'),false,'trash'));
       catalog.append(details(item.name+(active?' · actif':''),hint(date(item.stamp)),diff.length?list(diff):text('Réglages identiques au profil actif.'),actions))
     }
     root.append(catalog)
   }
   const history=card('Historique',hint('La référence initiale reste protégée. Une restauration crée une nouvelle révision.'));
   for(const old of [state.initial,...state.history]){
     const diff=changed(state,old);
     const label=old.stamp?old.name+' · '+date(old.stamp):old.name;
     history.append(details(label,diff.length?list(diff):text('Réglages identiques.'),
       command('restore','Restaurer',()=>confirmAction('Restaurer cette version ?',[
         text(modelLabel(model)+' · '+label),list(diff),hint('Les consignes communes et les autres modèles restent inchangés.')
       ],'Restaurer',()=>persist('restore',{id:old.id},'Version restaurée.')),false,'retry')))
   }
   root.append(history)
 }


 // J’identifie le message par le couple fil et tour. Le texte de la question
 // est déjà affiché dans le chat et ne fait pas partie de cette consultation.
 function messagePicker(root){
   const turns=app.turns.filter(t=>t.thread===app.thread);
   if(!turns.length){root.append(hint('Ouvre une conversation pour retrouver le diagnostic d’une réponse.'));return}
   if(!currentTurn())target=turns.at(-1).id;
   const control=select('Réponse à examiner',turns.map((t,i)=>[t.id,(i+1)+' · '+shortMode[t.mode]+' · '+t.input.slice(0,100)]).reverse(),target,id=>{
     target=id;navigate(page)
   });
   control.id='gmTurn';
   const report=group('gm-stack',hint('Lecture locale du diagnostic…'));report.id='gmReport';
   root.append(control,report);readDiagnostic()
 }
 async function readDiagnostic(){
   const token=epoch,id=++reading,turn=currentTurn(),box=$('#gmReport');
   if(!turn||!box)return;
   try{
     const d=await request('inspect',{thread:turn.thread,turn:turn.id});
     if(token!==epoch||id!==reading||d.thread!==app.thread||d.id!==target)return;
     const view=page==='inspect'?answerReport(d):page==='web'?webReport(d.web):page==='memory'?memoryReport(d):toolReport(d.tools,turn);
     box.replaceChildren(view);box.dataset.turn=turn.id;
     if(!d.provisional&&['work','dev'].includes(page)){
       const info=await request('tools',{thread:turn.thread,turn:turn.id});
       if(token===epoch&&id===reading&&target===turn.id&&app.thread===turn.thread)box.replaceChildren(toolReport(info,turn))
     }
   }catch(e){if(token===epoch&&id===reading)box.replaceChildren(text(e.message))}
   finally{if(token===epoch&&id===reading)polling()}
 }
 function budget(used,max){
   return num(used)+(Number.isFinite(max)?' sur '+num(max):'')
 }
 function answerReport(d){
   const report=group('gm-stack');
   const outcome=card((d.provisional?'Diagnostic provisoire':'Diagnostic')+' · '+(Activity.states[d.status]||'État inconnu'),
     text(d.stop),hint(shortMode[d.mode]+' · '+titleFor(d.model)+' · Révision '+(d.revision??'inconnue')));
   if(d.web.stop&&d.web.stop!==d.stop)outcome.append(text(d.web.stop));
   if(!d.detailed)outcome.append(hint('Ce tour ne contient pas de trace détaillée. Les mesures absentes restent indisponibles.'));
   outcome.append(hint('Consultation locale, sans nouvelle recherche ni génération.'),
     row(action('globe','Voir le détail Web',()=>navigate('web'),true),
       action('notebook','Mémoire',()=>navigate('memory')),
       action('team','Agents et outils',()=>navigate(d.mode==='dev'?'dev':'work'))));
   report.append(outcome,
     group('gm-columns',
       card('Mission',list([['Durée active',ms(d.activeMs)],['Réflexion',ms(d.thinkingMs)],['Avant le premier texte',ms(d.firstTextMs)],
         ['Appels au modèle',num(d.calls)],['Entrée cumulée estimée',unit(d.estimatedInput,'jetons')],['Production cumulée',unit(d.generatedTokens,'jetons')]])),
       card('Contexte et références',list([['Fenêtre chargée',unit(d.context,'jetons')],['Confirmée',d.confirmed],['Réductions du contexte',num(d.compactions)],
         ['Pages lues',num(d.web.pages)],['Extraits seuls',num(d.web.snippets)],['Passages transmis',num(d.memory.sent)]]))));
   if(d.composition){
     const names={instructions:'Consignes',request:'Question',history:'Historique',attachments:'Pièces jointes',memory:'Fiches',web:'Web',response:'Réponse',reasoning:'Réflexion'};
     report.append(card('Où passent mes jetons ?',hint('Premier appel de rédaction. Estimation de l’entrée et plafonds de sortie.'),
       list(Object.entries(d.composition).map(([k,v])=>[names[k]||k,unit(v,'jetons')]))))
   }
   if(d.references){
     const refs=d.references;
     const links=[['Web',refs.web.map(i=>'['+i+']').join(' ')||'Aucune'],
       ['Mémoire',refs.memory.map(i=>'[M'+i+']').join(' ')||'Aucune'],['Non résolues',num(refs.unknown)]];
     if(refs.memory.length)links.push(['Fiches purgées ou inaccessibles',refs.memoryUnavailable==null?'Accès actuel inconnu':num(refs.memoryUnavailable)]);
     report.append(card('Références citées',list(links)))
   }
   if(d.rejections&&Object.keys(d.rejections).length)report.append(card('Contrôles des preuves',list(Object.entries(d.rejections))));
   const stages=d.stages.map(s=>[s.seq+' · '+(s.role||'Issou.AI')+' · '+(Activity.phases[s.phase]||s.phase),
     [Activity.states[s.state],s.attempt>1?'Essai '+s.attempt:'',ms(s.activeMs)].filter(Boolean).join(' · ')]);
   if(stages.length)report.append(card('Étapes · '+budget(stages.length,d.stageCount),list(stages)));
   report.append(action('shield','Préparer un rapport d’assistance',()=>navigate('maintenance','support')));
   return report
 }
 function diagnostic(root){messagePicker(root)}
 function webReport(w){
   const box=card('Recherche Web',list([
     ['Requêtes envoyées',budget(w.queries,w.queryLimit)],['Sources retenues',budget(w.sources,w.sourceLimit)],
     ['Pages lues',num(w.pages)],['Extraits seuls',num(w.snippets)],['Domaines lus',num(w.domains)],
     ['Temps Web',ms(w.elapsedMs)+(w.seconds?' sur '+unit(w.seconds,'s'):'')]
   ]));
   if(w.depth)box.append(hint('Stratégie · '+depths[w.depth]));
   if(w.versions)box.append(hint('Versions demandées · '+w.versions+' / non vérifiées · '+num(w.missingVersions)));
   if(w.stop)box.append(text(w.stop));
   if(w.limited)box.append(hint('Recoupement limité. Vérifie les domaines et les versions avant de conclure.'));
   return box
 }
 function web(root){
   messagePicker(root);
   const custom=group('gm-stack',field('webQueries','1 à 8 requêtes par mission.'),
     field('webSources','1 à 24 sources. Une seule source empêche le recoupement.'),
     field('webSeconds','10 à 90 secondes. Une limite basse peut interrompre les lectures.'));
   custom.id='gmCustom';custom.hidden=draft.limits.webDepth!=='custom';
   const selected=select('Demande publique',[
     ['python','Python documentation pathlib'],['poe','Path of Exile 2 patch notes 0.3.0'],['blender','Blender documentation animation']
   ],'python',()=>{});
   const result=group('gm-stack');
   const start=command('webTest','Tester Internet',()=>run('webTest',{text:selected.value},w=>result.replaceChildren(webReport(w))),false,'globe');
   start.disabled=!app.prefs.web||!!app.connection;
   root.append(card('Prochain message',field('webDepth','En mode personnalisé, Issou adapte la stratégie à la question dans les limites choisies.',Object.entries(depths)),custom,
     details('Plafonds par défaut',list([['Courte demande','2 requêtes · 8 sources · 35 s'],['Comparaison ou version','4 requêtes · 12 sources · 60 s'],['Recherche détaillée','8 requêtes · 24 sources · 90 s']]))),
     card('Essai en ligne',hint('Ce test envoie la demande publique choisie à Exa et utilise du quota. Il reprend les limites enregistrées.'),
       selected,row(start),start.disabled?hint('Active le Web dans le chat et quitte la connexion 3D pour lancer cet essai.'):result))
 }
 function memoryReport(d){
   return card('Fiches de cette réponse',list([['Passages retenus',budget(d.memory.passages,d.memory.limit)],
     ['Transmis après ajustement',num(d.memory.sent)],['Références citées',num(d.references?.memory?.length)]]))
 }
 function indexControl(){
   const root=$('#gmIndexControl');if(!root)return;
   const {done,current,total,paused,busy}=MemoryPanel.indexState();
   root.replaceChildren();
   if(done&&!paused)return;
   const toggle=action(paused?'play':'pause',paused?'Reprendre':'Suspendre',async()=>{
     toggle.disabled=true;
     await MemoryPanel.toggleIndex(e=>status(e.message,true));indexControl()
   });
   toggle.disabled=busy;
   root.append(hint((paused?'En pause':'Préchargement')+' · '+budget(current,total)),toggle)
 }
 function memory(root){
   messagePicker(root);
   const question=Object.assign(el('textarea'),{rows:3,maxLength:4096,placeholder:'Écris la question à vérifier…'});
   question.setAttribute('aria-label','Question à tester localement');
   const result=group('gm-stack'),check=group('gm-stack'),control=row();control.id='gmIndexControl';
   function test(){
     if(!question.value.trim()){status('Écris une question à tester.',true);question.focus();return}
     if(new TextEncoder().encode(question.value.trim()).length>4096){status('La question dépasse 4 096 octets.',true);return}
     result.replaceChildren();
     run('memory',{thread:app.thread,text:question.value.trim()},data=>{
       const scope={thread:'Fil',project:'Projet',auto:'Dossiers actifs'};
       const mode={auto:'Automatique',off:'Désactivée',custom:'Personnalisée'};
       result.append(list([['Sélection',scope[data.scope]||data.scope],['Accès',mode[data.mode]||data.mode],
         ['Fiches autorisées',num(data.allowed)],['Désactivées ou en erreur',num(data.disabled)],
         ['Hors sélection',num(data.excluded)],['Passages retenus',budget(data.passages,data.limit)]]));
       const priority={smart:'intelligente',high:'haute',extra:'complémentaire'};
       if(data.ranked.length)result.append(list(data.ranked.map(r=>[r.rank+' · '+r.title,'Lignes '+r.start+' à '+r.end+' · priorité '+(priority[r.priority]||'inconnue')])));
       else result.append(hint('Aucun passage sélectionné. Vérifie le périmètre et les droits des dossiers dans la mémoire.'))
     })
   }
   function index(op){
     check.replaceChildren();
     run(op,{},d=>check.append(list([['Index prêt',d.ready],['Documents',num(d.documents)],['Passages',num(d.passages)],['Reconstruit',d.rebuilt]])))
   }
   root.append(card('Pourquoi une fiche manque-t-elle ?',
     hint('Simulation en lecture seule avec la sélection et les limites enregistrées. Aucun envoi au Web ou au modèle.'),
     question,row(command('memory','Tester la question',test,true,'search'),
       action('notebook','Gérer la mémoire',()=>{close();MemoryPanel.open()})),result),
     card('Prochain message',field('memoryPassages','0 pour Auto, ou 1 à 8. Issou retient au plus cinq passages d’ordinaire et huit pour Working ou une analyse.')),
     card('Index de recherche',hint('La reconstruction conserve les fiches, les versions, la corbeille et les droits.'),
       control,row(command('index','Vérifier l’index',()=>index('index')),command('reindex','Reconstruire l’index…',()=>index('reindex'))),check));
   indexControl()
 }

 function toolReport(t,turn){
   const report=card('Mission · '+shortMode[turn.mode],hint(t.multiAgent?'Travail en équipe':'Travail direct'),
     list([['Appels du cycle',budget(t.cycleCalls,t.cycle)],['Appels cumulés',budget(t.calls,t.total)],
       ['Appels restants',num(t.remaining)],['Réserve de synthèse',num(t.reserved)],
       ['Objectifs terminés',budget(t.completed,t.goals)],['Fichiers produits',num(t.files)]]),
     hint('Durées imbriquées · application '+unit(t.appMinutes,'min')+', agent '+unit(t.agentMinutes,'min')+
       (turn.mode==='work'?', revue Working '+unit(t.reviewMinutes,'min'):'')+'. Ces durées ne s’additionnent pas.'));
   if(t.exports?.length)report.append(text('Formats prévus · '+t.exports.join(', ').toUpperCase()));
   for(const obj of t.objectives||[]){
     const name=turn.extra?.goals?.[obj.number-1]||'Objectif '+obj.number;
     report.append(details(name+' · '+(obj.completed?'Terminé':'À compléter'),list([
       ['Preuve enregistrée',obj.proof],['Références Web',num(obj.web)],['Références mémoire',num(obj.memory)],['Non résolues',num(obj.unknown)]])))
   }
   if(t.verification?.length)report.append(list(t.verification.map((f,i)=>['Fichier '+(i+1)+' · '+f.kind.toUpperCase(),f.valid?'Vérifié':'Manquant ou modifié'])));
   if(turn.mode==='dev')report.append(list([['Révision annoncée',t.devRevision],['Révision actuelle',t.currentRevision],
     ['Même révision',t.matchesRevision],['Tests enregistrés',num(t.tests)],['Vérification confirmée',t.verified]]));
   const controls=row(action('pulse','Voir les étapes',()=>navigate('inspect')));
   if(t.editorPending||t.pendingCommand)report.append(hint('Action non confirmée. Vérifie le résultat dans l’éditeur avant de poursuivre.'));
   else{
     if(t.canResume&&turn.resumable&&!restarted(turn)&&!app.active&&!app.pending){
       controls.append(action('retry','Reprendre la mission',()=>{close();resume(turn)}))
     }
     if(turn.mode==='dev'&&turn.project&&t.matchesRevision===true&&turn.extra?.verified&&turn.extra.launch&&turn.project===DevDesk.project()){
       controls.append(action('play','Essayer le projet',()=>{close();DevDesk.replay(turn)}))
     }else if(turn.mode==='dev'&&canRunPython(turn)){
       controls.append(action('play','Tester dans une copie',()=>{
         if(app.active||app.pending){status('Une mission est en cours.',true);return}
         close();send('python',{id:turn.id,tests:true})
       }))
     }
   }
   report.append(controls);return report
 }
 function tools(root){
   messagePicker(root);
   if(page==='dev'){
     const results=group('gm-stack');
     const inspect=()=>run('connectors',{},data=>{
       results.replaceChildren();
       if(!data.sessions.length)results.append(text('Aucun éditeur connecté.'));
       for(const s of data.sessions)results.append(card(s.name,s.ok?list([['Sélection',num(s.selected)],['Révision',s.revision],['Sélection et révision stables',s.stable]]):text('Connexion indisponible.')))
     });
     root.append(card('Projet et scènes 3D',
       hint('L’inspection relit la sélection de Blender et d’Unreal sans modifier la scène. Les connexions 3D restent locales, sans Web ni fiches.'),
       row(command('python','Vérifier Python',()=>run('python')),command('connectors','Examiner les sélections 3D',inspect,false,'cube'),
         action('gear','Gérer les connexions',()=>{close();send('connections')})),results))
   }
   const limits=card('Plafonds des prochaines missions',hint('La limite par cycle doit rester inférieure ou égale au total. Sans équipe, le plafond reste de 14 appels.'));
   for(const mode of page==='dev'?['dev']:['work','chat']){
     for(const key of [mode+'Cycle',mode+'Total'])limits.append(field(key,'De 1 à '+ranges[key][1]+' appels.'))
   }
   root.append(limits)
 }
 function maintenance(root){
   const controls=card('Contrôles locaux',hint('Le contrôle des fichiers ne lance aucun téléchargement. Libère le moteur avant une réparation du modèle.'),
     row(command('installation','Vérifier l’installation',()=>run('installation')),
       command('verify','Vérifier le '+modelLabel(model),()=>run('verify')),
       command('python','Vérifier Python',()=>run('python'))),
     row(command('repairModel','Réparer le '+modelLabel(model)+'…',()=>run('repairModel')),
       command('repairPython','Réparer Python…',()=>run('repairPython')),
       action('notebook','Vérifier la mémoire',()=>navigate('memory','index'))),
     hint('Le secours restaure les réglages de tous les modèles et les consignes communes.'),row(recovery()));
   const log=group('gm-stack'),support=group('gm-stack');
   let events=[];
   const filter=select('Fonction à afficher',[['','Toutes les fonctions'],...Object.entries(sections).map(([k,[,v]])=>[k,v])],'',display);
   const failures=Object.assign(el('input'),{type:'checkbox',onchange:display});
   const label=el('label','gm-row');label.append(failures,'Incidents seulement');
   function display(){
     const shown=events.filter(e=>(!filter.value||e.component===filter.value)&&(!failures.checked||e.status!=='ok'));
     log.replaceChildren(hint(num(shown.length)+' événement'+(shown.length>1?'s':'')+' affiché'+(shown.length>1?'s':'')));
     for(const e of shown){
       const result={ok:'Terminé',error:'Échec',cancelled:'Annulé'}[e.status];
       log.append(details(e.label+' · '+result+' · '+date(e.stamp),
         text(e.reason),hint(sections[e.component]?.[1]+' · '+ms(e.ms)+' · Issou.AI '+e.version)))
     }
   }
   function preview(){
     support.replaceChildren();
     run('support',{},data=>{
       support.append(el('pre','gm-json',data.report),row(
         command('exportSupport','Exporter ce rapport…',()=>run('exportSupport',{token:data.token}),true,'download')))
     })
   }
   root.append(controls,
     card('Rapport d’assistance',hint('Relis le fichier avant de l’enregistrer sur le PC. Aucun envoi automatique.'),
       row(command('support','Prévisualiser le rapport',preview,false,'file')),support),
     card('Journal GM',hint('Sur ce PC · au maximum 500 événements et 7 jours.'),
       row(command('logs','Voir les événements',()=>run('logs',{},data=>{events=data.events;display()}),false,'retry'),
         command('clearLogs','Effacer le journal GM…',()=>run('clearLogs',{},()=>{events=[];display();support.replaceChildren()}))),
       row(filter,label),log))
 }
 return {init,administration,receive,inspectButton,shortcut,lookup,addSample,validate,changed}
})();
if(typeof module!=='undefined')module.exports=GmPanel;
else Object.assign(glyphs,{
 pulse:'M2 12h5l3-9 4.5 18 3-9H22',
 sliders:'M3 6h5m5 0h8M3 12h11m5 0h2M3 18h3m5 0h10M8 6a2.5 2.5 0 1 1 5 0 2.5 2.5 0 1 1-5 0M14 12a2.5 2.5 0 1 1 5 0 2.5 2.5 0 1 1-5 0M6 18a2.5 2.5 0 1 1 5 0 2.5 2.5 0 1 1-5 0'
});
