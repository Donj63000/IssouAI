'use strict';
// Parcours local réservé au profil de qualification. Aucune saisie ni donnée de l'utilisateur n'est utilisée.
if(window.diagnostic){
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const check=(ok,message)=>{if(!ok)throw new Error(message)};
 const event=(type,ms=20000)=>new Promise((resolve,reject)=>{
    const stop=setTimeout(()=>{window.removeEventListener('issou',listen);reject(new Error('Délai · '+type))},ms);
    function listen({detail:e}){
        if(e.type==='error'){clearTimeout(stop);removeEventListener('issou',listen);reject(new Error(e.message))}
        else if(e.type===type){clearTimeout(stop);removeEventListener('issou',listen);resolve(e)}
    }
    window.addEventListener('issou',listen)
 });
 const capture=async name=>{
   await pause(450);const action=event('captured');send('capture',{name});await action
 };
 const flags=[];
 async function checkProfiles(){
   const before=JSON.stringify(app.profiles);
   const choose=id=>document.querySelector('.prefs-tab[data-id="'+id+'"]').click();
   const store=async()=>{
     const ack=event('profilesSaved');
     $('.prefs-foot .primary').click();await ack;
   };
   choose('instructions');
   const field=$('.prefs-editor');
   check(field.value===app.profiles.general,'Consigne générale absente');
   field.value='Vérifier le profil et conserver les nuances.';field.dispatchEvent(new Event('input'));
   choose('tuning');choose('instructions');
   check($('.prefs-editor').value===field.value,'Brouillon perdu en changeant de page');
   await store();
   check(app.profiles.general===field.value,'Profil non transmis');
   await capture('instructions');
   $('.prefs-line .prefs-reset').click();await store();
   check(JSON.stringify(app.profiles)===before,'Restauration des consignes incomplète');
   choose('tuning');
   // Chaque retour à l'onglet reconstruit sa page et ses champs.
   const activeProfile=()=>$('.prefs-body > :not([hidden])');
   const tune=activeProfile().querySelector('details');tune.open=true;
   check([...tune.querySelectorAll('.prefs-value')].every(x=>x.validity.valid&&x.value.length<=6),'Valeurs de génération hors pas ou trop longues');
   const first=tune.querySelector('.prefs-value');first.value='0.7';first.dispatchEvent(new Event('input'));
   const key=app.prefs.model;
   const context=activeProfile().querySelector('select');
   check(context&&[0,4096,8192,16384,32768,65536,131072,262144].every(n=>[...context.options].some(o=>o.value===String(n))),'Paliers de contexte absents');
   context.value='262144';context.dispatchEvent(new Event('change'));
   await store();
   check(app.profiles[key].context===262144,'Le profil perd la grande fenêtre');
   choose('instructions');choose('tuning');
   check(activeProfile().querySelector('select').value==='262144','Contexte non relu');
   check(Math.abs(app.profiles[key].temperature-0.7)<0.001,'Réglage du modèle absent');
   await capture('performances');
   activeProfile().querySelector('.prefs-reset').click();await store();
   check(JSON.stringify(app.profiles)===before,'Restauration du modèle incomplète');
   flags.push('Consignes, brouillons, profil actif, paramètres et restauration')
 }
 const waitUntil=async(fn,label,max=6000)=>{
   for(let i=0;i<max;i+=75){if(fn())return;await pause(75)}throw new Error('Délai · '+label)
 };
 const fit=()=>{const r=$('#box').getBoundingClientRect();check(r.bottom<=innerHeight+1&&r.left>0&&r.right<=innerWidth+1,'Saisie en dehors de la fenêtre');check($('#go').getBoundingClientRect().right<=r.right+1,'Envoi débordant')};
 function openSourceList(turn){
   const trigger=$('#msg-'+turn.id+' .tools-reply button[aria-label="Sources ('+turn.sources.length+')"]');
   check(trigger&&!trigger.disabled,'Bouton général des sources absent');
   trigger.click();
   check(modal.open&&$$('#modal .refcard').length===turn.sources.length&&!$('#modal .ref-current'),'Liste de sources incomplète ou présélection erronée');
 }
 function closeSourceList(){
   $('#modal header button').click();
   check(!modal.open,'Panneau des sources resté ouvert')
 }
 async function checkSources(){
   // Les pages sont fictives. Je contrôle les boutons sans ouvrir de lien.
   const thread='abcdef1234567890abcdef16',id='abcdef0123456789abcdef17';
   const answer='Les archers gagnent 12 points [1]. La portée atteint 40 mètres [2].';
   const turn={thread,id,mode:'chat',model:'small',input:'Quels changements en version 3.25.0 ?',
     status:'done',answer,html:'<p>'+answer+'</p>',files:[],steps:[],activity:[],
     context_loaded:{requested:0,effective:32768,confirmed:true},
     sources:[
       {title:'Notes du correctif 3.25.0',url:'https://example.org/notes',read:true,excerpt:'Publié le 2024-07-26. Les archers gagnent 12 points.'},
       {title:'Guide de la version 3.25.0',url:'https://example.net/guide',read:false,excerpt:'Notes générales. […] La portée atteint 40 mètres.'}
     ]};
   onEvent({type:'history',thread,turns:[turn],draft:''});
   const refs=$$('#msg-'+id+' .rich button.ref');
   check(refs.length===2&&refs.every((b,i)=>b.tabIndex===0&&b.textContent==='['+(i+1)+']'),'Renvois intégrés absents ou inaccessibles');
   check($('#msg-'+id+' .turn-context')?.textContent.includes('Contexte automatique')&&!$('#msg-'+id+' .note'),'Contexte automatique non restitué');
   for(const [i,ref] of refs.entries()){
     ref.focus();check(document.activeElement===ref,'Renvoi inaccessible au clavier');
     ref.click();
     const cards=$$('#modal .refcard'),target=cards[i];
     check(modal.open&&cards.length===2&&target===$('#modal .ref-current'),'Mauvaise référence sélectionnée');
     check(cards[0].querySelector('.ref-read')&&cards[1].querySelector('.ref-only'),'Page lue et extrait confondus');
     check(target.querySelector('strong').textContent===turn.sources[i].title&&target.querySelector('button').title===turn.sources[i].url,'Titre ou URL du renvoi incorrect');
     if(!document.hidden)await waitUntil(()=>document.activeElement===target,'Focus de la référence sélectionnée');
     if(i===1){
       check(target.querySelector('.ref-match')?.textContent.includes('40 mètres'),'Passage cité non repéré');
       await capture('sources-locales')
     }
     closeSourceList()
   }
   openSourceList(turn);closeSourceList();
   onEvent({type:'history',thread:'',turns:[],draft:''});
   flags.push('Deux renvois, passage ciblé, distinction lecture et extrait, liste des sources et fermeture')
 }
 // Les transitions injectées testent l’interface indépendamment des aléas du modèle.
 async function checkActivity(visible=false){
   const thread='abcdef1234567890abcdef12',id='abcdef0123456789abcdef01';
   const turn={thread,id,input:'Crée une animation 3D d’un vis',mode:'dev',model:'small',thinking:true,multi_agent:true,files:[],status:'running',sources:[],steps:[],activity:[]};
   let seq=0,events=[];
   function step(role,phase,label,active_ms,thinking_ms=0,attempt=1,state='running'){
     const entry={seq:++seq,role,phase,label,attempt,state,active_ms,thinking_ms,at_ms:Date.now()};
     events=[...events,entry];
     onEvent({type:'activity',thread,id,activity:events,canAnswerNow:phase==='thinking'});
   }
   setMode('dev',false);app.prefs.thinking=true;updateButtons();
   onEvent({type:'started',turn});
   step('Esclave 2 · Architecte','loading','Préparation du modèle local',0);
   const getPanel=()=>app.active.panel;
   const panel=getPanel(),summary=panel.box.querySelector('summary');
   const avatar='.responding .bot-head .fusion';
   const stage=$(avatar);
   const compact=()=>{
     const size=stage.getBoundingClientRect(),style=getComputedStyle(panel.box);
     const title=$('.responding .bot-head strong').getBoundingClientRect();
     const line=summary.getBoundingClientRect();
     check(stage.isConnected&&size.width>0&&size.width<=80&&size.height<=56&&size.right<=title.left+1,'Animation hors de la place de l’avatar');
     check(Math.abs(line.left-title.left)<2&&line.right<=innerWidth+1,'Suivi décalé');
     check(style.backgroundImage==='none'&&style.backgroundColor==='rgba(0, 0, 0, 0)'&&style.boxShadow==='none'&&!parseFloat(style.borderTopWidth),'Cadre de suivi visible');
     check(!panel.box.querySelector('canvas')&&$('.responding').querySelectorAll('img').length===1,'Avatar en double');
   };
   compact();
   const row='.stepbox.live ';
   const scene=panel.scene;
   check(scene&&$(row+'.run-motion').hidden,'La scène 3D doit démarrer sans cliquer sur Animer');
   const ensureAnimated=async()=>{
     await waitUntil(()=>app.active.sceneError||scene?.stats.frames>8,'La scène ne tourne pas au premier plan.');
     check(!app.active.sceneError,app.active.sceneError);
   };
   if(visible){
     flags.push({reduction_systeme:reduced.matches,animations:Activity.motionMode(app.prefs)});
     await ensureAnimated();
     await capture('fusion-panda');
     step('Esclave 2 · Architecte','model','Définition des critères de la vis',1620);
     await pause(600);await capture('fusion-echarpe');
   }else if(reduced.matches){
     Activity.setMotion(app.prefs,'auto');updateSidebar();
     const option=$(row+'.run-motion');
     check(!option.hidden,'Activation volontaire indisponible');
     await capture('suivi-automatique');option.click();
     check(Activity.motionMode(app.prefs)==='on'&&option.hidden&&!panel.box.open&&!document.body.classList.contains('reduce'),'Activation de la scène incorrecte');

   }
   step('Esclave 4 · Développeur','thinking','Conception du filetage et du mouvement',4730);
   // Je contrôle le bouton en conditions étroites avant que le texte n'arrive.
   const shortcut=$(row+'[data-answer-now]');
   shortcut.focus();
   check(document.activeElement===shortcut&&!panel.box.open,'Bouton de réponse inaccessible au clavier');
   if(!visible){
     for(const [zoom,width,height] of [[1,735,505],[1.5,1150,760]]){
       send('viewport',{zoom,width,height});await pause(300);
       const rect=shortcut.getBoundingClientRect();
       const timer=$(row+'.think-time').getBoundingClientRect();
       check(rect.left>=timer.right&&rect.top<timer.bottom&&timer.top<rect.bottom,'Chrono séparé du bouton');
       check(rect.width>0&&rect.left>=0&&rect.right<=innerWidth+1&&summary.scrollWidth<=summary.clientWidth+1,'Bouton hors du suivi');
       check($('#go').classList.contains('stop')&&!$('#go').disabled,'Arrêt inaccessible pendant la réflexion');
       await capture('repondre-'+Math.round(zoom*100));
     }
     send('viewport',{width:1290,height:820,zoom:1});await pause(250)
   }
   if(visible){
     await pause(1670);await capture('fusion-noyau');
     step('Esclave 3 · Chercheur','search','Vérification du pas de vis',7250,2520);
     await pause(1640);await capture('fusion-galaxie')
   }
   step('Esclave 5 · Opérateur terminal','testing','Exécution des deux tests du projet',14300,5130);
   check(shortcut.hidden,'Bouton encore visible pendant les tests');
   step('Esclave 7 · Débogueur','correction','Réparer le test qui saute l’initialisation',17200,5130,2);
   if(visible){await pause(1530);await capture('fusion-correction')}
   check(stage===$(avatar),'Scène reconstruite au changement de rôle');
   check($(row+'.run-role').textContent==='Esclave 7 · Débogueur'&&$(row+'.run-attempt').textContent.includes('2'),'Agent ou tentative absents');
   const stale=events.slice(0,1);
   onEvent({type:'activity',thread,id,activity:stale});
   check($(row+'.run-role').textContent==='Esclave 7 · Débogueur','Ancien événement réaffiché');
   summary.focus();check(document.activeElement===summary&&summary.tabIndex===0,'Dépliage inaccessible au clavier');
   if(summary.matches(':focus-visible')){
     check(getComputedStyle(summary).outlineStyle==='none'&&getComputedStyle(summary.querySelector('.run-expand')).outlineStyle!=='none','Le focus doit encadrer la flèche seule');
   }
   summary.click();await pause(90);
   const timeline=$(row+'.timeline').textContent;
   check(panel.box.open&&timeline.includes('Esclave 5 · Opérateur terminal')&&timeline.includes('Exécution des deux tests du projet'),'Chronologie absente');
   step('Esclave 5 · Opérateur terminal','waiting','Accord pour installer un outil',19800,5130,2,'waiting');
   const frozen=scene?.stats.frames;
   await pause(440);
   check($('.active-time time').textContent==='00:19'&&$('.think-time time').textContent==='00:05','Temps d’attente ajouté au chrono');
   check(scene?.stats.frames===frozen,'Animation active en attente d’accord');
   onEvent({type:'delta',thread,id,seq:1,text:'Essai de réponse progressive'});
   check($('.streaming').textContent.includes('progressive')&&panel.box.open,'Texte masqué ou suivi refermé');
   for(const [zoom,width,height] of [[1,735,505],[1.25,1150,760],[1.5,1150,760]]){
     send('viewport',{zoom,width,height});await pause(300);
     fit();compact();const head=summary.getBoundingClientRect();
     check(head.left>=0&&head.right<=innerWidth+1&&summary.scrollWidth<=summary.clientWidth+1,'Suivi trop large');
     check($('#go').classList.contains('stop')&&!$('#go').disabled,'Commande Arrêter absente');
     stage.parentElement.scrollIntoView({block:'start'});await capture('suivi-'+Math.round(zoom*100));
   }
   send('viewport',{width:1290,height:820});await pause(250);
   onEvent({type:'history',thread:'',turns:[],draft:''});
   check(!$('.stepbox.live')&&$('#scroll').hidden,'Suivi présent dans un autre fil');
   onEvent({type:'history',thread,turns:[turn],draft:'Brouillon'});
   check(getPanel().box.open&&$('.streaming').textContent.includes('progressive'),'État du suivi non restauré');
   getPanel().box.querySelector('summary').click();
   step('Esclave 8 · Rédacteur','model','Préparation du bilan',20100,5130,2);
   if(visible){
     const current=getPanel().scene;
     const canvas=$('.fusion canvas');
     $(avatar).parentElement.scrollIntoView({block:'start'});
     await waitUntil(()=>current.stats.frames>4,'Reprise du rendu impossible');
     const blank=el('div');blank.style.height='200vh';messages.append(blank);bottom(true);
     await pause(300);
     const away=current.stats.frames;
     await pause(240);check(current.stats.frames===away,'Calcul de la scène hors champ');
     blank.remove();$(avatar).parentElement.scrollIntoView({block:'start'});
     await waitUntil(()=>current.stats.frames>away+2,'Scène figée après retour à l’écran');
     app.prefs.reduceMotion=true;getPanel().sync();
     const before=current.stats.frames;
     await pause(250);
     check(!$('.fusion.rendered')&&current.stats.frames===before&&$('.run-motion').hidden,'Mouvement réduit ignoré');
     app.prefs.reduceMotion=false;getPanel().sync();
     await waitUntil(()=>current.stats.frames>before+2,'Rendu non réactivé');
     const loss=canvas.getContext('webgl2')?.getExtension('WEBGL_lose_context');
     if(loss){
       loss.loseContext();await waitUntil(()=>!$('.fusion.rendered'),'Repli après perte de WebGL absent');
       check($('.run-action').textContent.includes('bilan')&&!$('#go').disabled,'Repli inaccessible');
       await capture('fusion-repli')
     }
   }
   const final={...turn,status:'partial',resumable:true,info:'Contrôle du mouvement à terminer.',activity:[...events,
     {role:'Issou.AI',seq:++seq,phase:'partial',state:'partial',label:'Vérifications restantes',active_ms:22000,thinking_ms:5130}]};
   onEvent({type:'finished',turn:final});
   onEvent({type:'activity',thread,id,activity:events});
   check(!app.active&&!$('.fusion')&&!$('.stepbox').open&&$('.resume'),'Fin ou reprise incorrecte');
   check($('.active-time time').textContent==='00:22'&&$('.think-time time').textContent==='00:05','Durées finales manquantes');
   if(visible)await capture('fusion-partielle');
   const chat={...turn,id:'abcdef1234567890abcdef20',mode:'chat',multi_agent:null,input:'Comment se forment les étoiles ?'};
   onEvent({type:'history',thread:'',turns:[],draft:''});
   setMode('chat',false);app.prefs.thinking=false;updateButtons();
   onEvent({type:'started',turn:chat});
   onEvent({type:'activity',thread,id:chat.id,activity:[{seq:1,role:'Issou.AI',attempt:1,state:'running',phase:'loading',label:'Chargement du modèle local…',active_ms:12000,thinking_ms:0,at_ms:Date.now()}]});
   check($(row+'.run-title').hidden&&$(row+'.run-attempt').hidden&&$(row+'.think-time').hidden,'Doublon de l’identité ou du premier essai');
   if(visible){await waitUntil(()=>getPanel().scene?.stats.frames>4,'Animation du chat absente');await capture('suivi-chat')}
   flags.push('Avatar animé intégré, suivi sans cadre, Chat sans second titre ni première tentative affichée');
   onEvent({type:'finished',turn:{...chat,status:'cancelled',activity:[
     {seq:1,role:'Issou.AI',state:'cancelled',phase:'cancelled',active_ms:75,thinking_ms:0,label:'Travail arrêté'}]}});
   check($('.exchange:last-child .repeat')&&$('.exchange:last-child .think-time').hidden,'Fausse réflexion ou mauvaise action');
   if(visible)await capture('fusion-arret');
   const load=event('history');send('load',{thread:''});await load;setMode('chat',false);
   flags.push('Suivi, essais, deux chronos, repli, réponse progressive, attente et retour dans le fil');
   if(visible)flags.push('Scène WebGL visible, changement de rôle, réduction des mouvements et repli')
 }

 async function checkScrew(){
   setMode('dev');app.prefs.web=false;app.prefs.thinking=true;updateButtons();
   input.value="Crée une animation 3D d'un vis";
   const finish=event('finished',365000);submit();
   const t=(await finish).turn;
   check(t.multi_agent===true&&t.activity.some(e=>e.role==='Esclave 2 · Architecte')&&t.activity.some(e=>e.role==='Esclave 6 · Testeur'),'Équipe Dev absente');
   check(t.extra?.tested&&t.extra?.started&&t.extra?.animation&&t.extra?.behavior,'Animation incomplète · '+t.info);
   check(t.files.some(f=>f.kind==='zip')&&t.files.some(f=>f.name==='main.py')&&$('.launch'),'Lancement ou fichiers absents');
   check(t.activity.some(e=>e.phase==='testing'),'Activité de test absente');
   await capture('vis-resultat');
   const preview=event('preview');send('file',{id:t.id,index:t.files.findIndex(f=>f.name==='main.py'),op:'preview'});
   check((await preview).text.includes('--verification'),'Contrôle de la scène absent');
   modal.close();
   let done=event('console',35000);$('.test-run').click();
   const test=(await done).output;
   check(test.includes('Code de sortie 0'),'Tests de la vis · '+test.slice(-240));modal.close();
   done=event('console',50000);send('python',{id:t.id,tests:false,input:{args:['--verification'],stdin:''}});
   const output=(await done).output;
   check(output.includes('Animation vérifiée')&&output.includes('Code de sortie 0'),'Images Tk · '+output.slice(-240));
   await capture('vis-verification');modal.close();
   done=event('console',55000);$('.launch').click();
   const run=(await done).output;
   check(run.includes('Code de sortie 0')&&run.includes('Aperçu terminé')&&!run.includes('Traceback'),'Lancement Tk · '+run.slice(-240));
   flags.push('Projet de la vis en Python 3D, ZIP, tests, vérification graphique de plusieurs images',run.slice(-190));
   modal.close()
 }

 async function benchmark(){
   const samples=[];
   const badge=document.createElement('div');
   // Pendant les mesures je limite l’aperçu à quelques lignes afin que les longues
   // réponses ne fassent pas sortir la scène du champ de l’observateur.
   document.body.classList.add('performance-trial');
   badge.setAttribute('role','status');
   badge.style.cssText='position:fixed;top:7px;right:144px;z-index:2000;padding:7px 14px;border:1px solid #fe9475;border-radius:12px;background:#321f1d;color:#fff4dc;font:600 13px/1.5 "Segoe UI";pointer-events:none';
   document.body.append(badge);
   const median=numbers=>[...numbers].sort((a,b)=>a-b)[Math.floor(numbers.length/2)];
   async function trial(moving,warm=false){
     const label=warm?'Échauffement':'Essai '+(samples.length+1)+'/6 · scène '+(moving?'animée':'figée');
     badge.textContent='Test de performances · '+label+' · Profil isolé';
     document.title='Issou.AI · '+badge.textContent;
     const load=event('history');gotoThread('');await load;
     setMode('chat');app.prefs.web=false;app.prefs.thinking=false;app.freezeScene=!moving;updateButtons();
     input.value=warm?'Combien font 17 × 6 ? Réponds uniquement par le nombre.':
       'Test de débit de la génération. Rédige en français une présentation de 380 mots sur la lumière des étoiles et les couleurs des galaxies. Fais dix paragraphes de même taille, sans titre ni commentaires.';
     const started=event('started'),finished=event('finished',190000);
     const start=performance.now(),from=Date.now();
     submit();await started;
     const a=app.active,panel=a.panel,scene=panel.scene;
     check(badge.isConnected&&badge.getBoundingClientRect().width>0,'Indication du test absente');
     check(scene,'Le mouvement est désactivé sur cette machine.');
     if(!moving&&!warm)check(scene.sample(5000,[1,0,0]),'Image figée indisponible');
     let first=null,tokens=0,generated=0;
     const scope=new AbortController();
     addEventListener('issou',({detail:e})=>{
       if(e.id!==a.id)return;
       if(e.type==='metrics'&&e.per_second>0){tokens+=e.tokens;generated+=e.tokens/e.per_second}
       if(e.type==='delta'&&first===null)first=performance.now()-start;
     },{signal:scope.signal});
     if(moving){
       panel.sync();
       await waitUntil(()=>scene.stats.frames>=2||app.active?.id!==a.id,'Animation du banc invisible');
     }
     const result=(await finished).turn;
     scope.abort();
     const {frames,last,pauses,level}=scene.stats;
     const span=last-scene.stats.first;
     const duration=performance.now()-start;
     const sample={debut_ms:from,fin_ms:Date.now(),scene:moving?'animée':'figée',premier_texte_ms:Math.round(first),
       duree_ms:Math.round(duration),jetons:tokens,jetons_s:generated>0?tokens/generated:null,
       images:frames,images_s:span>0?(frames-1)*1000/span:0,pauses_100ms:pauses,qualite:level};
     flags.push(warm?{echauffement:sample}:sample);
     check(!a.sceneError,a.sceneError);
     check(result.status==='done'&&first!==null,'Génération incomplète · '+result.info);
     if(warm)return;
     check(generated>0,'Débit du moteur absent');
     check(moving?span>=10000&&frames>0:duration>=10000&&!frames,'Scène insuffisamment mesurée');
     samples.push(sample)
   }
   await trial(false,true);
   for(const animated of [true,false,false,true,true,false])await trial(animated);
   const aggregate=moving=>{
     const list=samples.filter(x=>x.scene===moving);
     return {jetons_s:median(list.map(x=>x.jetons_s)),premier_texte_ms:median(list.map(x=>x.premier_texte_ms)),
       images_s:median(list.map(x=>x.images_s)),pauses_100ms:list.reduce((n,x)=>n+x.pauses_100ms,0)}
   };
   const motion=aggregate('animée'),still=aggregate('figée');
   flags.push({mediane_animee:motion,mediane_figee:still,perte_debit_pct:100*(1-motion.jetons_s/still.jetons_s)})
 }

 async function checkLocalContext(){
   const load=event('history');gotoThread('');await load;
   setMode('chat');app.prefs.web=true;app.prefs.thinking=true;updateButtons();
   const scope=new AbortController();
   let proposals=0,totalThinking=0;
   addEventListener('issou',({detail:e})=>{
     if(e.type==='permission'){proposals++;answerPermission(false)}
   },{signal:scope.signal});
   try{
     for(const [question,count] of [
       ['Sans Internet, je range 7 boîtes de 13 pions bleus et je donne 16 pions. Combien en reste-t-il et de quelle couleur ? Réponds uniquement par le nombre de pions restants puis leur couleur.',75],
       ['J’en enlève encore 8. Combien m’en reste-t-il et de quelle couleur ? Appuie-toi uniquement sur notre échange. Réponse en trois mots.',67]
     ]){
       const started=performance.now(),finish=event('finished',165000);
       input.value=question;submit();
       const t=(await finish).turn,last=t.activity.at(-1);
       const research=t.activity.filter(e=>e.phase==='search'||e.phase==='waiting'||e.role==='Esclave 3 · Chercheur').length;
       const observed=t.activity.some(e=>e.phase==='thinking');
       flags.push({calcul:count,duree_ms:Math.round(performance.now()-started),travail_ms:last?.active_ms,
         reflexion_ms:last?.thinking_ms,signal_reflexion:observed,recherches:research,propositions:proposals});
       check(!proposals&&!research&&!t.sources.length,'Accès ou proposition Web pendant le calcul local');
       check(t.status==='done'&&t.answer.match(/\b\d+\b/g)?.includes(String(count))&&/bleu/i.test(t.answer),
         'Résultat du calcul attendu · '+count+' · '+(t.info||t.answer).slice(0,200));
       check(last&&last.active_ms>0&&last.thinking_ms<last.active_ms,'Mesure de durée incohérente');
       check(observed?last.thinking_ms>0:last.thinking_ms===0,'Durée sans signal ou signal non comptabilisé');
       totalThinking+=last.thinking_ms;
     }
     if(!totalThinking)flags.push('Le moteur n’a signalé aucune réflexion sur ces deux réponses.');
     await capture('calcul-local')
   }finally{scope.abort()}
 }
 async function checkMotion(){
   await pause(150);
   preferences();
   const select=$('#animations'),pic=$('#hero img'),orb=$('#app canvas#energy');
   check(orb&&$$('#energy').length===1,'Le fond doit contenir une seule sphère');
   check(orb.getAttribute('aria-hidden')==='true'&&getComputedStyle(orb).pointerEvents==='none','Le fond doit rester décoratif et laisser passer les clics');
   const pane=()=>$('main').getClientRects().length?$('main'):$('#workspace');
   const checkCenter=()=>{
     if(document.hidden)return;
     const area=pane().getBoundingClientRect(),r=orb.getBoundingClientRect();
     check(area.width>0&&area.height>0&&r.width>0&&r.height>0,'Zone de la sphère absente');
     const dx=r.left+r.width/2-(area.left+area.width/2);
     const dy=r.top+r.height/2-(area.top+area.height/2);
     check(Math.abs(dx)<=1&&Math.abs(dy)<=1,'Sphère décentrée de '+dx+' × '+dy+' px')
   };
   const move=async fraction=>{
     const target=pane(),r=target.getBoundingClientRect();
     target.dispatchEvent(new PointerEvent('pointermove',{
       bubbles:true,pointerType:'mouse',isPrimary:true,
       clientX:r.left+r.width*fraction,clientY:r.top+r.height*fraction
     }));
     await pause(150);
     checkCenter()
   };
   const verify=async(value,enabled)=>{
     check(select.value===value&&Activity.motionMode(app.prefs)===value,'Choix des animations incorrect');
     check((getComputedStyle(pic).animationName==='reveal')===enabled,'Transition d’accueil incorrecte');
     check(energy.running===(enabled&&!document.hidden),'État de la sphère incorrect en mode '+value);
     if(value==='off'){
       await move(.15);
       check(!energy.running,'La souris a relancé la sphère après désactivation')
     }
     if(!document.hidden&&pic.clientWidth){
       check((motion!==null)===enabled,'Particules d’accueil incorrectes en mode '+value+' · '+String(motion));
       if(enabled&&window.diagnostic==='scene'){
         const first=motion;
         await waitUntil(()=>document.hidden||motion!==null&&motion!==first,'Particules figées en mode '+value)
       }
     }
   };
   await verify('on',true);
   for(const value of ['off','auto','on']){
     select.value=value;
     select.dispatchEvent(new Event('change'));
     await pause(100);
     await verify(value,value==='on'||value==='auto'&&!reduced.matches)
   }
   modal.close();
   // Je contrôle le centre du décor pendant que ses filaments sont animés.
   if(!document.hidden){
     checkCenter();
     await move(.85);await move(.15);
     check(energy.running===!document.hidden,'La souris a modifié la reprise de la sphère');
     if(!document.hidden)flags.push('Sphère centrée et immobile après deux déplacements de souris')
   }
   flags.push('Sphère décorative, pause, choix Windows et reprise selon la visibilité');
   flags.push('Accueil animé par défaut, réduction, choix Windows et réactivation')
 }
 // Le projet et les deux écritures concurrentes appartiennent exclusivement
 // au profil de qualification. Le contrôle ne télécharge ni modèle ni paquet.
 async function checkIde(){
   const operation=(op,start,predicate=()=>true)=>new Promise((resolve,reject)=>{
     const timer=setTimeout(()=>{removeEventListener('issou',listener);reject(new Error('Délai · projet · '+op))},22000);
     function listener({detail:e}){
       if(e.type!=='workspace'||e.op!==op||!predicate(e))return;
       clearTimeout(timer);removeEventListener('issou',listener);resolve(e)
     }
     addEventListener('issou',listener);start()
   });
   const click=selector=>$(selector).click();
   const put=(element,text)=>{element.value=text;element.dispatchEvent(new Event('input'))};
   const viewport=async(width,height,zoom=1)=>{
     send('viewport',{width,height,zoom});await pause(450)
   };
   const show=el=>el.getClientRects().length!==0;
   const source=$('#devSource');
   const captureIde=async name=>{
     await waitUntil(()=>$('#toast').hidden,'Extinction de la notification du projet',9000);
     await capture(name)
   };
   const path='src/calcul.rs';
   await viewport(1150,760);
   setMode('dev',false);
   const p=await operation('sample',()=>DevDesk.request('sample'));
   check(p.success&&p.project&&p.project===DevDesk.project(),p.error||'Projet de contrôle non sélectionné');
   check(show($('#workspace'))&&show($('#devSplit')),'Espace de travail non partagé');
   const row=path=>'#devTree button[data-path="'+path+'"]';
   await operation('list',()=>click(row('src')),e=>e.path==='src');
   const original=await operation('read',()=>click(row(path)),e=>e.path===path);
   check(original.success&&source.value.includes('convertir'),'Lecture Rust · '+original.error);
   const code='// Conversion de température\n'+original.content+'\n#[test]\nfn point_de_gel() {\n    assert_eq!(convertir(0.0), 32.0);\n}\n';
   put(source,code);
   source.setSelectionRange(3,13);
   await operation('read',()=>click(row('Cargo.toml')),e=>e.path==='Cargo.toml');
   click('#devTabs .dev-tab-name');
   check(source.value===code&&source.selectionStart===3&&source.selectionEnd===13,'Contenu, curseur ou sélection perdus');
   const state=await operation('current',()=>DevDesk.request('current'));
   check(state.focus===path&&state.tabs?.join('|')===path+'|Cargo.toml','Onglets du profil local non retrouvés');
   check(source.value===code&&source.selectionStart===3&&source.selectionEnd===13,'Le profil a écrasé la saisie');
   flags.push('Onglets du projet relus dans le profil chiffré, brouillon conservé en mémoire');
   click('#devSearch');put($('#devFind'),'convertir');
   check($('#devMatches').textContent==='1 / 2','Recherche du code incorrecte');
   $('#devFind').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
   check($('#devSearchBar').hidden,'Échap doit fermer la recherche');
   const saved=await operation('save',()=>click('#devSave'));
   check(saved.success&&saved.revision!==original.revision&&$('#devSave').disabled,saved.error||'Révision non enregistrée');
   click('[data-view=patch]');
   check($('#devPatch').textContent.includes('point_de_gel'),'Aperçu du correctif absent');
   await capture('ide-patch');click('[data-view=code]');
   // Une écriture hors de l’onglet provoque un conflit réel à la sauvegarde suivante.
   const changed=await operation('save',()=>DevDesk.request('save',{path,content:code+'// Modification externe\n',revision:saved.revision}));
   check(changed.success,changed.error||'Écriture concurrente impossible');
   const draft=code+'// Brouillon\n';put(source,draft);
   const refused=await operation('save',()=>click('#devSave'));
   check(!refused.success&&refused.error&&source.value===draft&&!$('#devSave').disabled,'Révision périmée acceptée ou brouillon perdu');
   click('#devRevert');
   await operation('read',()=>click('#modal .actions .primary'),e=>e.path===path);
   check(source.value.includes('Modification externe'),'Relecture impossible');
   flags.push('Projet temporaire, navigation, sélection, recherche, correctif, sauvegarde et conflit');
   click('[data-pane=terminal]');put($('#devCommand'),'echo ISSOU_OK');
   const ran=await operation('run',()=>click('#devRun'),e=>e.done);
   check(ran.success&&$('#devConsole').textContent.includes('Code de sortie 0'),ran.error||'Commande locale sans résultat');
   await captureIde('ide-terminal');
   flags.push('Terminal du projet et sortie de commande isolée');
   // J’injecte un exemple de rôle et de diagnostic, sans simuler une réponse du modèle.
   click('[data-pane=checks]');
   const turn={thread:app.thread,id:'abcde12345abcde12345abcd',project:p.project,mode:'dev',model:'small',thinking:true,multi_agent:true,
     status:'running',input:'Ajoute un contrôle pour la conversion Celsius → Fahrenheit.',files:[],steps:[],sources:[],answer:'',
     extra:{checks:[{ok:false,stage:'Diagnostic de navigation · exemple',text:'src/calcul.rs:2:1: vérifier la conversion'}]},
     activity:[{seq:1,attempt:1,state:'running',role:'Esclave 6 · Testeur',label:'Contrôle de la conversion',phase:'testing',active_ms:8200,thinking_ms:2300,at_ms:Date.now()}]};
   onEvent({type:'started',turn});
   document.body.classList.remove('home');
   DevDesk.handle({type:'activity',id:turn.id});
   click('#devChecks .dev-link');
   check(source.value.slice(source.selectionStart,source.selectionEnd).startsWith('pub fn convertir'),'Mauvaise ligne de diagnostic');
   click('[data-pane=agents]');
   check($('#devAgents').textContent.includes('Esclave 6 · Testeur'),'Agent absent dans le projet');
   await viewport(1500,900);
   check($('#devState').textContent.includes('Contrôle de la conversion'),'Action du projet désynchronisée');
   await captureIde('ide-agents');
   const before=$('#workspace').clientWidth;
   $('#devSplit').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',bubbles:true}));
   check($('#workspace').clientWidth>before,'Le séparateur ne répond pas au clavier');
   put(source,source.value+'// '+'longue ligne '.repeat(60));
   check(source.scrollWidth>source.clientWidth,'La ligne longue n’est pas défilable');
   for(const [w,h,z=1] of [[1150,760],[1150,760,1.25],[1150,760,1.5],[735,505],[660,490]]){
     await viewport(w,h,z);
     DevDesk.visible(true);
     const small=innerWidth<1008;
     check(show(source)&&source.clientHeight>45,'Code masqué · '+w+' × '+h+' à '+z);
     check($('#devDesk').scrollWidth<=$('#devDesk').clientWidth+1,'Panneau trop large');
     const buttons=$('.window-buttons').getBoundingClientRect();
     const head=$(small?'#devProject':'#devHide').getBoundingClientRect();
     check(head.right<=buttons.left,'Chevauchement des boutons Windows');
     if(small){
       check(!show($('#composerArea'))&&show($('#devBack')),'Bascule des volets absente');
       if(w===660)await captureIde('ide-compact');
       click('#devBack');fit();
       check(show($('#workspaceToggle')),'Retour au projet impossible');
       click('#workspaceToggle')
     }else{
       fit();
       check($('main').clientWidth>=480&&$('#workspace').clientWidth>=520,'Largeurs minimales non respectées');
       check($('#box .tools').scrollWidth<=$('#box .tools').clientWidth+1,'Commandes du fil coupées')
     }
   }
   put(source,changed.content);
   check($('#devSave').disabled,'Le brouillon restauré reste modifié');
   app.active?.panel?.dispose();app.active=null;
   flags.push('Agents et diagnostic localisé simulés, ligne longue, 660 × 490, 735 × 505, 1150 × 760, grand écran et zooms')
 }
 async function checkMemory(mixed=false){
   // Le lancement dédié utilise un profil isolé. Je passe par les mêmes
   // boutons, le même pont et le même fil qu’une conversation normale.
   setMode('chat');app.prefs.model='small';app.prefs.web=true;app.prefs.thinking=false;updateButtons();
   const ready=async(fn,label)=>{
     await waitUntil(()=>{
       if($('#memoryStatus.mem-error')?.textContent)throw new Error(label+' · '+$('#memoryStatus').textContent);
       return !$('#memoryContent').inert&&fn()
     },label,20000)
   };
   const enter=(node,value)=>{
     node.value=value;node.dispatchEvent(new Event('input',{bubbles:true}))
   };
   const named=async(trigger,name)=>{
     $(trigger).click();
     await waitUntil(()=>$('#memoryAction').open,'Saisie du nom');
     enter($('#memoryAction input'),name);
     $('#memoryAction .primary').click();
     await waitUntil(()=>!$('#memoryAction').open,'Validation du nom')
   };
   const save=async text=>{
     enter($('#memoryText'),text);$('#memorySave').click();
     await ready(()=>$('#memoryText')?.value===text&&$('#memorySave')?.disabled,'Enregistrement de la fiche')
   };
   const recipe='Ma recette de compote de pommes contient 120 grammes de sucre.';
   preferences();$('.prefs-tab[data-id="memory"]').click();$('#manageMemory').click();
   await ready(()=>$('#memoryNewFolder'),'Ouverture de la bibliothèque');
   await named('#memoryNewFolder','Cuisine');
   await ready(()=>$('.mem-heading h3')?.textContent==='Cuisine','Création du dossier');
   await named('#memoryNewFile','Recette.md');
   await ready(()=>$('#memoryText'),'Création de la fiche');
   enter($('#memoryText'),'<img src="https://invalid.invalid/test">\n**Fiche**');
   $('#memoryPreview').click();
   check($('.mem-preview strong')&&!$('.mem-preview img'),'Aperçu Markdown non isolé');
   $('#memoryPreview').click();await save(recipe);await save(recipe.replace('120','150'));
   await capture('memoire-edition');
   $('#memoryHistory').click();
   const previous=()=>$$('.mem-version').find(row=>row.querySelector('button[aria-label="Restaurer"]'));
   await ready(previous,'Version antérieure');
   previous().querySelector('[aria-label="Comparer"]').click();
   await ready(()=>$('.mem-diff')?.textContent.includes('120')&&$('.mem-diff').textContent.includes('150'),'Comparaison');
   await capture('memoire-versions');
   previous().querySelector('[aria-label="Restaurer"]').click();
   await waitUntil(()=>$('#memoryAction').open,'Confirmation de restauration');
   $('#memoryAction .primary').click();
   await ready(()=>$('#memoryText')?.value===recipe,'Restauration de la recette');
   $('#memoryClose').click();
   await waitUntil(()=>!$('#memoryDialog').open,'Fermeture de la bibliothèque');
   modal.close();
   flags.push('Fiche TXT/MD · création, aperçu sûr, modification, comparaison et restauration');
   $('#memoryScope').click();
   await ready(()=>$('#memoryMode'),'Sélecteur du fil');
   $('#memoryMode').value='custom';$('#memoryMode').dispatchEvent(new Event('change'));
   const cuisine=()=>$$('.mem-choice label').find(node=>node.textContent==='Cuisine')?.querySelector('input');
   check(cuisine(),'Dossier Cuisine introuvable');cuisine().click();
   check(cuisine().checked,'Sélection de Cuisine absente');
   await capture('memoire-selection');$('#memoryApply').click();
   await waitUntil(()=>!$('#memoryDialog').open&&$('#memoryScope').dataset.mode==='custom','Sélection du dossier');
   if(mixed)return checkMemoryReport();
   input.value='D’après ma recette de compote de pommes, combien de grammes de sucre faut-il ? Réponds en une phrase.';
   const done=event('finished',240000);submit();const turn=(await done).turn;
   check(turn.status==='done'&&turn.answer.includes('120')&&turn.answer.includes('[M1]'),'Réponse privée attendue avec la valeur restaurée et [M1] · '+turn.status);
   check(!turn.sources.length&&turn.memory?.length,'Confusion entre source locale et recherche Internet');
   const citation=()=>$('#msg-'+turn.id+' .mem-ref');
   check(citation(),'Renvoi [M1] non cliquable');
   citation().click();
   await waitUntil(()=>$('.mem-reference .ref-match')?.textContent.includes('120'),'Passage local');
   await capture('memoire-reference');modal.close();
   let loaded=event('history');gotoThread('');await loaded;
   loaded=event('history');gotoThread(turn.thread);await loaded;
   await waitUntil(()=>citation()&&$('#memoryScope').dataset.mode==='custom','Renvoi et sélection persistants');
   $('#memoryScope').click();
   await ready(()=>$('#memoryMode')?.value==='custom'&&cuisine()?.checked,'Dossier associé au fil après réouverture');
   $('#memoryClose').click();
   await waitUntil(()=>!$('#memoryDialog').open,'Retour au fil');
   flags.push('9B · source locale cliquable et sélection du fil après réouverture')
 }
 async function checkMemoryReport(){
   // Ce scénario en ligne est distinct du contrôle purement local. Je
   // conserve les tailles et les identifiants utiles à la relecture sur disque.
   setMode('work');app.prefs.web=true;app.prefs.thinking=false;
   app.formats=new Set(['pdf','html','md']);drawTags();updateButtons();
   const scope=new AbortController();
   let prompts=0;
   addEventListener('issou',({detail:e})=>{
     if(e.type==='permission'){prompts++;answerPermission(false)}
   },{signal:scope.signal});
   input.value='Rédige un rapport très court sur deux faits distincts pour un pique-nique à Paris. D’après ma recette de compote de pommes, combien de grammes de sucre faut-il ? Vérifie sur le Web la hauteur de la tour Eiffel à Paris depuis la pose de la dernière antenne. Une phrase par fait avec la valeur en chiffres, son unité et sa propre référence. Moins de 80 mots.';
   const start=performance.now(),done=event('finished',300000);submit();
   let turn;
   try{turn=(await done).turn}finally{scope.abort()}
   const evidence={tour:turn.id,mode:turn.mode,statut:turn.status,duree_ms:Math.round(performance.now()-start),
     local:turn.memory?.length||0,web:turn.sources.length,autorisations:prompts,
     texte:/\b120\b/.test(turn.answer)&&/\b330\b/.test(turn.answer),
     marqueur_local:turn.answer.split(/[\n.!?]/).some(s=>/\b120\b/.test(s)&&s.includes('[M1]')&&/grammes?|\bg\b/.test(s)),
     marqueur_web:turn.answer.split(/[\n.!?]/).some(s=>/\b330\b/.test(s)&&/\[[1-9]\d*\]/.test(s)&&/mètres?|\bm\b/.test(s)),
     fichiers:turn.files.map(({kind,name,size})=>({kind,name,size}))};
   flags.push({rapport_memoire:evidence});
   check(evidence.statut==='done'&&prompts===0,'Rapport interrompu ou autorisation inattendue');
   check(evidence.local&&evidence.web&&evidence.texte&&evidence.marqueur_local&&evidence.marqueur_web,'Faits ou références manquants dans le rapport mixte');
   check(evidence.fichiers.length===3&&['md','html','pdf'].every(kind=>evidence.fichiers.some(f=>f.kind===kind&&f.size>0)),'Trois documents non vides attendus');
   const row=$('#msg-'+turn.id);
   check(row.querySelector('.mem-ref')&&row.querySelector('.ref:not(.mem-ref)'),'Références locales et Web non cliquables');
   await capture('memoire-rapport');
   // Le mode aperçu lit réellement le Markdown. L’aperçu HTML/PDF est
   // reconstruit par l’application et ne peut pas prouver le contenu du fichier.
   const preview=event('preview');
   send('file',{id:turn.id,index:turn.files.findIndex(f=>f.kind==='md'),op:'preview'});
   const {text}=await preview;
   evidence.markdown=/\b120\b/.test(text)&&/\b330\b/.test(text)&&text.includes('[M1]')&&/\[[1-9]\d*\]/.test(text)
     &&!/file:\/\/|\b[a-z]:[\\/]|Cuisine[\\/]Recette\.md/i.test(text);
   check(evidence.markdown,'Le fichier Markdown doit conserver les deux références sans chemin privé.');
   await capture('memoire-markdown');modal.close()
 }
 async function checkAnswerNow(){
   check(app.models.some(m=>m.key==='small'&&m.available),'Modèle 9B local indisponible');
   app.prefs.model='small';setMode('chat');
   if(app.prefs.web)$('#web').click();
   if(!app.prefs.thinking)$('#thinking').click();
   const scope=new AbortController(),acks=[];
   const visible=node=>{
     const rect=node?.getBoundingClientRect();
     return rect?.width>0&&rect.height>0&&getComputedStyle(node).visibility==='visible'
   };
   const buttonFor=id=>$('#msg-'+id+' .stepbox.live .run-body [data-answer-now]');
   let started=0,finished=0,clicked=null,first=null,reappeared=false,eligible;
   addEventListener('issou',({detail:e})=>{
     if(e.type==='started')started++;
     if(e.type==='finished')finished++;
     if(e.type==='answerNow')acks.push(e);
     if(!app.active||e.id!==app.active.id||e.thread!==app.active.thread)return;
     if(e.type==='activity'&&e.canAnswerNow===true&&e.activity.at(-1)?.phase==='thinking')eligible(e);
     if(started!==1||clicked===null)return;
     if(e.type==='activity'&&visible(buttonFor(e.id)))reappeared=true;
     // La vue a déjà traité le delta. Je mesure le texte affiché, sans compter les espaces initiaux.
     if(first===null&&e.type==='delta'&&$('#msg-'+e.id+' .streaming')?.textContent.trim())first=performance.now();
   },{signal:scope.signal});
   async function ask(question,force){
     const ready=new Promise(resolve=>{eligible=resolve});
     const end=event('finished',230000);
     input.value=question;
     const start=performance.now();submit();
     const current=await Promise.race([ready,end]);
     check(current.type==='activity','Fin sans réflexion éligible · '+(current.turn?.info||current.turn?.status));
     const {id,thread}=current,button=buttonFor(id);
     check(visible(button)&&!button.disabled&&button.textContent.includes('Répondre maintenant'),'Bouton indisponible pendant la réflexion');
     const clock=button.closest('.run-body').querySelector('.think-time');
     check(visible(clock)&&Math.abs(clock.getBoundingClientRect().top-button.getBoundingClientRect().top)<40,'Bouton éloigné du chrono de réflexion');
     if(force){
       // Je laisse la vue se dessiner, puis je borne la capture pour ne pas manquer la réflexion.
       await pause(60);
       const shot=event('captured');send('capture',{name:'repondre-maintenant'});
       await Promise.race([shot,pause(180)]);
       const seq=app.active?.activity.at(-1)?.seq;
       check(visible(button)&&!button.disabled&&app.active?.id===id,'Réflexion achevée avant le clic');
       const receipt=event('answerNow',10000);
       clicked=performance.now();button.click();
       const ack=await Promise.race([receipt,end]);
       check(ack.accepted===true&&ack.id===id&&ack.thread===thread&&ack.seq===seq&&typeof ack.message==='string',
         'Accusé de réponse immédiate incorrect · '+JSON.stringify(acks));
       check(!visible(buttonFor(id)),'Bouton toujours visible après acceptation');
     }
     const {turn}=await end,done=performance.now();
     check(turn.id===id&&turn.thread===thread&&turn.mode==='chat'&&turn.model==='small'&&turn.thinking&&!turn.web,'Réglages du tour modifiés');
     check(turn.status==='done'&&turn.answer.trim()&&$('#msg-'+id+' .bot .rich')?.textContent.trim(),'Réponse absente · '+turn.status+' · '+turn.info);
     check(!/<\/?think>/i.test(turn.answer),'Balise de réflexion dans la réponse affichée');
     check(!app.active&&!$('#msg-'+id+' [data-answer-now]')&&app.prefs.thinking&&$('#thinking').getAttribute('aria-pressed')==='true','Bouton archivé ou réflexion désactivée');
     if(force){
       flags.push({clic_premier_texte_ms:Math.round((first??done)-clicked),clic_fin_ms:Math.round(done-clicked),
         total_ms:Math.round(done-start),affichage:first===null?'final':'flux',caracteres:turn.answer.length});
     }
     return turn;
   }
   try{
     const a=await ask('Un train part avec 86 passagers. À la première gare, 19 descendent et 27 montent. À la seconde, 14 descendent. Combien restent à bord ? Donne le résultat en chiffres et justifie-le en une phrase.',true);
     const b=await ask('Combien font 17 × 6 ? Réponds simplement en chiffres.',false);
     check(!reappeared&&acks.length===1&&started===2&&finished===2,'Clic en double, bouton réapparu ou génération en double');
     const history=event('history');gotoThread(a.thread);await history;
     check(a.thread===b.thread&&a.id!==b.id&&app.turns.length===2&&[a,b].every((t,i)=>app.turns[i].id===t.id&&app.turns[i].answer===t.answer&&$$('#msg-'+t.id).length===1),
       'Réponse perdue ou dupliquée après relecture du fil');
     // J'isole la qualité du calcul de la mesure de délai et du contrôle de la commande.
     flags.push({calcul_direct:/\b80\b/.test(a.answer),calcul_suivant:/\b102\b/.test(b.answer)});
     flags.push('9B local · un clic accepté, deux réponses distinctes, réflexion rétablie au deuxième tour')
   }finally{scope.abort()}
 }
 // Je compare le débit fourni par le serveur avec et sans rendu du panneau.
 // Les dix demandes partent d’un fil vierge, après une chauffe exclue du calcul.
 async function checkDashboardSpeed(){
   if(app.prefs.web)$('#web').click();
   if(app.prefs.thinking)$('#thinking').click();
   const ack=event('gmEnabled');
   preferences();$('.prefs-tab[data-id="admin"]').click();$('#gmToggle').click();
   check((await ack).enabled,'Activation GM impossible');modal.close();
   const rates=[[],[]],counts=[[],[]];let samples=0;
   addEventListener('issou',({detail:e})=>{if(e.type==='gm'&&e.op==='metrics'&&e.status==='ok')samples++});
   async function run(side,number){
     const fresh=event('history');gotoThread('');await fresh;
     if(side===1){
       const start=samples;$('#gmOpen').click();
       await waitUntil(()=>samples>start&&$('#gmMetrics .gm-meter'),'tableau de bord',15000)
     }
     input.value='Écris uniquement les nombres entiers de 1 à 40 en chiffres séparés par des virgules. N’ajoute aucun commentaire.';
     const finished=event('finished',245000),metrics=event('metrics',245000);
     submit();
     const [{turn},data]=await Promise.all([finished,metrics]);
     check(data.id===turn.id&&turn.status==='done'&&data.per_second>0&&data.tokens>50,'Mesures absentes ou sortie trop courte');
     check((turn.answer.match(/\d+/g)||[]).join(',')===Array.from({length:40},(_,i)=>i+1).join(','),'Écart de réponse pendant la mesure');
     if(side===1){
       if(number===0)await capture('gm-charge');
       $('#gmClose').click()
     }
     if(number>=0){rates[side].push(data.per_second);counts[side].push(data.tokens)}
   }
   await run(0,-1);
   for(let i=0;i<5;i++){await run(i%2,i);await run(1-i%2,i)}
   const med=array=>[...array].sort((a,b)=>a-b)[2];
   const ref=med(rates[0]),active=med(rates[1]),loss=100*(1-active/ref);
   flags.push('Paires alternées · fermé puis ouvert · '+JSON.stringify({rates,counts,samples}));
   flags.push('Médianes · '+ref.toFixed(2)+' et '+active.toFixed(2)+' jetons/s · baisse '+loss.toFixed(2)+' %');
   check(samples>5&&loss<5,'Objectif de débit à vérifier')
 }
 async function checkGM(){
   const select=section=>$('#gmNav [data-gm-to="'+section+'"]').click();
   const click=op=>$('#gmContent [data-op="'+op+'"]').click();
   const edit=(key,value)=>{
     const control=$('#gmContent [data-field="'+key+'"]');
     control.value=value;
     control.dispatchEvent(new Event(control.tagName==='SELECT'?'change':'input'));
   };
   const command=(op,trigger,timeout=30000)=>new Promise((resolve,reject)=>{
     const finish=(fn,value)=>{clearTimeout(timer);removeEventListener('issou',read);fn(value)};
     const timer=setTimeout(()=>finish(reject,new Error('Délai GM · '+op+' · '+$('#gmStatus').textContent)),timeout);
     function read({detail:e}){
       if(e.type==='gm'&&e.op===op&&e.status!=='progress'){
         if(e.status==='ok')finish(resolve,e.data);
         else finish(reject,new Error(op+' · '+e.error))
       }
     }
     addEventListener('issou',read);
     try{trigger()}catch(e){finish(reject,e)}
   });
   const toggle=async enabled=>{
     preferences();$('.prefs-tab[data-id="admin"]').click();
     const ack=event('gmEnabled');$('#gmToggle').click();
     const changed=await ack;
     check(changed.enabled===enabled&&app.prefs.gm===enabled&&!changed.error,changed.error||'État GM non confirmé')
   };
   const opened=()=>waitUntil(()=>$('#gmDialog').open&&$('#gmNav button')&&!$('#gmClose').disabled,'ouverture GM');
   const shortcut=()=>document.dispatchEvent(new KeyboardEvent('keydown',{key:'P',code:'KeyP',ctrlKey:true,shiftKey:true,bubbles:true,cancelable:true}));
   check(!app.prefs.gm&&$('#gmOpen').hidden,'GM déjà actif dans un profil vierge');
   input.value='Brouillon de qualification privé';input.dispatchEvent(new Event('input'));
   await toggle(true);
   const initial=await command('state',()=>$('#gmLaunch').click());await opened();
   check(initial.commands.length>=30&&$$('#gmNav [data-gm-to]').length===9,'Registre ou rubriques incomplets');
   await waitUntil(()=>$('#gmMetrics .gm-meter'),'mesure de la mémoire',20000);
   await capture('gm-accueil');
   const durations=[];
   for(let i=0;i<30;i++){
     const start=performance.now();shortcut();
     const box=$('#gmSearch');box.value=['lenteur','jetons','memoire','reparer'][i%4];box.dispatchEvent(new Event('input'));
     check($('#gmPalette').open&&$('#gmResults button')?.offsetWidth,'Palette sans résultat');
     durations.push(performance.now()-start);
     if(i===2)await capture('gm-commandes');
     box.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
     check(!$('#gmPalette').open&&$('#gmDialog').open,'Échap a fermé le centre GM')
   }
   durations.sort((a,b)=>a-b);
   flags.push('Palette · 30 ouvertures avec filtre et calcul de mise en page · p95 '+durations[28].toFixed(2)+' ms');
   check(durations[28]<200,'Palette trop lente');
   for(const section of ['web','memory','work','dev','maintenance','profiles','model']){
     select(section);
     check($('#gmContent').dataset.section===section&&$('#gmContent h2'),'Section manquante · '+section)
   }
   for(const zoom of [1,1.25,1.5,2]){
     send('viewport',{zoom,width:1260,height:800});await pause(380);
     const panel=$('#gmDialog'),body=$('#gmContent'),close=$('#gmClose').getBoundingClientRect();
     check(panel.scrollWidth<=panel.clientWidth+3&&body.scrollWidth<=body.clientWidth+3&&close.right<=innerWidth+2&&close.top>=0,
       'Débordement GM à '+zoom+' · '+[panel.scrollWidth,panel.clientWidth,body.scrollWidth,body.clientWidth,close.right,innerWidth]);
     await capture('gm-modele-'+Math.round(zoom*100))
   }
   send('viewport',{zoom:1,width:1290,height:820});await pause(350);
   const key=initial.model,other=key==='large'?'small':'large',otherTuning=JSON.stringify(app.profiles[other]);
   edit('context',262144);edit('temperature',0.67);select('web');edit('webDepth','custom');edit('webQueries',3);
   select('profiles');$('#gmContent [aria-label="Nom du profil"]').value='Essai privé';
   const created=await command('create',()=>click('create'));
   check(created.profiles[0].name==='Essai privé'&&created.tuning.context===initial.tuning.context,'Copie active ou disparue');
   $('#gmReview').click();check($('#gmConfirm').open,'Différences absentes');
   await capture('gm-comparaison');
   const saved=await command('save',()=>$('#gmConfirm .primary').click());
   check(saved.tuning.context===262144&&app.profiles[key].context===262144&&saved.limits.webQueries===3,'Relecture des réglages incorrecte');
   check(JSON.stringify(app.profiles[other])===otherTuning,'Autre modèle modifié');
   $('#gmClose').click();check(!$('#gmDialog').open&&input.value.includes('Brouillon'),'Brouillon perdu');
   const reopened=await command('state',()=>$('#gmOpen').click());await opened();
   check(reopened.revision===saved.revision&&reopened.profiles.length===1,'Profil perdu après fermeture');
   select('profiles');click('restore');
   const restored=await command('restore',()=>$('#gmConfirm .primary').click());
   check(restored.tuning.context===initial.tuning.context&&restored.limits.webDepth===initial.limits.webDepth,'Restauration incomplète');
   select('maintenance');const support=await command('support',()=>click('support'));
   check(!/Brouillon|Essai privé|[A-Z]:\\/.test(support.report)&&support.report.includes('restore'),'Rapport privé ou incomplet');
   await capture('gm-maintenance');$('#gmClose').click();
   flags.push('Activation, neuf rubriques, profils séparés, contexte 262 144, budget Web, restauration, assistance et zoom 100 à 200 %');
   for(const mode of ['work','dev','chat']){
     setMode(mode);$('#gmOpen').click();await opened();$('#gmClose').click();
     check(input.value.includes('Brouillon')&&app.prefs.mode===mode,'Navigation GM · '+mode)
   }
   if(app.prefs.web)$('#web').click();
   if(app.prefs.thinking)$('#thinking').click();
   input.value='Combien font 17 × 6 ? Réponds uniquement par le nombre.';
   const end=event('finished',245000);submit();
   const t=(await end).turn;
   check(t.answer.includes('102'),'Réponse de contrôle · '+t.info);
   const count=app.turns.length;
   const report=await command('inspect',()=>$('#msg-'+t.id+' .gm-inspect').click());
   await waitUntil(()=>$('#gmReport')?.dataset.turn===t.id,'diagnostic du bon tour');
   check(report.id===t.id&&report.thread===t.thread&&report.detailed&&report.context>0&&report.calls>0,'Mesures de réponse incomplètes');
   await capture('gm-reponse');$('#gmClose').click();
   $('#gmOpen').click();await opened();select('inspect');
   await waitUntil(()=>$('#gmReport')?.dataset.turn===t.id,'accès centre GM');
   $('#gmClose').click();shortcut();
   const query=$('#gmSearch');query.value='examiner cette reponse';query.dispatchEvent(new Event('input'));
   query.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
   await waitUntil(()=>$('#gmReport')?.dataset.turn===t.id,'accès palette');
   check(app.turns.length===count&&!app.active,'La consultation a relancé une génération');
   $('#gmClose').click();await toggle(false);modal.close();
   check($('#gmOpen').hidden&&$('#msg-'+t.id+' .gm-inspect').hidden,'Actions encore visibles');
   flags.push('Moteur '+key+' · calcul réel, '+report.context+' jetons chargés, '+report.calls+' appel(s), trois accès au diagnostic et désactivation')
 }
 // Je passe par les contrôles de l’application et le même pont Rust qu’en
 // utilisation normale. Le profil temporaire n’a besoin d’aucun modèle installé.
 async function checkPlanning(){
   const {rpc,active,reload}=window.Planning;
   const click=selector=>{
     const node=$(selector);
     check(node&&!node.disabled,'Commande absente ou indisponible · '+selector);
     node.click()
   };
   const shown=selector=>!!$(selector)?.getClientRects().length;
   const visible=(...selectors)=>{
     for(const selector of selectors){
       const r=$(selector)?.getBoundingClientRect();
       check(r?.width>0&&r.height>0&&r.left>=-1&&r.top>=-1&&r.right<=innerWidth+1&&r.bottom<=innerHeight+1,
         'Contrôle absent ou hors fenêtre · '+selector+' · '+innerWidth+' × '+innerHeight)
     }
   };
   const viewport=async(width,height,zoom=1)=>{
     send('viewport',{width,height,zoom});await pause(450);
     await waitUntil(()=>Math.abs(innerWidth-width/zoom)<3&&Math.abs(innerHeight-height/zoom)<3,'dimensions du planning')
   };
   const view=async name=>{
     click('#plViews [data-view='+name+']');
     await waitUntil(()=>$('#plBody').dataset.view===name,'affichage '+name)
   };
   const add=async(title,start,end)=>{
     click('#plAdd');
     const form='dialog.planning-form[open] ';
     await waitUntil(()=>$(form+'input[autofocus]'),'ouverture de la fiche');
     $(form+'input[autofocus]').value=title;
     if(start){
       const fields=$$(form+'input[type=datetime-local]');
       check(fields.length===2,'Horaires de la fiche absents');
       fields[0].value=start;fields[1].value=end
     }
     click(form+'button[type=submit]');
     await waitUntil(()=>!$(form+'form')||$(form+'.pf-error').textContent,'enregistrement de la fiche');
     check(!$(form+'form'),$(form+'.pf-error')?.textContent||'Fiche non enregistrée')
   };
   const originalMode=app.prefs.mode,web=app.prefs.web;
   input.value='Brouillon du chat isolé';input.dispatchEvent(new Event('input'));
   // J’interdis les alertes avant même la première ouverture du planning.
   const initial=await rpc('list');
   check(initial.revision===0&&!initial.events.length&&!initial.tasks.length,'Profil de diagnostic déjà utilisé');
   await rpc('apply',{revision:0,requestId:crypto.randomUUID(),changes:[{action:'settings',
     settings:{sound:false,windows:false,fallback:false,morning:'',evening:'',defaultReminders:[]}}]});
   await viewport(1500,900);
   click('#planOpen');
   await waitUntil(()=>active()&&$('#plDate').value&&$('#plBody').dataset.view==='day','ouverture du planning');
   check($('#app').inert&&!$('#plInput').value,'Le brouillon du chat a traversé les modes');
   // Je choisis un lundi futur. La répartition doit toujours avoir des plages libres.
   const monday=PlanningDates.plus(PlanningDates.monday($('#plDate').value),7);
   const range={from:monday,to:PlanningDates.plus(monday,6)};
   const list=()=>rpc('list',range);
   const selectMonday=async()=>{
     $('#plDate').value=monday;$('#plDate').dispatchEvent(new Event('change'));
     await waitUntil(()=>$('#plTitle').textContent===PlanningDates.format(monday,{weekday:'long',day:'numeric',month:'long'}),'sélection du lundi')
   };
   await selectMonday();
   const meeting='Atelier local',task='Préparer le dossier';
   await add(meeting,monday+'T09:00',monday+'T10:00');
   const saved=await list();
   check(saved.events.length===1&&saved.events[0].title===meeting&&saved.events[0].start===monday+'T09:00',
     'Relecture du rendez-vous incorrecte');
   await view('tasks');await add(task);
   check($('#plBody .pl-task')?.textContent.includes(task),'Tâche absente');
   await view('week');
   check($$('#plBody .pl-column').length===7&&$$('#plBody .pl-event').length===1,'Semaine incomplète');
   const before=await list();
   check(before.tasks.length===1&&before.tasks[0].remainingMinutes===60,'Durée à placer incorrecte');
   visible('#plBack','#plToggle','#plHistory','#plBell','#plAdd','#plPlan','#plMic','#plInput','#plSend');
   check($('.pl-calendar').getBoundingClientRect().right<=$('.pl-side').getBoundingClientRect().left+1,
     'Le panneau de conversation recouvre l’agenda');
   await waitUntil(()=>$('#toast').hidden,'fermeture de la confirmation de la tâche',9000);
   await capture('planning-semaine');
   const proposal=async()=>{
     click('#plPlan');
     await waitUntil(()=>$('#plDialog[open] .pl-change strong')?.textContent.includes(task),'aperçu de la répartition')
   };
   await proposal();await capture('planning-proposition');
   click('#plDialog footer .secondary');
   await waitUntil(()=>!$('#plDialog').open,'refus de la répartition');
   const refused=await list();
   check(refused.revision===before.revision&&refused.events.length===1&&refused.tasks[0].remainingMinutes===60,
     'Un refus a modifié le planning');
   await proposal();click('#plDialog footer .primary');
   await waitUntil(()=>!$('#plDialog').open&&$$('#plBody .pl-event').length===2,'validation de la répartition');
   const accepted=await list();
   check(accepted.revision===before.revision+1&&accepted.tasks[0].reservedMinutes===60&&
     accepted.events.some(e=>e.taskId===before.tasks[0].id),'Réservation absente ou dupliquée');
   click('#plHistory');
   await waitUntil(()=>$('#plDialog[open] .pl-history button'),'historique du planning');
   click('#plDialog .pl-history button');
   await waitUntil(()=>$('#plDialog .pl-change del')?.textContent.includes(task),'aperçu de l’annulation');
   click('#plDialog footer .primary');
   await waitUntil(()=>!$('#plDialog').open&&$$('#plBody .pl-event').length===1,'annulation de la réservation');
   await reload();
   const restored=await list();
   check(restored.revision===accepted.revision+1&&restored.events[0].id===saved.events[0].id&&
     restored.tasks[0].remainingMinutes===60,'Annulation incomplète après rechargement');
   flags.push('Planning local · rendez-vous, tâche, proposition refusée puis acceptée et retour en arrière vérifié');
   // J'utilise les vraies commandes du fil, avec les formulations déterministes
   // qui restent disponibles sans modèle et sans accès au micro.
   const askPlanning=async text=>{
     const count=$$('#plMessages .pl-answer').length;
     $('#plInput').value=text;click('#plSend');
     await waitUntil(()=>!$('#plInput').readOnly&&$$('#plMessages .pl-answer').length>count,'réponse Planning · '+text);
     return $$('#plMessages .pl-answer p').at(-1).textContent
   };
   const day=PlanningDates.plus(PlanningDates.day(new Date()),1);
   const checkDay=()=>rpc('list',{from:day,to:day});
   // J'envoie une phrase libre sans durée comme premier message du fil.
   const firstRequest="demain à 11h j'ai tennis";
   const question=await askPlanning(firstRequest);
   check(question.includes('11 h 00')&&question.includes('combien de temps')&&!$('#plInput').value&&
     !(await checkDay()).events.some(e=>e.title==='tennis'),'La demande de durée est absente ou le rendez-vous est déjà créé');
   await waitUntil(()=>$('#toast').hidden,'fermeture de la confirmation d’annulation',9000);
   await capture('planning-duree');
   await askPlanning('30 minutes');
   check($('#plMessages .pl-confirm')&&!(await checkDay()).events.some(e=>e.title==='tennis'),'Réservation avant accord');
   await askPlanning('Oui');
   const appointments=(await checkDay()).events.filter(e=>e.title==='tennis');
   check(appointments.length===1&&appointments[0].start===day+'T11:00'&&appointments[0].end===day+'T11:30',
     'Date, durée ou nombre de rendez-vous incorrect après confirmation');
   await capture('planning-rendez-vous');
   flags.push('Demande sans durée, précision en deux mots puis confirmation unique dans le calendrier');
   click('#plNew');
   await waitUntil(()=>$('#plMessages .pl-welcome'),'nouveau fil après confirmation');
   await askPlanning('Ajoute Sport demain de 17 h à 18 h');
   check((await checkDay()).events.some(e=>e.title==='Sport'&&e.start===day+'T17:00'),'Ajout par dialogue absent');
   await askPlanning('Décale-le de 30 minutes');
   check((await checkDay()).events.some(e=>e.title==='Sport'&&e.end===day+'T18:30'),'Décalage contextuel absent');
   await askPlanning('Supprime Sport demain');
   check($('#plMessages .pl-confirm')&&(await checkDay()).events.some(e=>e.title==='Sport'),'Suppression avant accord');
   await waitUntil(()=>$('#toast').hidden,'fermeture de la confirmation d’annulation',9000);
   await capture('planning-dialogue');
   // J'intercale une modification manuelle et vérifie que l'accord initial est caduc.
   await add('Marche',day+'T15:00',day+'T15:45');
   check(shown('.pl-stale')&&$('.pl-confirm .pl-gold').disabled,'Ancien aperçu encore validable après modification');
   await capture('planning-apercu-expire');
   await askPlanning('Non');
   const conflict=await askPlanning('Ajoute Sport demain de 15 h à 16 h');
   check(conflict.includes('Conflit')&&(await checkDay()).events.filter(e=>e.title==='Sport').length===1,
     'Le créneau déjà pris a été remplacé ou dupliqué');
   await askPlanning('Supprime Sport demain');
   await askPlanning('  Oui, applique ces changements.  ');
   check(!$('#plMessages .pl-confirm')&&!(await checkDay()).events.some(e=>e.title==='Sport'),'Suppression non enregistrée');
   const exchange=await rpc('session',{thread:$('#plThreads').value});
   check(!exchange.draft&&exchange.turns.at(-1).input==='Oui, applique ces changements.',
     'Validation écrite réapparue comme brouillon ou remplacée dans le fil');
   click('#plFind');
   await waitUntil(()=>$('#plDialog[open] input[type=search]'),'champ de recherche');
   const search=$('#plDialog input[type=search]');
   search.value='Marche';click('#plDialog .primary');
   await waitUntil(()=>$('.pl-hit')?.textContent.includes('Marche'),'recherche d’un rendez-vous');
   search.value='Piano';search.dispatchEvent(new Event('input'));
   check(!$('.pl-hit'),'Résultat périmé après modification de la recherche');
   click('#plDialog .primary');
   await waitUntil(()=>$('.pl-list .pl-note')?.textContent.startsWith('0 '),'recherche sans résultat');
   click('#plDialog header button');
   flags.push('Changement manuel, aperçu périmé, conflit, confirmation relue et recherche vérifiée');
   click('#plNew');
   await waitUntil(()=>$('#plMessages .pl-welcome'),'nouveau fil');
   await selectMonday();
   flags.push('Dialogue local · création, référence, décalage, aperçu et confirmation écrite dans le vrai calendrier');
   await view('day');
   await waitUntil(()=>$('#toast').hidden,'fermeture de la confirmation d’annulation',9000);
   for(const [w,h,z] of [[1150,760,1.5],[660,490,1],[660,490,1.5]]){
     const name=w===660&&z===1.5?'660-150':String(w);
     await viewport(w,h,z);
     visible('#plBack','#plToggle','#plAdd','#plPlan','#plBody','#plDate','#plViews [data-view=tasks]');
     check(!shown('#plMic')&&$('#plBody').clientHeight>0,'Conversation superposée à l’agenda compact');
     await capture('planning-agenda-'+name);click('#plToggle');
     await waitUntil(()=>shown('#plMic'),'conversation compacte');
     visible('#plBack','#plToggle','#plInput','#plMic','#plSend');
     check(!shown('#plBody')&&$('#plMic').getAttribute('aria-pressed')!=='true','Agenda superposé ou micro actif');
     await capture('planning-conversation-'+name);
     if(z===1.5){
       const accessible=selector=>{
         const node=$(selector),r=node.getBoundingClientRect();
         check(node.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2)),'Contrôle recouvert · '+selector)
       };
       const alerts=['a','b','c'].map((id,i)=>({id,type:'bubble',title:'Atelier à '+(10+i)+' h',message:'Dans 15 minutes.'}));
       window.issouEvent({type:'planningTick',alerts});
       await waitUntil(()=>shown('.pl-alert'),'bulle de rappel');
       check($$('.pl-alert').length===1,'Rappels empilés sur la saisie');
       accessible('#plInput');accessible('#plMic');accessible('#plSend');
       await capture('planning-rappels-'+name);
       click('.pl-alert .pl-options button:last-child');
       await waitUntil(()=>shown('#plReply')&&!shown('.pl-alert'),'réponse au rappel');
       accessible('#plInput');accessible('#plMic');accessible('#plSend');
       check($('#plReply').textContent.includes('Atelier à 10 h'),'Mauvais rappel sélectionné');
       click('#plReply button');
       window.issouEvent({type:'planningTick',alerts:[],dismiss:alerts.map(a=>a.id)})
     }
     click('#plToggle');
     await waitUntil(()=>shown('#plBody'),'retour à l’agenda compact')
   }
   flags.push('Trois rappels simultanés simulés · réponse, micro et envoi accessibles à 150 %');
   click('#plBack');await waitUntil(()=>!active(),'retour au chat');
   check(!$('#app').inert&&input.value==='Brouillon du chat isolé'&&app.prefs.mode===originalMode&&app.prefs.web===web,
     'Retour au chat · brouillon ou préférences modifiés');
   // J'injecte le message que la fenêtre reçoit après un clic Windows.
   // Aucun rappel système ni son ne sont produits pendant cette vérification.
   window.issouEvent({type:'planningTick',alerts:[],openId:'notification-de-test'});
   await waitUntil(()=>active()&&$('#plDialog').open&&$('#plDialog h2').textContent.includes('notifications'),
     'ouverture du centre de notifications depuis le chat');
   await capture('planning-notifications');
   click('#plDialog header button');
   await selectMonday();
   check($('#plBody .pl-event')?.textContent.includes(meeting),'Rendez-vous perdu après réouverture');
   window.Planning.close();
   flags.push('Planning local · vues côte à côte et compactes, zoom 150 %, 660 × 490, brouillons et réouverture par notification simulée')
 }
 async function checkChat(){
   if(window.diagnostic==='planning'){
     await waitUntil(()=>app.ready&&document.readyState==='complete','initialisation du planning');
     return checkPlanning()
   }
   await waitUntil(()=>app.ready&&app.models.length>0&&document.readyState==='complete','initialisation');
   if(window.diagnostic==='answer-now')return checkAnswerNow();
   if(window.diagnostic==='gm')return checkGM();
   if(window.diagnostic==='gm-speed')return checkDashboardSpeed();
   if(window.diagnostic==='layout'||window.diagnostic==='scene')await checkMotion();
   if(window.diagnostic==='scene')return checkActivity(true);
   if(window.diagnostic==='ide')return checkIde();
   if(window.diagnostic==='memory')return checkMemory();
   if(window.diagnostic==='memory-report')return checkMemory(true);
   if(window.diagnostic==='benchmark')return benchmark();
   if(window.diagnostic==='screw')return checkScrew();
   input.value='Brouillon d’été · 17 × 6';input.dispatchEvent(new Event('input'));
   for(const name of ['chat','work','dev']){
     $('#modes [data-mode='+name+']').click();await pause(350);
     for(const enabled of [false,true]){
       if(Boolean(app.prefs.thinking)!==enabled)$('#thinking').click();
       const route=name==='chat'?'single':enabled?'team':'direct';
       check($('#thinking').dataset.route===route,'Sélection multi-agents incorrecte · '+name);
     }
     check(input.value.includes('été'),'brouillon de mode perdu');fit();
     await waitUntil(()=>$('#hero img')?.naturalWidth>0,'panorama absent');
     await capture(name);
   }
   flags.push('Trois modes et brouillon, six combinaisons de raisonnement et de rôles');
   const links=event('connections');$('#links').click();const availableEditors=await links;
   check(typeof availableEditors.editors.Blender==='object'&&typeof availableEditors.editors.Unreal==='object','liste des éditeurs absente');
   check(modal.open&&$$('.editors .connector').length===2,'panneau 3D absent');await capture('connexions');
   if($('.studio')){
     $('.studio').click();check(app.connection==='atelier'&&$('#web').disabled,'atelier non isolé');
     $('#tags .tag').click();check(!app.connection&&!$('#web').disabled,'sortie de l’atelier impossible');
   }else modal.close();
   check(input.value.includes('été'),'brouillon perdu dans le sélecteur 3D');flags.push('Sélecteur 3D et déconnexion');
   setMode('work');input.value='';input.dispatchEvent(new Event('input'));
   const checkTools=()=>{
     fit();
     const tools=$('#box .tools');
     check(tools.scrollWidth<=tools.clientWidth+1&&$('#thinking').dataset.route==='team','Barre multi-agents trop large');
   };
   for(const zoom of [1.25,1.5]){
     send('viewport',{zoom,width:1150,height:760});await pause(600);checkTools();await capture('ech-'+Math.round(zoom*100));
   }
   send('viewport',{width:735,height:505});await pause(500);checkTools();await capture('petit');
   setMode('chat');app.prefs.thinking=false;updateButtons();
   send('viewport',{width:1290,height:820});await pause(550);
   await capture('accueil');preferences();await capture('parametres');
   if(window.diagnostic==='layout')await checkProfiles();
   modal.close();
   flags.push('Taille réduite, échelles et paramètres');
   if(window.diagnostic==='layout'){await checkActivity();await checkSources()}
   const record=event('history');send('sample');const initial=await record;
   const t=initial.turns[0];check(t.html.includes('<table>'),'tableau manquant');
   for(const format of ['md','html','pdf']){
      const finish=event('finished',72000);send('export',{id:t.id,format});
      const result=await finish;check(result.turn.files.some(f=>f.kind===format&&f.size>40),'Fichier '+format+' absent')
   }
   flags.push('Markdown, HTML, PDF et historique');
   await capture('rapport');
   const found=event('list');send('list',{query:'températures'});
   check((await found).items.length===1,'recherche de conversation');
   input.value='À retrouver après fermeture';storeDraft();const read=event('history');send('load',{thread:t.thread});
   check((await read).draft.includes('retrouver'),'brouillon perdu');
   await pause(150);
   check(scrollArea.scrollHeight>scrollArea.clientHeight+250,'rapport trop court pour contrôler le défilement');
   $('#messages').lastElementChild.scrollIntoView({block:'end'});
   const orb=$('#energy').getBoundingClientRect();
   check(Math.abs(orb.top+orb.height/2-innerHeight/2)<=1,'Le défilement du rapport a déplacé le fond ou la fenêtre');
   scrollArea.scrollTop=0;await waitUntil(()=>!$('#scroll').hidden,'flèche vers le bas absente');
   const fresh=event('history');$('#fresh').click();await fresh;await pause(150);
   check(!app.thread&&$('#scroll').hidden&&$('#scroll').getClientRects().length===0,'flèche sur le sélecteur de mode');
   const back=event('history');gotoThread(t.thread);await back;await pause(150);
   check($('#scroll').hidden&&input.value.includes('retrouver'),'flèche persistante ou brouillon perdu');
   flags.push('Retour à l’accueil depuis une longue conversation');
   if(['chat','complete'].includes(window.diagnostic)){
      let load=event('history');gotoThread('');await load;setMode('chat');
      if(app.prefs.web)$('#web').click();
      input.value='Combien font 17 × 6 ? Réponds uniquement par le nombre.';
      const end=event('finished',245000);submit();const answer=(await end).turn;
      check(answer.answer.includes('102'),'réponse 9B · '+answer.info);await capture('conversation');
      const started=event('started'),stopped=event('finished',20000);input.value='Raconte une longue histoire de panda.';submit();await started;await pause(550);submit();
      check((await stopped).turn.status==='cancelled','arrêt non pris en compte');flags.push('9B, streaming et annulation');
   }
   if(window.diagnostic==='chat')await checkLocalContext();
   if(window.diagnostic==='complete'){
      let load=event('history');gotoThread('');await load;setMode('work');
      app.prefs.web=true;app.prefs.thinking=true;app.formats=new Set(['pdf','html','md']);drawTags();updateButtons();
      const scope=new AbortController();
      let webPrompts=0;
      addEventListener('issou',({detail:e})=>{
        if(e.type==='permission'){
          if(e.kind==='web') webPrompts++;
          answerPermission(false);
        }
      },{signal:scope.signal});
      input.value='Recherche sur le web la hauteur de la tour Eiffel à Paris depuis la pose de la dernière antenne. Cite la source et réponds en moins de 100 mots.';
      let end=event('finished',230000);submit();const report=(await end).turn;
      check(webPrompts===0,'Demande de validation Web inattendue');
      check(report.multi_agent===true&&report.activity.some(e=>e.role==='Esclave 9 · Vérificateur final')&&report.activity.some(e=>e.role==='Esclave 8 · Rédacteur'),'Équipe Working absente');
      check(report.status==='done'&&report.answer.includes('330')&&report.sources.length>0&&report.files.length===3,'Working · '+report.info+' · '+report.answer.slice(0,320));
      await capture('recherche');flags.push('Working et Web · '+report.sources.length+' sources · '+report.status+' · '+report.files.length+' fichiers');
      openSourceList(report);await capture('sources');closeSourceList();
      // L’historique déclenche ensuite la lecture du projet associé au fil.
      // Comme dans l’éditeur, j’attends cette réponse avant l’envoi.
      load=event('history');
      const currentProject=event('workspace');
      gotoThread('');await load;setMode('dev');
      const workspace=await currentProject;
      check(workspace.op==='current'&&!workspace.error&&!workspace.project&&DevDesk.ready(),'Le nouveau fil Dev n’est pas prêt');
      app.prefs.web=false;app.prefs.thinking=false;updateButtons();
      input.value='Crée un petit programme Python qui convertit des degrés Celsius en Fahrenheit avec une fonction convertir(c) et des tests de zéro, du gel et d’une température négative. Utilise uniquement la bibliothèque standard et affiche des exemples.';
      end=event('finished',260000);submit();const project=(await end).turn;
      check(project.multi_agent===false&&project.activity.every(e=>e.role==='Issou.AI'),'Rôles inattendus en Dev direct');
      check(project.extra?.tested&&project.files.some(x=>x.kind==='zip'),'Dev · '+project.info+' · '+project.answer.slice(0,240));
      await capture('developpement');
      const code=project.files.findIndex(x=>x.name==='main.py');
      check(code>=0,'main.py absent');let view=event('preview');
      send('file',{id:project.id,index:code,op:'preview'});
      check((await view).text.includes('convertir'),'Point d’entrée du convertisseur absent');
      await capture('code');modal.close();
      let output=event('console',35000);
      runDialog(project);$('#modal .actions .primary').click();
      const example=(await output).output;
      check(example.includes('Code de sortie 0')&&(example.includes('32')||example.includes('-40')),'Exécution · '+example);
      await capture('console');modal.close();
      output=event('console',35000);send('python',{id:project.id,tests:true});
      const result=(await output).output;
      check(result.includes('Code de sortie 0')&&project.extra?.tested===true,'Tests · '+result);
      modal.close();scope.abort();
      flags.push('Dev, ZIP, aperçu, lancement et tests Python');
   }
 }
 window.addEventListener('error',e=>send('diagnostic',{ok:false,error:e.message+' · '+e.lineno,flags}));
 (async()=>{try{
    if(document.querySelector('#composerArea'))await checkChat();else await checkInstaller({event,capture,check,waitUntil,pause,flags});
    send('diagnostic',{ok:true,flags})
 }catch(e){send('diagnostic',{ok:false,error:String(e),flags})}})()
}
