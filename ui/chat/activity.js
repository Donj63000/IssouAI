'use strict';
// L'horloge de Rust fait foi. Entre deux événements, j'anime les compteurs
// avec un temps monotone, sans calculer une « réflexion » à partir du silence.
const Activity=(()=>{
 function dispatch(mode,thinking,connection){
   return !connection&&(mode==='work'||mode==='dev')?thinking===true:null
 }
 function route(turn){
   if(typeof turn.multi_agent!=='boolean'||(turn.mode!=='work'&&turn.mode!=='dev'))return '';
   return turn.multi_agent?'Multi-agents':'Direct'
 }
 function actor(turn,item){
   if(turn.multi_agent===false){
     if(item.phase==='search')return 'Recherche web';
     if(item.phase==='waiting')return 'Autorisation';
     if(item.phase==='export')return 'Export';
     if(item.phase!=='testing')return 'Issou.AI'
   }
   return item.role||phases[item.phase]||'Issou.AI'
 }
 // Dans le fil, le nom d’Issou figure déjà dans l’en-tête. Je conserve
 // toutes les tentatives dans le détail, y compris le premier passage.
 function headline(turn,item,stopping){
   const role=actor(turn,item);
   return {
     role:stopping?'Arrêt en cours':role==='Issou.AI'?'':role,
     retry:!stopping&&item.attempt>1?'Essai '+item.attempt:''
   }
 }
 function pausedWindow(mode,hidden,focused){
   // Seuls les deux bancs graphiques visibles peuvent mesurer sans le focus.
   return hidden||(!focused&&mode!=='benchmark'&&mode!=='scene')
 }
 const states={
   cancelled:'Arrêtée',interrupted:'Interrompue',partial:'Résultat partiel',
   done:'Terminée',error:'Échec',running:'En cours',waiting:'Ton accord est attendu'
 };
 const phases={
   loading:'Préparation',model:'Génération',thinking:'Réflexion',testing:'Tests',
   correction:'Correction',search:'Recherche',export:'Export',waiting:'En attente',work:'Travail'
 };
 // Le choix est commun à l’accueil, aux transitions et à l’avatar.
 function motionMode(prefs){
   return prefs.reduceMotion?'off':prefs.followSystemMotion?'auto':'on'
 }
 function setMotion(prefs,value){
   prefs.reduceMotion=value==='off';
   prefs.followSystemMotion=value==='auto'
 }
 function animated(prefs,system){
   const value=motionMode(prefs);
   return value==='on'||(value==='auto'&&!system)
 }
 function offerMotion(prefs,system){
   return system&&motionMode(prefs)==='auto'
 }
 const clock=ms=>{
   const s=Math.floor(Math.max(0,ms)/1000);
   const two=n=>String(n).padStart(2,'0');
   return (s>=3600?two(Math.floor(s/3600))+':':'')+two(Math.floor(s/60)%60)+':'+two(s%60)
 };
 function clocks(current,final){
   // À la fin, deux mesures différentes peuvent tomber dans la même seconde.
   // Je n’ajoute alors que la précision nécessaire pour les distinguer.
   const {active,thinking,measured}=current;
   let digits=0;
   if(final&&measured&&active!==thinking){
     for(const unit of [1000,100,10]){
       if(Math.floor(active/unit)!==Math.floor(thinking/unit))break;
       digits++
     }
   }
   const format=ms=>final&&ms>0&&ms<1000?ms+' ms':
     clock(ms)+(digits?','+String(Math.floor(ms%1000)).padStart(3,'0').slice(0,digits):'');
   return [format(active),format(thinking)]
 }
 function anchor(evt,now=performance.now(),epoch=Date.now()){
   const delay=evt.at_ms>0?Math.max(0,epoch-evt.at_ms):0;
   return now-delay
 }
 function duration(evt,since,now,live){
   const elapsed=live&&evt.state==='running'&&evt.phase!=='waiting'?Math.max(0,now-since):0;
   return {active:(evt.active_ms||0)+elapsed,
           thinking:(evt.thinking_ms||0)+(evt.phase==='thinking'?elapsed:0),
           measured:evt.thinking_ms>0||evt.phase==='thinking'}
 }
 function receive(active,e){
   if(!active||active.stopping||active.id!==e.id||active.thread!==e.thread)return false;
   const last=e.activity?.at(-1);
   if(!Number.isSafeInteger(last?.seq)||last.seq<=(active.activity?.at(-1)?.seq??-1))return false;
   active.activity=e.activity;active.since=anchor(last);active.label=last.label;
   // Seul le moteur peut proposer le raccourci, jamais le journal enregistré.
   active.answerNow=e.canAnswerNow===true&&last.phase==='thinking'&&last.state==='running'?'ready':null;
   return true
 }
 function clockRow(){
   const row=el('span','run-times');
   const total=el('span','active-time'),reflection=el('span','think-time');
   for(const [cell,label] of [[total,'Travail'],[reflection,'Réflexion']]){
     cell.append(label+' ',el('time'));row.append(cell)
   }
   row.setAttribute('role','timer');row.setAttribute('aria-live','off');
   function set(current,final=false){
     row.hidden=!current;if(!current)return;
     const [work,thought]=clocks(current,final);
     if(total.lastChild.textContent!==work)total.lastChild.textContent=work;
     reflection.hidden=!current.measured;
     if(current.measured&&reflection.lastChild.textContent!==thought)reflection.lastChild.textContent=thought
   }
   return {row,set}
 }
 function cause(t){
   if(!t.info||t.mode!=='dev'||t.extra?.tested)return t.info;
   // Certains anciens tours contiennent encore le traceback dans les détails.
   const log=t.extra?.checks?.at(-1)?.text;
   const err=log?.split('\n').reverse().find(line=>/^\s*(?:\w*Error|[A-Za-z]*Exception|SystemExit):\s*\S/.test(line))?.trim();
   if(!err||t.info.includes(err))return t.info;
   return err.slice(0,350)+'\n'+t.info.split(/\s*Issou-tests\b/)[0].trim();
 }
 function showTimeline(container,events,live,t){
   // La position et le focus du panneau sont conservés à chaque transition.
   const history=el('ol','timeline');
   for(let i=0;i<events.length;i++){
     const item=events[i],next=events[i+1];
     const row=el('li','track-line');
     const label=el('span','track-label',item.label);
     const who=el('strong','track-name',actor(t,item));
     const info=el('span','track-meta');
     if(item.attempt>0)info.append('Essai '+item.attempt);
     let status=item.state==='running'&&next?'':states[item.state];
     if(next&&item.state==='waiting')status='Attente d’accord';
     if(!next&&!live&&item.state==='running')status=states.interrupted;
     if(status)info.append(el('span','',status));
     if(next&&item.state==='running')info.append(el('time','',clock(next.active_ms-item.active_ms)));
     row.dataset.state=next&&item.state==='running'?'past':item.state;
     if(live&&!next)row.setAttribute('aria-current','step');
     row.append(who,info,label);history.append(row)
   }
   const end=container.scrollHeight-container.scrollTop-container.clientHeight<30;
   container.replaceChildren(history);
   if(end)container.scrollTop=container.scrollHeight
 }
 function makePanel(bot,t,active){
   const live=Boolean(active);
   if(!live&&!t.activity?.length&&!t.steps?.length&&!t.extra?.checks?.length)return null;
   let stage,answer;
   const box=el('details','stepbox '+(live?'live':'archive'));
   box.dataset.mode=t.mode;
   const caption=el('summary','run-head');caption.tabIndex=0;
   const body=el('span','run-body');
   const role=el('strong','run-role'),attempt=el('span','run-attempt');
   const title=el('span','run-title'),action=el('span','run-action');
   title.append(role,attempt);
   const status=el('span','run-status');status.setAttribute('role','status');
   status.setAttribute('aria-atomic','true');status.append(title,action);
   const times=clockRow();
   body.append(status);
   const more=el('span','run-expand');
   const expand=el('span','',live?'Détails':'');
   more.append(expand,icon('down'));
   if(live){
     answer=button('bolt','Répondre maintenant',event=>{
       event.preventDefault();event.stopPropagation();
       if(current)answerNow(active)
     },'run-answer-now',true);
     answer.dataset.answerNow='';
     answer.title=t.mode==='chat'?'Écourter la réflexion et passer à la réponse.':
       'Écourter la réflexion et poursuivre la tâche avec ses vérifications.';
     // Si le titre est long, le chrono et son bouton passent ensemble à la ligne.
     const controls=el('span','run-controls');
     controls.append(times.row,answer);
     body.append(controls);
     // Je remplace l’avatar à sa place. L’image sert aussi de repli sans WebGL.
     const logo=bot.querySelector('.bot-head img');
     bot.classList.add('responding');
     stage=el('span','fusion');stage.setAttribute('aria-hidden','true');
     logo.replaceWith(stage);
     stage.append(logo,el('canvas'));
     more.title='Afficher ou masquer les étapes';
   }else body.append(times.row);
   const side=el('span','run-side');side.append(more);
   const startMotion=button('play','Animer',event=>{
     event.preventDefault();event.stopPropagation();
     if(!live||active.stopping||app.prefs.reduceMotion)return;
     setMotion(app.prefs,'on');savePrefs();updateSidebar();caption.focus({preventScroll:true})
   },'run-motion',true);
   startMotion.title='Activer les animations dans Issou.AI sans changer Windows';
   startMotion.setAttribute('aria-label',startMotion.title);
   if(live)side.append(startMotion);
   caption.append(body,side);
   const journal=el('div','run-history'),goals=el('div','run-goals'),trace=el('div','run-trace');
   const list=el('div','run-list');list.append(goals,journal,trace);
   box.append(caption,list);bot.append(box);
   box.open=!!active?.expanded;
   let follow=true,watchHeight;
   if(live){
     journal.onscroll=()=>{follow=journal.scrollHeight-journal.scrollTop-journal.clientHeight<30};
     watchHeight=new ResizeObserver(()=>{
       if(box.open&&follow)journal.scrollTop=journal.scrollHeight
     });
     watchHeight.observe(journal);
   }
   box.addEventListener('toggle',()=>{
     if(active)active.expanded=box.open;
     if(box.open){
       journal.scrollTop=journal.scrollHeight;
       if(journal.scrollHeight>journal.clientHeight)journal.tabIndex=0;
     }
     updateScroll()
   });
   let scene,timer,current,source;
   const since=()=>active?.since??0;
   function refresh(){
     clearTimeout(timer);
     if(!live||!current)return;
     const running=!active.stopping&&current.state==='running';
     const now=active.stoppedAt??performance.now(),time=duration(current,since(),now,true);
     times.set(time);
     if(!document.hidden&&running)timer=setTimeout(refresh,240);
   }
   function sync(){
     if(!live||!current)return;
     refresh();
     const animate=animated(app.prefs,reduced.matches);
     startMotion.hidden=active.stopping||!offerMotion(app.prefs,reduced.matches);
     const freeze=active.stopping||current.state!=='running'||current.phase==='waiting'||
       pausedWindow(window.diagnostic,document.hidden,document.hasFocus())||!!permission||modal.open;
     if(!scene&&animate){
       scene=Fusion.create(stage,t.mode,
         msg=>{if(window.diagnostic)active.sceneError=msg});
     }
     if(scene){
       const age=duration(current,since(),performance.now(),!active.stopping).active;
       scene.update({...current,role:actor(t,current)},age,animate,freeze||active.freezeScene)
     }
   }
   function update(){
     const events=active?.activity?.length?active.activity:t.activity||[];
     const last=events.at(-1);
     if(live){
       current=last||{role:'Issou.AI',label:active.label,state:'running',phase:'loading'};
       const line=headline(t,current,active.stopping);
       role.textContent=line.role;role.hidden=!line.role;
       title.hidden=!line.role&&!line.retry;
       const hideAnswer=active.stopping||active.answerNow!=='ready';
       if(hideAnswer&&document.activeElement===answer)caption.focus({preventScroll:true});
       answer.hidden=answer.disabled=hideAnswer;
       const requested=active.answerNow==='pending'||active.answerNow==='accepted';
       action.textContent=active.stopping?'Fermeture de la mission…':
          requested?(t.mode==='chat'?'Préparation de la réponse…':'Poursuite de la tâche…'):
          (current.phase==='loading'&&active.label)||current.label||active.label;
       attempt.hidden=!line.retry;
       attempt.textContent=line.retry;
       box.dataset.state=active.stopping?'cancelled':current.state;
       box.dataset.phase=current.phase;
       sync()
     }else{
       const label=t.mode==='dev'?'Développement':t.mode==='work'?'Mission':'Réponse';
       const count=events.length||t.steps?.length||0;
       box.dataset.state=t.status;
       role.textContent=states[t.status]||label;
       attempt.textContent=count?count+' étape'+(count>1?'s':''):'';
       action.hidden=true;
       times.set(last?duration(last,0,0,false):null,true);
       caption.prepend(icon(t.status==='done'?'check':t.status==='cancelled'?'stop':'notice'));
     }
     if(events.length&&source!==events){
       source=events;showTimeline(journal,events,live,t)
     }
     const extra=active?.extra||t.extra;
     goals.replaceChildren();
     extra?.goals?.forEach((goal,i)=>{
       const item=el('div','goal');
       item.append(icon(extra.done?.[i]?'check':'circle'),el('span','',goal));goals.append(item)
     });
     if(!events.length){
       const steps=el('ol');
       for(const step of active?.steps||t.steps||[])steps.append(el('li','',step));
       journal.replaceChildren(steps)
     }
   }
   function dispose(){
     clearTimeout(timer);watchHeight?.disconnect();scene?.release();scene=null;current=null;
   }
   update();
   return {update,sync,dispose,trace,box,get scene(){return scene}}
 }
 return {clock,clocks,duration,anchor,receive,cause,makePanel,motionMode,setMotion,animated,offerMotion,route,dispatch,actor,headline,pausedWindow,states,phases}
})();
