'use strict';
// Je manipule des jours civils : la semaine ne gagne ni ne perd un jour au changement d'heure.
const PlanningDates=(()=>{
 const day=d=>[String(d.getFullYear()).padStart(4,'0'),String(d.getMonth()+1).padStart(2,'0'),String(d.getDate()).padStart(2,'0')].join('-');
 const local=s=>new Date(s+'T12:00:00');
 const plus=(s,n)=>{const d=local(s);d.setDate(d.getDate()+n);return day(d)};
 const monday=s=>plus(s,-((local(s).getDay()+6)%7));
 const format=(s,options)=>local(s).toLocaleDateString('fr-FR',options);
 const short=s=>format(s,{weekday:'short',day:'numeric',month:'short'});
 const hour=s=>s?.slice(11,16)?.replace(':',' h ')||'';
 const timeSpan=e=>hour(e.start)+' – '+(e.start.slice(0,10)===e.end.slice(0,10)?'':short(e.end.slice(0,10))+' ')+hour(e.end);
 const duration=n=>n>=60?Math.floor(n/60)+' h'+(n%60?' '+String(n%60).padStart(2,'0'):''):n+' min';
 const onDay=(events,s)=>events.filter(e=>e.start<plus(s,1)+'T00:00' && e.end>s+'T00:00');
 const canListen=(r)=>!!r.text?.trim()&&!r.cancelled&&!r.timeout&&!r.uncertain;
 const expired=(proposal,revision)=>!!proposal&&proposal.request.revision!==revision;
 const ratio=(width,size)=>Math.max(305,Math.min(width-480,size));
 return {day,local,plus,monday,format,short,hour,timeSpan,duration,onDay,canListen,ratio,expired};
})();
if(typeof module!=='undefined')module.exports=PlanningDates;
if(typeof window!=='undefined')window.Planning=(()=>{
 const {day,plus,monday,format,short,hour,timeSpan,duration,onDay,canListen,ratio,expired}=PlanningDates;
 Object.assign(glyphs,{
   calendar:'M5 5h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V7q0-2 2-2M3 10h18M8 3v4m8-4v4M7 14h2m4 0h3m-9 3h2',
   bell:'M5 10c0-9 14-9 14 0 0 4 2 6 2 7H3c0-1 2-3 2-7M10 20q2 3 4 0M12 2v1',
   history:'M3 5v5h5m-5 0a9 9 0 1 1 1 7M12 7v5l3 2',
   mic:'M9 5a3 3 0 0 1 6 0v7a3 3 0 1 1-6 0ZM5 11a7 7 0 0 0 14 0M12 18v4M9 22h6',
   speaker:'M3 9h4l5-4v14l-5-4H3ZM16 8q4 4 0 8m3-11q7 7 0 14'
 });
 const id=k=>document.getElementById('pl'+k);
 const active=()=>!$('#planner').hidden;
 const ctx={day:day(new Date()),view:'day',events:[],tasks:[],settings:{},revision:0,session:null,rpc,save,reload,stopVoice:()=>{if(recording||reading)stopVoice()}};
 let busy=false,version=0,seq=0,voice=0,recording=false,reading=false,draftTimer,alarm=null,modelWarning='',alertList=[],opening=false,provisional=false;
 let asking=false,stopping=false;
 const pending=new Map(),compact=matchMedia('(max-width:880px)');
 function rpc(op,payload={}){
   const key='pl-'+(++seq);
   return new Promise((resolve,reject)=>{
     pending.set(key,{resolve,reject});
     send('planning',{...payload,op,rpc:key});
   })
 }
 function error(e){
   const text=e?.message||String(e);
   if(id('Dialog').open){
     const box=peek();box.querySelector('.pl-error')?.remove();
     const warning=el('p','pl-error',text);warning.setAttribute('role','alert');box.append(warning);warning.scrollIntoView({block:'nearest'});
   }else toast(text)
 }
 function safe(f){return (...args)=>Promise.resolve().then(()=>f(...args)).catch(error)}
 function action(name,fn){id(name).onclick=safe(fn)}
 function btn(text,fn,cls='',symbol=null){return button(symbol,text,safe(fn),cls,true)}
 const note=text=>el('div','pl-note',text);
 const offDays={fixed:'Rendez-vous',work:'Travail',rest:'Repos',habit:'Habitude',flex:'Activité',task:'Projet'};
 function alertEvent(event){
   if(event.type==='planning'){
     const p=pending.get(event.rpc);if(!p)return;
     pending.delete(event.rpc);
     if(event.error)p.reject(new Error(event.error));else p.resolve(event.data);
   }else if(event.type==='planningStatus'&&asking&&!stopping){
     id('Status').textContent=event.message
   }else if(event.type==='planningTick'){
     if(event.dismiss?.length){
       alertList=alertList.filter(a=>!event.dismiss.includes(a.id));
       if(alarm&&event.dismiss.includes(alarm.id))clearReply()
     }
     if(event.warning!==modelWarning){modelWarning=event.warning||'';if(active()&&modelWarning)toast(modelWarning)}
     for(const a of event.alerts||[]){
       if(!a.nativeShown&&!alertList.some(item=>item.id===a.id))alertList.push(a)
     }
     updateAlerts();
     if(event.openId)safe(async()=>{
       // Je laisse l'utilisateur terminer la fiche ou la proposition déjà ouverte.
       const modal=document.querySelector('dialog[open]');
       if(modal){
         modal.addEventListener('close',safe(async()=>{if(!active())await open();await inbox(event.openId)}),{once:true});
         if(active())await bell();
         return
       }
       if(!active())await open();await inbox(event.openId)
     })();
     else if(active())safe(bell)();
   }
 }
 function pane(open){
   const planner=$('#planner');
   planner.classList.toggle('pl-converse',open);planner.classList.toggle('pl-fold',!open);
   id('Toggle').setAttribute('aria-expanded',String(open));
   id('Toggle').replaceChildren(icon(open&&compact.matches?'calendar':'chat'),
      el('span','',open&&compact.matches?'Agenda':'Conversation'));
   placeAlerts()
 }
 function placeAlerts(){
   // Dans le volet de conversation, je réserve un emplacement à la bulle.
   // Une alerte flottante cacherait les commandes de date sur les petits écrans.
   const shelf=id('Alerts');
   if(active()&&$('#planner').classList.contains('pl-converse')){
     if(shelf.nextElementSibling!==id('Messages'))id('Messages').before(shelf)
   }else if(shelf.parentElement!==document.body)id('Dialog').before(shelf)
 }
 function finalize(){
   if(!active())return;
   if(asking&&!stopping)cancelAsk().catch(error);
   saveDraft();stopVoice();clearReply()
 }
 function close(){
   finalize();$('#planner').hidden=true;$('#app').inert=false;hideMenu();
   id('Dialog').close();placeAlerts();updateAlerts();$('#input').focus()
 }
 async function open(){
   if(opening||active())return;
   opening=true;
   try{
     hideMenu();storeDraft();
     const session=await rpc('open');
     $('#app').inert=true;$('#planner').hidden=false;
     ctx.day=session.today;ctx.view='day';ctx.settings=session.settings;
     pane(!compact.matches);changeThread(session);updateAlerts();
     await Promise.all([reload(),bell()]);
     id('Today').focus();
     if(ctx.revision===0&&session.first){
       const box=dialog('Ton agenda sur ce PC');
       box.append(note('Commence par un rendez-vous ou indique tes jours disponibles, tes horaires et tes rappels. Tu pourras tout modifier en parlant à Issou.'),
         el('p','','Les notifications Windows peuvent relayer tes rappels après fermeture sur une installation compatible.'));
       const choices=el('div','pl-options');
       choices.append(btn('Garder l’agenda vide',()=>id('Dialog').close(),'pl-border'),btn('Régler mes horaires',()=>{id('Dialog').close();PlanningForms.settings(ctx)},'pl-gold'));
       box.append(choices)
     }
   }catch(e){error(e)}finally{opening=false}
 }
 function peek(){
   const dlg=id('Dialog');
   return dlg.querySelector(':scope > div')
 }
 function dialog(title){
   ctx.stopVoice();
   const dlg=id('Dialog');dlg.querySelector('h2').textContent=title;
   const content=peek();content.replaceChildren();
   if(!dlg.open)dlg.showModal();
   return content
 }
 async function bell(){
   const {alerts,warning}=await rpc('inbox');
   const count=alerts.filter(a=>!a.read).length;
   id('Bell').querySelector('span').textContent=count?String(count):'';
   if(warning&&warning!==modelWarning){modelWarning=warning;toast(warning)}
 }
 async function reload(){
   const v=++version,first=ctx.view==='day'?ctx.day:monday(ctx.day),last=ctx.view==='day'?first:plus(first,6);
   const data=await rpc('list',{from:first,to:last});
   if(v!==version)return;
   Object.assign(ctx,data);drawAgenda();checkProposal()
 }
 async function save(changes,revision=ctx.revision){
   const requestId=crypto.randomUUID();
   const receipt=await rpc('apply',{changes,revision,requestId});
   const moved=changes[0]?.event?.start?.slice(0,10);
   if(moved&&(moved<ctx.from||moved>ctx.to))await go(moved);
   else await reload();
   toast(receipt.summary);return receipt
 }
 async function go(target,view=ctx.view){
   if(!target||target<'0002-01-01'||target>'9997-12-31'){
     id('Date').value=ctx.day;throw new Error('Choisis une date valide.')
   }
   ctx.day=target;ctx.view=view;id('Body').scrollTop=0;await reload()
 }
 function eventCard(e,dense=false){
   const card=btn(e.title,()=>PlanningForms.event(ctx,e),'pl-event'+(dense?' pl-dense':''));
   card.dataset.kind=e.kind;
   card.replaceChildren(el('time','',timeSpan(e)),el('strong','',e.title));
   const parts=[e.location,e.locked?'Fixe':'',e.repeat!=='none'?'Récurrent':''].filter(Boolean);
   if(!dense)parts.unshift(offDays[e.kind]);
   if(parts.length)card.append(el('small','',parts.join(' · ')));
   if(e.reminders?.length)card.append(icon('bell'));
   card.setAttribute('aria-label',e.title+' · '+timeSpan(e));
   return card
 }
 function taskCard(t){
   const row=btn(t.title,()=>PlanningForms.task(ctx,t),'pl-task');
   row.dataset.done=t.done;
   row.replaceChildren(el('span','pl-priority',t.done?'Terminé':['','Basse','Normale','Haute'][t.priority]),
      el('strong','',t.title),el('small','',[t.project,t.due?'Échéance '+short(t.due):'',duration(t.minutes)+' prévues',duration(t.reservedMinutes)+' réservées',duration(t.completedMinutes)+' réalisées'].filter(Boolean).join(' · ')));
   if(!t.done)row.append(el('span','pl-left',t.remainingMinutes?duration(t.remainingMinutes)+' à placer':'Planifiée'));
   return row
 }
 function empty(where,title,subtitle,buttonText,fn){
   const box=el('div','pl-empty');
   box.append(icon('calendar'),el('h2','',title),note(subtitle),btn(buttonText,fn,'pl-border','plus'));
   where.append(box)
 }
 function drawAgenda(){
   const box=id('Body'),scrolled=box.scrollTop;box.replaceChildren();box.dataset.view=ctx.view;
   const today=day(new Date());
   id('Date').value=ctx.day;
   $$('#plViews button').forEach(button=>button.setAttribute('aria-pressed',String(button.dataset.view===ctx.view)));
   const left=ctx.tasks.filter(t=>!t.done&&t.remainingMinutes>0);
   id('Info').textContent=left.length?left.length+' à placer · '+duration(left.reduce((n,t)=>n+t.remainingMinutes,0)):'Aucune tâche en attente';
   id('Add').querySelector('span').textContent=ctx.view==='tasks'?'Nouvelle tâche':'Ajouter';
   if(ctx.view==='tasks'){
     id('Title').textContent='Mes tâches';
     id('Caption').textContent='Par priorité et échéance';
     if(!ctx.tasks.length)empty(box,'Quel projet veux-tu avancer ?','Indique la durée et l’échéance. Issou cherchera les créneaux libres.','Ajouter une tâche',()=>PlanningForms.task(ctx));
     for(const t of ctx.tasks)box.append(taskCard(t))
   }else if(ctx.view==='week'){
     id('Title').textContent=short(ctx.from)+' – '+short(ctx.to);
     id('Caption').textContent='Semaine · '+ctx.events.length+' élément'+(ctx.events.length!==1?'s':'');
     for(let i=0;i<7;i++){
       const date=plus(ctx.from,i),col=el('section','pl-column');
       const heading=btn(format(date,{weekday:'short',day:'numeric'}),()=>go(date,'day'),'pl-weekday');
       if(date===today)heading.classList.add('pl-current');
       col.append(heading);
       for(const entry of onDay(ctx.events,date))col.append(eventCard(entry,true));
       const plusButton=button('plus','Ajouter le '+short(date),()=>PlanningForms.event({...ctx,day:date}),'pl-week-add');
       col.append(plusButton);box.append(col)
     }
   }else{
     id('Title').textContent=format(ctx.day,{weekday:'long',day:'numeric',month:'long'});
     const mins=ctx.free.reduce((sum,t)=>t.minutes+sum,0);
     id('Caption').textContent=(ctx.day===today?'Aujourd’hui · ':'')+duration(mins)+' disponibles selon tes horaires';
     if(!ctx.events.length)empty(box,mins?'La journée est libre':'Aucun événement','Ajoute un rendez-vous ou demande à Issou de préparer ton planning.','Créer un rendez-vous',()=>PlanningForms.event(ctx));
     const timeline=ctx.events.map(event=>({start:event.start,event}));
     if(ctx.events.length)for(const slot of ctx.free)timeline.push({start:slot.start,slot});
     for(const {event,slot} of timeline.sort((a,b)=>a.start.localeCompare(b.start))){
       if(event)box.append(eventCard(event));
       else box.append(btn(timeSpan(slot)+' · '+duration(slot.minutes)+' libres',()=>PlanningForms.event(ctx,{title:'',kind:'flex',start:slot.start,end:slot.end,repeat:'none',reminders:ctx.settings.defaultReminders}),'pl-slot','plus'))
     }
   }
   if(ctx.warnings?.length)box.append(note(ctx.warnings.join(' ')));
   box.scrollTop=scrolled;
 }
 function detail(v){
   if(!v)return '—';
   if(v.settings){
     const p=v.settings,yn=flag=>flag?'oui':'non';
     const weekdays=['','lun.','mar.','mer.','jeu.','ven.','sam.','dim.'];
     return [p.days.map(d=>weekdays[d]).join(' ')+' · '+p.dayStart+' – '+p.dayEnd,
       'Matin '+(p.morning||'désactivé')+' · soir '+(p.evening||'désactivé'),
       'Tranquillité '+(p.quiet?p.quietStart+' – '+p.quietEnd:'désactivée'),
       'Son '+yn(p.sound)+' · volume '+p.volume+' % · lecture '+yn(p.readAloud)+' · débit '+p.speechRate,
       'Notifications Windows '+yn(p.windows)+' · privées '+yn(p.private)+' · relais '+yn(p.fallback),
       'Rappels par défaut · '+(p.defaultReminders.map(r=>reminderText(r)).join(', ')||'aucun')].join('\n')
   }
   const timing=v.start?short(v.start.slice(0,10))+' · '+timeSpan(v):duration(v.minutes);
   return [v.title,timing,v.location,v.repeat&&v.repeat!=='none'?({weekly:'Chaque semaine',weekdays:'Lundi au vendredi',monthly:'Chaque mois',daily:'Chaque jour'})[v.repeat]+(v.until?' jusqu’au '+v.until:''):'',
    v.kind?offDays[v.kind]:'',v.locked?'Protégé':'',v.notes,v.due?'Échéance '+v.due:'',v.project,v.done?'Terminée':'',
    v.priority?'Priorité '+['','basse','normale','haute'][v.priority]:'',v.minBlock?'Blocs de '+duration(v.minBlock):'',v.completedMinutes?duration(v.completedMinutes)+' réalisées':'',
    ...(v.reminders||[]).map(reminderText)].filter(Boolean).join(' · ')
 }
 function reminderText(r){return ({bubble:'Bulle',windows:'Notification',alarm:'Alarme'})[r.type]+(r.time?' la veille à '+r.time:r.minutes?' −'+duration(r.minutes):' au début')}
 function preview(box,p){
   for(const c of p.changes||[]){
     const row=el('div','pl-change');
     if(c.before)row.append(el('del','',detail(c.before)));
     if(c.after)row.append(el('strong','',detail(c.after)));
     box.append(row)
   }
   for(const r of p.remaining||[])box.append(note([r.title,duration(r.minutes)+' à placer',r.reason].filter(Boolean).join(' · ')));
   for(const text of p.skipped||[])box.append(note('Conservé · '+text));
 }
 async function propose(cmd,title){
   const undo=cmd.op==='undo';
   const request={...cmd,revision:ctx.revision,requestId:crypto.randomUUID()};
   const p=await rpc(undo?'undo':'preview',{...request,preview:true});
   const box=dialog(title);box.append(note(p.summary));preview(box,p);
   const controls=el('footer','actions');
   controls.append(btn('Refuser',()=>id('Dialog').close(),'secondary'));
   if(p.changes.length)controls.append(btn(p.skipped?.length?'Rétablir le reste':'Appliquer',async()=>{
     const r=await rpc(undo?'undo':'apply',{...request,op:undo?'undo':'apply',partial:!!p.skipped?.length});
     id('Dialog').close();await reload();toast(r.summary)
   },'primary'));
   box.append(controls)
 }
 async function organize(){
   const from=monday(ctx.day),to=plus(from,6);
   await propose({changes:[{action:'plan',from,to,reorganize:true}]},'Proposition · '+short(from)+' – '+short(to))
 }
 async function history(){
   const r=await rpc('history');
   const box=dialog('Historique du planning');
   if(!r.history.length)box.append(note('Aucune modification enregistrée.'));
   for(const row of r.history){
     const item=el('div','pl-history');
     item.append(note(row.at.replace('T',' · ')),el('p','',row.summary));
     if(row.undone)item.append(note('Déjà annulée'));
     else item.append(btn('Annuler cette modification',()=>propose({op:'undo',id:row.id},'Vérifier le retour en arrière'),'pl-border','history'));
     box.append(item)
   }
 }
 function find(){
   const box=dialog('Rechercher dans le planning'),field=el('input'),hits=el('div','pl-list');
   field.type='search';field.placeholder='Titre, lieu, notes ou projet';field.setAttribute('aria-label',field.placeholder);
   const search=safe(async()=>{
     const query=field.value.trim();if(!query)return;
     const r=await rpc('list',{query});if(query!==field.value.trim())return;
     hits.replaceChildren(note(r.events.length+' événement(s) et '+r.tasks.length+' tâche(s) · '+r.from+' → '+r.to));
     for(const e of r.events.slice(0,200))hits.append(btn(detail(e),async()=>{id('Dialog').close();pane(false);await go(e.start.slice(0,10),'day')},'pl-hit'));
     for(const t of r.tasks.slice(0,100))hits.append(btn(detail(t),()=>{id('Dialog').close();PlanningForms.task(ctx,t)},'pl-hit'));
     if(r.events.length>200||r.tasks.length>100)hits.append(note('Résultats partiels. Précise le titre ou la période.'))
   });
   field.oninput=()=>hits.replaceChildren();
   field.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)search()};
   box.append(field,btn('Chercher',search,'primary','search'),hits);field.focus()
 }
 function saveDraft(){
   clearTimeout(draftTimer);
   if(ctx.session&&!provisional)rpc('draft',{thread:ctx.session.thread,text:id('Input').value}).catch(error)
 }
 function checkProposal(){
   const card=$('#plMessages .pl-confirm');
   if(!card)return;
   const stale=expired(ctx.session.pending,ctx.revision);
   card.hidden=!!alarm;
   card.querySelector('.pl-stale').hidden=!stale;
   card.querySelector('.pl-gold').disabled=busy||stale;
 }
 function changeThread(session){
   ctx.session=session;provisional=false;
   id('Threads').replaceChildren(...session.threads.map(t=>new Option(t.title,t.id,false,t.id===session.thread)));
   id('Input').value=session.draft||'';showMessages()
 }
 function showMessages(){
   const box=id('Messages'),session=ctx.session;box.replaceChildren();
   if(!session.turns.length){
     const welcome=el('div','pl-welcome');
     welcome.append(el('div','pl-orb'),el('h2','','On organise ta journée ?'),note('Je consulte ton agenda sur ce PC. Tu peux aussi me parler au micro.'));
     for(const text of ['J’ai quoi demain ?','Quand suis-je libre cette semaine ?','Organise ma semaine prochaine.']){
       welcome.append(btn(text,()=>{ctx.stopVoice();if(id('Input').value.trim())throw new Error('Ton brouillon est conservé. Vide le champ pour utiliser cet exemple.');provisional=false;id('Input').value=text;id('Input').focus();saveDraft()},'pl-border'))
     }
     box.append(welcome)
   }
   for(const turn of session.turns){
     const me=el('div','pl-me',turn.input),reply=el('div','pl-answer');
     reply.append(el('b','','Issou.AI'),button('speaker','Écouter cette réponse',safe(()=>readOnce(turn.answer)),'icon-btn'),el('p','',turn.answer));
     box.append(me,reply)
   }
   const p=session.pending;
   if(p){
     const card=el('div','pl-confirm'),controls=el('div','pl-options');
     const more=el('details');more.append(el('summary','','Voir chaque changement'));preview(more,p.preview);
     controls.append(btn('Appliquer',()=>decision(true),'pl-gold'),btn('Ajuster',()=>id('Input').focus(),'pl-border'),btn('Refuser',()=>decision(false),'pl-border'));
     const warning=note('L’agenda a changé. Demande une nouvelle proposition avant de confirmer.');
     warning.classList.add('pl-stale');warning.hidden=true;
     card.append(warning,more,controls);box.append(card);checkProposal()
   }
   box.scrollTop=box.scrollHeight
 }
 function lock(value){
   busy=value;
   for(const key of ['New','Drop','Threads'])id(key).disabled=value;
   id('Send').replaceChildren(icon(value?'stop':'send'));
   id('Send').setAttribute('aria-label',value?'Arrêter la demande':'Envoyer');
   for(const b of $$('#plMessages .pl-confirm button'))b.disabled=value;
   checkProposal();
   id('Status').textContent=value?'Issou consulte ton planning…':'Sur ce PC';
 }
 async function decision(confirm){
   if(busy||alarm||!ctx.session.pending||confirm&&expired(ctx.session.pending,ctx.revision))return;
   stopVoice();saveDraft();lock(true);id('Input').readOnly=true;
   try{
     const s=await rpc(confirm?'confirm':'refuse',{thread:ctx.session.thread,proposal:ctx.session.pending.id});
     changeThread(s);await reload()
   }finally{lock(false);id('Input').readOnly=false}
 }
 async function cancelAsk(){
   if(!asking||stopping)return;
   stopping=true;id('Status').textContent='Arrêt en cours…';
   try{await rpc('cancelAsk')}
   catch(e){stopping=false;throw e}
 }
 function clearFailure(){id('Messages').querySelector('.pl-failure')?.remove()}
 function showFailure(reason,session,text,alertId){
   // L'erreur reste lisible dans le fil. Je ne l'ajoute ni aux échanges
   // enregistrés ni au contexte envoyé au modèle.
   const box=id('Messages'),card=el('div','pl-failure');
   const title=stopping?'Demande interrompue':'Réponse indisponible';
   const message=el('p','',stopping?'Ton message est conservé.':reason.message||String(reason));
   message.setAttribute('role','alert');
   const retry=btn('Réessayer',()=>{
     if(!active()||busy||!card.isConnected||ctx.session!==session||
       id('Input').value.trim()!==text||alarm?.id!==alertId)return;
     ctx.stopVoice();return submit()
   },'pl-border','retry');
   const head=el('div','pl-options');
   head.append(el('strong','',title));
   if(alarm?.id===alertId)head.append(retry);
   card.append(head,message);box.append(card);
   card.scrollIntoView({block:'start'})
 }
 async function submit(){
   const text=id('Input').value.trim(),session=ctx.session,alertId=alarm?.id;
   if(!active()||!text||busy||!session)return;
   clearFailure();provisional=false;saveDraft();lock(true);id('Input').readOnly=true;
   try{
     // Après une réponse valide, une erreur d'affichage de l'agenda ne doit
     // jamais encourager à rejouer une modification déjà effectuée.
     let res;
     asking=true;stopping=false;
     try{
       res=await rpc('ask',{text,thread:session.thread,token:session.token||'',proposal:session.pending?.id,alertId})
     }catch(e){
       if(active()&&ctx.session===session)showFailure(e,session,text,alertId);
       return
     }finally{asking=false;stopping=false}
     if(!active()||ctx.session!==session)return;
     if(!res.draft||res.draft.trim()===text)res.draft='';
     const answer=res.turns.at(-1)?.answer||'';
     changeThread(res);clearReply();
     if(res.day&&res.day>='0002-01-01'&&res.day<='9997-12-31')await go(res.day,res.to&&res.to!==res.day?'week':'day');
     else await reload();
     return answer;
   }finally{lock(false);id('Input').readOnly=false}
 }
 function stopVoice(){
   voice++;recording=false;reading=false;
   id('Mic').setAttribute('aria-pressed','false');
   id('Mic').replaceChildren(icon('mic'));id('Mic').title='Démarrer une conversation vocale';
   if(!busy)id('Status').textContent='Sur ce PC';
   rpc('voiceStop').catch(error)
 }
 function speak(text){return rpc('speak',{text:text.slice(0,2300),volume:ctx.settings.volume,rate:ctx.settings.speechRate||0})}
 async function readOnce(text){
   if(reading||recording){stopVoice();return}
   const mine=++voice;reading=true;id('Status').textContent='Lecture · cliquer pour arrêter';
   try{await speak(text)}finally{if(voice===mine)stopVoice()}
 }
 async function microphone(){
   if(recording||reading){stopVoice();return}
   if(busy||!ctx.session)return;
   if(id('Input').value.trim())throw new Error('Envoie ou efface ton brouillon avant de parler.');
   const mine=++voice;
   recording=true;
   id('Mic').replaceChildren(icon('stop'));id('Mic').setAttribute('aria-pressed','true');id('Mic').title='Arrêter le micro';
   try{
     while(voice===mine&&active()){
       id('Status').textContent='Écoute… Clique pour arrêter';
       const r=await rpc('listen');
       if(voice!==mine||r.cancelled||r.timeout)return;
       if(id('Input').value.trim()){toast('Dictée interrompue pour garder ton brouillon.');return}
       id('Status').textContent='Transcription…';provisional=true;id('Input').value=r.text||'';
       if(!canListen(r)||r.text.length>3500){toast('Relis la transcription avant de l’envoyer.');return}
       const answer=await submit();
       if(!answer||voice!==mine||!active())return;
       if(ctx.settings.readAloud!==false){id('Status').textContent='Réponse orale…';await speak(answer)}
     }
   }finally{if(mine===voice)stopVoice()}
 }
 function clearReply(){if(alarm)clearFailure();alarm=null;id('Reply').hidden=true;checkProposal()}
 function foldAlerts(){alertList=[];updateAlerts()}
 function updateAlerts(){
   const shelf=id('Alerts');shelf.replaceChildren();
   // Un seul rappel au premier plan. La cloche garde tous les reçus, même repliés.
   for(const a of alertList.slice(0,1)){
     const node=el('div','pl-alert');
     const discreet=!active();
     const top=el('div','pl-alert-top');
     top.append(el('strong','',discreet?'Rappel · Issou.AI':a.title));
     if(alertList.length>1)top.append(el('small','','+'+(alertList.length-1)));
     top.append(button('close','Replier les rappels dans le centre de notifications',foldAlerts));
     node.append(top,note(discreet?'Un rappel est disponible dans ton planning.':a.message));
     const buttons=el('div','pl-options');
     buttons.append(btn('Voir',async()=>{if(!active())await open();await inbox(a.id)},'pl-border'),
         btn('+ 10 min',()=>ack(a,10),'pl-border'),btn(a.type==='alarm'?'Arrêter':'Compris',()=>ack(a),'pl-gold'));
     if(a.type==='bubble')buttons.append(btn('Répondre à Issou',async()=>{
       if(!active())await open();
       replyTo(a)
     },'pl-border','chat'));
     node.append(buttons);shelf.append(node)
   }
 }
 async function ack(a,minutes=0){
   const data=await rpc(minutes?'snooze':'ack',{id:a.id,minutes});
   alertList=alertList.filter(v=>v.id!==a.id);updateAlerts();
   if(alarm?.id===a.id)clearReply();
   if(id('Dialog').open)await inbox();
   if(data.snoozedUntil)toast('Rappel reporté · '+data.snoozedUntil.replace('T',' à '));
   await bell()
 }
 function replyTo(a){
   if(busy)throw new Error('Attends la réponse en cours avant de répondre au rappel.');
   ctx.stopVoice();clearFailure();foldAlerts();pane(true);alarm=a;checkProposal();
   id('Reply').hidden=false;id('Reply').replaceChildren(el('span','',a.title),button('close','Ne plus répondre',clearReply));
   id('Input').focus()
 }
 async function inbox(selected){
   const data=await rpc('inbox'),box=dialog('Centre de notifications');
   foldAlerts();
   if(data.warning)box.append(note(data.warning));
   if(!data.alerts.length)box.append(note('Aucun rappel reçu. Les prochains rappels se règlent directement sur chaque fiche.'));
   for(const a of data.alerts){
     const row=el('section','pl-history');
     row.append(note(a.at.replace('T',' · ')+(a.read?' · Lu':'')),el('strong','',a.title),el('p','',a.message));
     const actions=el('div','pl-options');
     if(a.eventId)actions.append(btn('Voir',async()=>{id('Dialog').close();pane(false);await go(a.start?.slice(0,10)||a.occurrence||a.at.slice(0,10),'day')},'pl-border'));
     if(!a.read)actions.append(btn('Compris',()=>ack(a),'pl-border'));
     actions.append(btn('Reporter',()=>{
       const duration=el('input');duration.type='number';duration.min='1';duration.max='1440';duration.value='10';duration.required=true;duration.setAttribute('aria-label','Durée en minutes');
       actions.replaceChildren(duration,btn('Reporter en minutes',()=>{if(duration.reportValidity())return ack(a,Number(duration.value))},'pl-gold'))
     },'pl-border'),btn('Répondre',()=>{
       id('Dialog').close();replyTo(a)
     },'pl-border'));
     row.append(actions);box.append(row);
     if(a.id===selected){row.classList.add('pl-current');requestAnimationFrame(()=>row.scrollIntoView({block:'center'}))}
   }
 }
 async function thread(op,key){
   if(busy)return;
   stopVoice();saveDraft();clearReply();changeThread(await rpc(op,{thread:key||''}));
 }
 function init(){
   $('#planOpen').onclick=safe(open);
   id('Dialog').querySelector('header button').onclick=()=>id('Dialog').close();
   action('Back',close);action('History',history);action('Find',find);action('Bell',()=>inbox());
   action('Settings',()=>PlanningForms.settings(ctx));
   action('Toggle',()=>pane(id('Toggle').getAttribute('aria-expanded')!=='true'));
   action('Today',()=>go(day(new Date()),'day'));
   for(const [name,n] of [['Prev',-1],['Next',1]])action(name,()=>go(plus(ctx.day,n*(ctx.view==='day'?1:7))));
   id('Date').onchange=safe(()=>go(id('Date').value));
   for(const b of $$('#plViews button'))b.onclick=safe(()=>go(ctx.day,b.dataset.view));
   action('Plan',organize);action('Add',()=>ctx.view==='tasks'?PlanningForms.task(ctx):PlanningForms.event(ctx));
   action('Send',async e=>{if(e.detail>1)return;ctx.stopVoice();if(busy)return cancelAsk();await submit()});
   action('Mic',microphone);action('New',()=>thread('newThread'));
   id('Threads').onchange=safe(()=>thread('session',id('Threads').value));
   action('Drop',()=>{
     const box=dialog('Supprimer cet échange ?');
     box.append(note('Les rendez-vous, les tâches et les rappels seront conservés.'),btn('Supprimer l’échange',async()=>{id('Dialog').close();await thread('deleteThread',ctx.session.thread)},'secondary'))
   });
   id('Input').onkeydown=e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();if(!busy&&!e.repeat)id('Send').click()}};
   id('Input').oninput=()=>{clearFailure();provisional=false;clearTimeout(draftTimer);draftTimer=setTimeout(saveDraft,200);if(recording||reading)stopVoice()};
   const split=id('Divider');
   function resize(size){
     const v=ratio(innerWidth,size);
     $('#planner').style.setProperty('--pl-size',v+'px');split.setAttribute('aria-valuenow',String(v));
   }
   split.onpointerdown=e=>split.setPointerCapture(e.pointerId);
   split.onpointermove=e=>{if(split.hasPointerCapture(e.pointerId))resize(innerWidth-e.clientX)};
   split.onkeydown=e=>{if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();resize($('.pl-side').offsetWidth+(e.key==='ArrowRight'?-24:24))}};
   compact.addEventListener('change',()=>pane(!compact.matches));
   addEventListener('keydown',e=>{
     if(!active()||document.querySelector('dialog[open]'))return;
     if(e.key==='Escape'){if(recording||reading)stopVoice();else close()}
     if(e.ctrlKey&&e.key==='k'){e.preventDefault();find()}
   });
   addEventListener('issou',e=>alertEvent(e.detail));
   addEventListener('beforeunload',finalize);
   document.addEventListener('visibilitychange',()=>{if(document.hidden&&(recording||reading))stopVoice()});
 }
 return {init,rpc,active,open,close,reload,finalize}
})();
