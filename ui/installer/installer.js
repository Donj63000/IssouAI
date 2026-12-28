'use strict';
const story=[
 ['Salut, moi','c’est Issou.','Ton assistant IA local. J’ai pris le strict nécessaire.'],
 ['Choisis ton','modèle.',''],
 ['Tout rentre.','En théorie.',''],
 ['Ce pont tient','combien de Go ?',''],
 ['Je lui laisse','de l’avance.',''],
 ['J’aurais dû faire','deux voyages.',''],
 ['Je vois le labo.','Enfin.',''],
 ['Attends,','je recompte.',''],
 ['C’était bien le','câble bleu ?',''],
 ['Ça y est.','Je pense !','']
];
// L’installateur démarre animé. Le bouton pilote uniquement cette fenêtre.
const wizard={info:null,model:null,maintenance:null,checkingUpdate:false,busy:false,reduce:false,frame:null,version:'',scene:1};
function panel(name){
 for(const div of $$('#deck>div'))div.hidden=div.id!==name;
}
function atmosphere(){
 if(wizard.frame!==null)cancelAnimationFrame(wizard.frame);
 wizard.frame=null;
 const canvas=$('#view canvas');canvas.width=canvas.clientWidth;canvas.height=canvas.clientHeight;
 const context=canvas.getContext('2d');const w=canvas.width,h=canvas.height;
 if(wizard.reduce||document.hidden||!context||!w||!h)return;
 const cold=wizard.scene>=8;
 const particles=Array.from({length:27},(_,i)=>({x:Math.random()*w,y:Math.random()*h,z:Math.random(),t:i*1.94}));
 let last=0;
 function step(now){
   wizard.frame=requestAnimationFrame(step);
   if(now-last<45)return;last=now;
   context.clearRect(0,0,w,h);const t=now/1000;
   for(const p of particles){
     const x=cold?p.x+9*Math.sin(p.t+t*.7):w-(p.x+t*(23+p.z*39))%w;
     const y=cold?h-(p.y+t*(26+p.z*15))%h:(p.y+14*Math.sin(t+p.t)+t*(6+16*p.z)+h)%h;
     if(x<w*.46&&y<h*.6)continue;
     context.globalAlpha=(.4+.34*Math.sin(1.3*t+p.t))*p.z;
     context.fillStyle=cold?(p.z>.7?'#8efadf':'#eea1ff'):(p.z>.7?'#f46b24':'#ffce67');
     context.beginPath();context.ellipse(x,y,(cold?2:5)*p.z+.4,1.3*p.z+.6,cold?0:p.t+t*.8,0,Math.PI*2);context.fill();
   }
 }
 wizard.frame=requestAnimationFrame(step)
}
function scene(n,[a,b,c]=story[n-1]){
 const pic=$('#scene');wizard.scene=n;
 if(pic.getAttribute('src')!=='/scene'+n+'.jpg'){
    pic.style.animation='none';pic.src='/scene'+n+'.jpg';void pic.offsetWidth;pic.style.animation=''
 }
 $('#adventure').dataset.scene=n;document.body.classList.toggle('lab',n>=8);
 $('#lineA').textContent=a;$('#lineB').textContent=b;$('#subtitle').textContent=c;$('#subtitle').hidden=!c;
 atmosphere()
}
function maintenance(m){
 wizard.maintenance=m;wizard.info=null;wizard.model=null;wizard.busy=false;wizard.checkingUpdate=false;
 const update=m.status==='update';
 const title={
   update:['Mise à jour','disponible.'],
   current:['Tout est','à jour.'],
   newer:['Tu as pris','de l’avance.'],
   unknown:['Version','inconnue.']
 }[m.status]||['Version','inconnue.'];
 const subtitle=m.canRemove===false?'Impossible de vérifier l’origine des fichiers. La désinstallation est désactivée.':
   m.status==='newer'?'Ta version est plus récente que celle de cet installateur.':
   m.status==='unknown'?'Cet installateur ne peut pas comparer les deux versions.':
   'Tes conversations et tes projets restent sur ce PC.';
 scene(10,[...title,subtitle]);panel('maintenance');
 // Plusieurs éditions bêta peuvent partager le même numéro public.
 const showEdition=m.installedVersion===wizard.version&&m.status!=='current';
 const label=(version,edition)=>showEdition&&edition?edition:version;
 const installed=label(m.installedVersion,m.installedEdition)||'Version non identifiée';
 $('#versions').textContent=update?installed+' → '+label(wizard.version,m.edition):'Installée · '+installed;
 $('#location span').textContent=m.dir;$('#location').title=m.dir;
 $('#update').hidden=!update;$('#update').disabled=false;
 $('#quit').classList.toggle('primary',!update);$('#quit').classList.toggle('secondary',update);
 $('#remove').disabled=m.canRemove===false;
}
function selectModel(model){
 const i=wizard.info;wizard.model=model;
 const size=model.borrow?0:model.need;
 const space=size+i.margin;
 const diagnostic=!!i.pilot&&!model.borrow;
 const blocked=i.disk<space||!i.package||i.profileMissing>0||diagnostic;
 $('#install').disabled=blocked;
 $('#need').classList.toggle('warning',blocked);
 $('#need').textContent=diagnostic?'Diagnostic isolé · aucun téléchargement autorisé.':
   !i.package?'Compilation de développement sans paquet.':
   i.profileMissing>0?'Il manque '+humanSize(i.profileMissing)+' sur le disque du profil Windows.':
   i.disk<space?'Il manque '+humanSize(space-i.disk)+' sur ce disque.':
   model.borrow?'Déjà présent · lecture seule, sans copie':
   size?humanSize(size)+' à télécharger depuis Hugging Face':'Modèle présent · contrôle avant utilisation';
}
function review(){
 const i=wizard.info;if(!i)return;
 wizard.busy=false;scene(2);panel('review');
 const ram=n=>(n/1073741824).toFixed(0)+' Go';
 $('#machine').textContent=i.card+(i.video?' · '+ram(i.video)+' vidéo':'')+'   /   '+ram(i.ram)+' de RAM   /   '+humanSize(i.disk)+' libres';
 const choices=$('#models');choices.replaceChildren();
 const use={light:'Réponses rapides',small:'Usage quotidien',large:'Code et analyse'};
 for(const model of i.models){
   const card=el('label','model');
   const radio=el('input');radio.type='radio';radio.name='model';radio.value=model.id;
   radio.checked=model===wizard.model;
   radio.onchange=()=>{if(radio.checked)selectModel(model)};
   card.append(radio,el('strong','',model.name),el('span','',humanSize(model.size)+' · '+(use[model.id]||'Modèle local')));
   if(model.id===i.suggested&&!i.pilot)card.append(el('small','',wizard.maintenance?'Présélection':'Conseillé'));
   choices.append(card);
 }
 $('#folder span').textContent=i.dir;$('#folder').title=i.dir;
 $('#folder').disabled=!!(i.pilot||wizard.maintenance);$('#back').hidden=!wizard.maintenance;
 const action=wizard.maintenance?'Mettre à jour et ouvrir':i.pilot?'Tester le paquet':'Installer et ouvrir';
 $('#install').replaceChildren(document.createTextNode(action),icon('arrow'));
 selectModel(wizard.model)
}
function progress(e){
 wizard.busy=true;panel('progress');if(wizard.scene!==e.scene)scene(e.scene);
 $('#task').textContent=e.title;const bar=$('#rail');
 bar.classList.toggle('busy',!e.total);const percent=e.total?Math.min(100,Math.floor(100*e.done/e.total)):0;
 if(e.total){bar.setAttribute('aria-valuenow',percent);$('#rail div').style.width=percent+'%'}
 else bar.removeAttribute('aria-valuenow');
 $('#percent').textContent=e.total?percent+' %':'';
 $('#metric').textContent=e.total?(humanSize(e.done)+' sur '+humanSize(e.total)+(e.rate?'    •    '+humanSize(e.rate)+'/s':e.check?'    •    SHA-256':'')):e.detail||'';
 $('#pause').hidden=![4,5,6,7,8].includes(e.scene);
}
function startInstall(){
 if(wizard.busy||!wizard.info||!wizard.model||$('#install').disabled)return;
 if(wizard.maintenance&&wizard.maintenance.status!=='update')return;
 $('#pause').disabled=false;
 progress({scene:3,title:'Préparation du dossier',detail:'Contrôle de l’espace libre'});
 send(wizard.maintenance?'update':'install',{borrow:!!wizard.model.borrow,model:wizard.model.id,shortcut:$('#shortcut').checked})
}
function issue(reason,text){
 wizard.busy=false;wizard.checkingUpdate=false;panel('issue');$('#cause').textContent=reason;$('#why').textContent=text;
 $('#resume').hidden=!wizard.info;$('#pause').disabled=false;
}
function setupEvent(e){
 switch(e.type){
   case 'voiceStatus':
     $('#voiceInput').textContent='Dictée · '+(e.input?e.inputName:'Reconnaissance française absente');
     $('#voiceOutput').textContent='Lecture · '+(e.output?e.outputName:'Voix française absente');
     $('#voiceHelp').textContent=e.help;
     break;
   case 'welcome':
     wizard.version=e.version;$('#edition').textContent=e.version;panel('start');
     if(!e.pilot&&e.maintenance)maintenance(e.maintenance);
     else if(!e.pilot)send('inspect');
     break;
   case 'inspection':{
     const m=e.pilot?null:e.maintenance;
     const previous=wizard.maintenance;
     const updating=wizard.checkingUpdate&&m?.status==='update'&&m.dir===previous?.dir
       &&m.installedEdition===previous.installedEdition&&m.installedVersion===previous.installedVersion;
     wizard.checkingUpdate=false;
     if(m&&!updating){maintenance(m);break}
     wizard.maintenance=m;wizard.info=null;wizard.model=null;
     if(!e.models?.length){issue('Modèle indisponible','Aucun modèle n’est disponible pour cette installation.');break}
     wizard.info=e;wizard.model=e.models.find(model=>model.id===e.suggested)||e.models[0];
     review();
     break
   }
   case 'progress':progress(e);break;
   case 'paused':issue('Petite pause au refuge.','Les octets reçus sont conservés. Tu peux reprendre maintenant ou rouvrir l’installateur plus tard.');break;
   case 'failed':case 'error':issue('Installation interrompue',e.message);break;
   case 'installed':{
     wizard.busy=false;scene(10);panel('finish');
     if(!e.pilot && (!e.summary.ouverture||e.summary.essais?.length!==3||!e.summary.essais.every(t=>t.valide===true))){
       issue('Ouverture non confirmée','Les trois essais et la fenêtre du chat doivent être confirmés.');break
     }
     $('#outcome').textContent=e.summary.modele+(e.pilot?' · Essai isolé':' · Issou.AI est ouvert.');
     $('#details').textContent=e.summary.carte+' · '+(e.summary.nettoyage||e.summary.rapport||'Les trois réponses sont vérifiées.');
     $('#launch').disabled=!!e.pilot;
     if(!e.pilot&&!e.summary.nettoyage&&!e.summary.rapport)setTimeout(()=>send('close'),1200);
     break
   }
   case 'removed':
     wizard.info=null;wizard.model=null;wizard.maintenance=null;wizard.checkingUpdate=false;
     $('#intro').textContent='Issou.AI est désinstallé.';$('#subintro').textContent='Tes conversations et projets sont conservés.';
     $('#inspect').replaceChildren(document.createTextNode('Réinstaller'),icon('arrow'));panel('start');scene(1);break;
 }
}
window.issouEvent=e=>{setupEvent(e);dispatchEvent(new CustomEvent('issou',{detail:e}))};
windowChrome();
$('#inspect').onclick=()=>send('inspect');
$('#checkVoice').onclick=$('#refreshVoice').onclick=()=>{
 const dialog=$('#voiceInfo');
 if(!dialog.open)dialog.showModal();
 $('#voiceInput').textContent='Vérification des composants Windows…';
 $('#voiceOutput').textContent=$('#voiceHelp').textContent='';
 send('voiceStatus');
};
$('#folder').onclick=()=>send('choose');
$('#update').onclick=()=>{
 if(wizard.maintenance?.status!=='update'||wizard.checkingUpdate||wizard.info)return;
 wizard.checkingUpdate=true;$('#update').disabled=true;$('#remove').disabled=true;send('inspect')
};
$('#back').onclick=()=>maintenance(wizard.maintenance);
$('#remove').onclick=()=>{
 // Windows demande confirmation pour le logiciel, puis séparément pour les modèles.
 if(wizard.maintenance&&wizard.maintenance.canRemove!==false&&!wizard.checkingUpdate&&!wizard.info)send('remove')
};
$('#quit').onclick=()=>send('close');
$('#install').onclick=startInstall;$('#resume').onclick=startInstall;
$('#options').onclick=()=>wizard.maintenance?maintenance(wizard.maintenance):send('inspect');
$('#pause').onclick=()=>{$('#pause').disabled=true;send('pause')};
$('#launch').onclick=()=>send('close');$('#report').onclick=()=>send('evidence');
function motionChoice(){
 const control=$('#motion');
 document.body.classList.toggle('reduce',wizard.reduce);
 control.replaceChildren(icon(wizard.reduce?'play':'pause'));
 control.title=wizard.reduce?'Réactiver les animations':'Mettre les animations en pause';
 control.setAttribute('aria-label',control.title);
 atmosphere()
}
$('#motion').onclick=()=>{wizard.reduce=!wizard.reduce;motionChoice()};motionChoice();
addEventListener('resize',atmosphere);document.addEventListener('visibilitychange',atmosphere);send('ready');
async function checkInstaller({event,capture,check,waitUntil,pause,flags}){
 await waitUntil(()=>wizard.version,'initialisation');
 const motion=$('#motion');
 const animated=()=>!wizard.reduce&&!document.body.classList.contains('reduce')&&
   getComputedStyle($('#scene')).animationName==='swap'&&
   (document.hidden||wizard.frame!==null);
 check(animated(),'Animations absentes à l’ouverture');
 motion.click();
 check(wizard.reduce&&document.body.classList.contains('reduce')&&wizard.frame===null&&
   getComputedStyle($('#scene')).animationName==='none'&&motion.getAttribute('aria-label')==='Réactiver les animations',
   'Pause des animations incomplète');
 motion.click();
 check(animated()&&motion.getAttribute('aria-label')==='Mettre les animations en pause','Animations non réactivées');
 flags.push('Animations actives par défaut, pause et reprise');
 await capture('bienvenue');const response=event('inspection');$('#inspect').click();const info=await response;
 await capture('inspection');check(info.disk>0&&info.ram>0,'fiche machine');
 flags.push('Accueil et matériel');
 const voiceCheck=event('voiceStatus');$('#checkVoice').click();
 const voice=await voiceCheck;
 check($('#voiceInfo').open&&typeof voice.input==='boolean'&&typeof voice.output==='boolean'
    &&$('#voiceHelp').textContent===voice.help&&!!voice.help,'Contrôle de la voix locale');
 $('#voiceInfo').close();
 flags.push('Détection de la voix française sans ouverture du microphone');
 if(window.diagnostic==='pilot'){
   check(wizard.model?.borrow&&!$('#install').disabled,'Le modèle local manque ou le paquet est indisponible.');
   const done=Promise.race([event('installed',425000),event('failed',425000).then(e=>{throw new Error(e.message)})]);
   $('#install').click();const complete=await done;
   check(complete.summary.essais.length===3&&complete.summary.essais.every(t=>t.valide===true),'trois échanges non validés');
   check(!complete.summary.ouverture,'Un pilote ne valide pas le lancement Windows');
   flags.push('Paquet + 9B + trois réponses + raccourci isolé');await capture('pilote');
   return
 }
 for(const id of ['large','small','light']){
   const radio=$('#models input[value="'+id+'"]');
   check(radio,'Modèle absent · '+id);
   radio.click();
   check(radio.checked&&wizard.model.id===id,'Choix non transmis · '+id)
 }
 // Je simule seulement l’affichage du menu. Aucune commande native de maintenance n’est envoyée.
 const existing={dir:'C:\\Applications\\IssouAI',installedVersion:'V0.1.0 bêta',status:'update',canRemove:true};
 maintenance(existing);
 check(!$('#update').hidden&&!$('#remove').disabled&&!$('#maintenance').hidden,'Maintenance incomplète');
 await capture('maquette-mise-a-jour');
 maintenance({...existing,status:'current',installedVersion:wizard.version});
 check($('#update').hidden&&!$('#remove').disabled,'Mise à jour proposée à tort');
 setupEvent(info);flags.push('Trois modèles et menu de maintenance');
 for(const i of [3,4,5,6,7,8,9]){
   progress({scene:i,done:[0,0,0,0,570,6100,10600,15410,9200,0][i]*1e6,total:i===3||i===9?0:16564259744,rate:i===8?0:42000000,check:i===8,
     title:i===3?'Préparation du dossier':i===8?'Vérification du modèle':i===9?'Essai de l’intelligence locale':'Téléchargement de Qwen 3.8 27B',
     detail:'Diagnostic d’affichage · données simulées'});
   await waitUntil(()=>$('#scene').complete&&$('#scene').naturalWidth,'scène '+i);
   check($('#lineB').getBoundingClientRect().right<innerWidth*.62,'texte trop large · '+i);
   if([6,9].includes(i))await capture('maquette-'+i);
 }
 setupEvent({type:'installed',pilot:true,summary:{modele:'Modèle de démonstration',carte:'Diagnostic d’affichage',essais:[]}});
 await capture('maquette-fin');flags.push('Dix scènes isolées');
 send('viewport',{zoom:1.5,width:1120,height:756});await pause(400);review();
 check($('#install').getBoundingClientRect().bottom<innerHeight,'bouton trop bas');
 check($$('#models .model').every(el=>el.scrollWidth<=el.clientWidth+1),'Texte d’un modèle hors cadre');
 await capture('ech-150');issue('Fichier corrompu','Le fichier reçu ne correspond pas à son empreinte. Vérifie la connexion puis réessaie.');
 await capture('erreur');flags.push('Erreurs et zoom')
}
