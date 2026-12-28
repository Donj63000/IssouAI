'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');

// Je teste les vrais gestionnaires de la vue sans charger WebView2,
// sans moteur IA et sans appeler le micro ni les haut-parleurs.
function node(tag){
 return {tag,children:[],textContent:'',className:'',checked:false,hidden:false,
  append(...items){for(const item of items){item.parent=this;this.children.push(item)}},
  prepend(item){item.parent=this;this.children.unshift(item)},
  get firstChild(){return this.children[0]},
  remove(){this.parent.children=this.parent.children.filter(x=>x!==this)},
  setAttribute(name,value){this[name]=value},
  showModal(){this.open=true},close(){this.open=false;this.onclose()},focus(){this.focused=true},
  set innerHTML(_){assert.fail('Un champ du planning a été interprété comme du HTML.')}
 };
}
function descendants(root){
 return [root,...root.children.flatMap(descendants)];
}
function view(name,initial,options={}){
 const document={body:node('body'),createElement:node,createElementNS:(_,tag)=>node(tag)};
 const source=file=>readFileSync(join(__dirname,file),'utf8')+'\n';
 const forms=vm.runInNewContext(source('../shared/common.js')+source('planning-forms.js')+'PlanningForms',{document});
 const saved=[], calls=[];
 const ctx={day:'2032-03-01',revision:2,events:[],tasks:[],stopVoice:options.stopVoice,settings:{
  dayStart:'08:00',dayEnd:'20:00',days:[1,3,7],defaultReminders:[],quiet:true,quietStart:'22:00',quietEnd:'07:00',
  windows:true,private:true,fallback:true,sound:true,volume:70,morning:'08:00',evening:'20:00',...options.settings},
  save:async (changes,revision)=>{
   if(revision!==ctx.revision)throw Error('L’agenda a changé.');
   saved.push(JSON.parse(JSON.stringify(changes)));
   await options.save?.();
  },
  rpc:async(op,args={})=>{
   calls.push([op,JSON.parse(JSON.stringify(args))]);
   return {input:false,output:true,outputName:'Hortense',help:'Installer le français.'};
  }
 };
 const dialog=forms[name](ctx,initial);
 const lookup=predicate=>descendants(dialog).filter(predicate);
 const control=(name,index=0)=>{
  const label=lookup(n=>n.tag==='label'&&n.children.some(c=>c.textContent===name))[index];
  assert.ok(label,name);
  return label.children.find(c=>c.tag!=='span');
 };
 const button=name=>lookup(n=>n['aria-label']===name)[0];
 const save=()=>dialog.firstChild.onsubmit({preventDefault(){}});
 const error=()=>lookup(n=>n.role==='alert')[0].textContent;
 return {control,button,save,error,saved,calls,dialog,lookup,ctx};
}

test('Une modification concurrente du planning ne peut pas être écrasée par une ancienne fiche',async()=>{
 const v=view('event');
 v.control('Titre').value='Rendez-vous à conserver';
 v.ctx.revision++;
 await v.save();
 assert.match(v.error(),/agenda a changé/);
 assert.equal(v.dialog.open,true);
 assert.equal(v.control('Titre').value,'Rendez-vous à conserver');
 assert.deepEqual(v.saved,[])
});

test('création sans réseau, rappel par défaut et déplacement de nuit avec durée préservée',async()=>{
 const v=view('event',undefined,{settings:{defaultReminders:[{type:'alarm',minutes:30}]}});
 v.control('Titre').value='  <img> Nuit  ';
 assert.equal(v.control('Début').value,'2032-03-01T09:00');
 assert.equal(v.control('Mode').value,'alarm');
 const start=v.control('Début');
 start.value='2032-02-29T23:30';
 start.onchange();
 assert.equal(v.control('Fin').value,'2032-03-01T00:30');
 await v.save();
 assert.equal(v.dialog.open,false);
 assert.deepEqual(v.saved[0],[{action:'save',scope:'all',event:{
  id:'',title:'<img> Nuit',start:'2032-02-29T23:30',end:'2032-03-01T00:30',
  kind:'fixed',locked:false,location:'',notes:'',repeat:'none',until:'',reminders:[{type:'alarm',minutes:30}]
 }}]);
 assert.deepEqual(v.calls,[]);
});
test('rappels cumulés sur trois canaux, heure fixe la veille et délai libre en heures',async()=>{
 const v=view('event',{title:'Réunion'});
 for(let i=0;i<3;i++)v.button('Ajouter un rappel').onclick();
 v.control('Mode',1).value='alarm';
 v.control('Quand',1).value='eve';
 v.control('Heure la veille',1).value='19:25';
 v.control('Mode',2).value='windows';
 v.control('Quand',2).value='custom';
 v.control('Délai avant',2).value='11';
 v.control('Unité',2).value='60';
 v.control('Début').oninput();
 const info=v.lookup(n=>n.tag==='small').map(x=>x.textContent).join(' ');
 assert.match(info,/01\/03\/2032 à 08:45/);
 assert.match(info,/29\/02\/2032 à 19:25/);
 assert.match(info,/29\/02\/2032 à 22:00/);
 assert.equal(v.control('Délai avant',2).max,'720');
 await v.save();
 assert.deepEqual(v.saved[0][0].event.reminders,[
  {type:'bubble',minutes:15},{type:'alarm',minutes:1440,time:'19:25'},{type:'windows',minutes:660}
 ]);
});
test('passage à l’heure d’été, le délai de 24 h et l’heure fixe de la veille divergent',()=>{
 const previous=process.env.TZ;
 try{
  process.env.TZ='Europe/Paris';
  const v=view('event',{start:'2032-03-28T07:00',reminders:[
   {type:'bubble',minutes:1440},{type:'bubble',minutes:1440,time:'07:00'}
  ]});
  const info=()=>v.lookup(n=>n.tag==='small').map(x=>x.textContent).join(' ');
  assert.match(info(),/27\/03\/2032 à 06:00/);
  assert.match(info(),/27\/03\/2032 à 07:00/);
  v.control('Début').value='2032-03-29T07:00';
  v.control('Heure la veille',1).value='02:30';
  v.control('Début').oninput();
  assert.match(info(),/28\/03\/2032 à 03:00/);
 }finally{
  if(previous===undefined)delete process.env.TZ;
  else process.env.TZ=previous;
 }
});
test('ajouts successifs distincts, doublon manuel refusé, retrait et plafond de 24 rappels',async()=>{
 const v=view('task',{title:'Écrire'});
 const add=v.button('Ajouter un rappel');
 for(let i=0;i<24;i++)add.onclick();
 assert.equal(add.disabled,true);
 assert.equal(v.control('Quand').value,'15');
 assert.equal(v.control('Quand',1).value,'30');
 v.control('Quand',1).value='15';
 await v.save();
 assert.match(v.error(),/identiques/);
 assert.equal(v.saved.length,0);
 assert.equal(v.dialog.open,true);
 for(let i=0;i<24;i++)v.button('Retirer ce rappel').onclick();
 assert.equal(add.disabled,false);
 await v.save();
 assert.deepEqual(v.saved[0][0].task.reminders,[]);
});
test('les rappels sans échéance et les tâches terminées indiquent leur état réel',()=>{
 const v=view('task',{title:'Révision',reminders:[{type:'alarm',minutes:15}]});
 const warnings=()=>v.lookup(n=>n.role==='status'&&!n.hidden).map(n=>n.textContent).join(' ');
 assert.match(warnings(),/en attente/);
 const due=v.control('Échéance (facultative)');
 due.value='2032-03-20';due.oninput();
 assert.equal(warnings(),'');
 const done=v.control('Tâche terminée');
 done.checked=true;done.onchange();
 assert.match(warnings(),/suspendus/);
});
test('l’aperçu signale la plage silencieuse, les notifications coupées et le son à zéro',()=>{
 const v=view('event',{title:'Train',start:'2032-03-02T07:15',reminders:[
  {type:'alarm',minutes:15},{type:'windows',minutes:16},{type:'bubble',minutes:555}
 ]},{settings:{volume:0,windows:false}});
 const warnings=()=>v.lookup(n=>n.role==='status'&&!n.hidden).map(n=>n.textContent);
 assert.match(warnings()[0],/Son des rappels coupé/);
 assert.match(warnings()[1],/silencieuses/);
 assert.match(warnings()[2],/silencieuses/);
 v.control('Début').value='2032-03-02T07:16';
 v.control('Début').oninput();
 assert.match(warnings()[1],/Windows désactivées/);
});
test('désactiver le silence après avoir effacé une heure conserve des horaires valides',async()=>{
 const v=view('settings',undefined,{settings:{morning:'06:00',evening:'22:00'}});
 const quiet=v.control('Activer les heures silencieuses');
 const visible=()=>v.lookup(n=>n.role==='status'&&!n.hidden).map(n=>n.textContent).join(' ');
 assert.match(visible(),/Résumé du matin.*Bilan du soir/);
 v.control('Silence à partir de').value='';
 quiet.checked=false;quiet.onchange();
 assert.doesNotMatch(visible(),/pendant les heures/);
 await v.save();
 assert.equal(v.saved[0][0].settings.quiet,false);
 assert.equal(v.saved[0][0].settings.quietStart,'22:00');
});
const series={id:'a',title:'Visite',occurrence:'2032-03-01',repeat:'weekly',until:'2032-06-01',locked:true};
test('modifier une occurrence conserve la référence et la récurrence',async()=>{
 const v=view('event',series);
 assert.equal(v.control('Répéter').disabled,true);
 v.control('Titre').value='Visite reportée';
 v.control('Début').value='2032-03-03T11:00';
 v.control('Début').onchange();
 await v.save();
 const {event,scope}=v.saved[0][0];
 assert.equal(scope,'one');
 assert.equal(event.occurrence,'2032-03-01');
 assert.equal(event.repeat,'weekly');
 assert.equal(event.until,'2032-06-01');
 assert.equal(event.locked,true);
});
test('suppression de la suite confirmée, Échap revient à l’édition',async()=>{
 const v=view('event',series);
 const scope=v.control('Appliquer les changements à');
 scope.value='following';
 scope.onchange();
 assert.equal(v.control('Répéter').disabled,false);
 v.button('Supprimer').onclick();
 assert.match(v.lookup(n=>n.tag==='p')[0].textContent,/Supprimer cette occurrence et les suivantes de « Visite »/);
 await v.save();
 assert.equal(v.saved.length,0);
 let prevented=false;
 v.dialog.oncancel({preventDefault(){prevented=true}});
 assert.equal(prevented,true);
 assert.equal(v.dialog.open,true);
 v.button('Supprimer').onclick();
 await v.button('Confirmer la suppression').onclick();
 assert.deepEqual(v.saved[0],[{action:'delete',id:'a',occurrence:'2032-03-01',scope:'following'}]);
});
test('une erreur de validation ou de sauvegarde laisse la saisie intacte',async()=>{
 let refused=true;
 const v=view('event',{id:'a',taskId:'b',kind:'task'},{save:()=>{if(refused)throw Error('Conflit de révision')}});
 v.control('Titre').value=' ';
 await v.save();
 assert.match(v.error(),/titre/);
 v.control('Titre').value='Préparation';
 v.control('Fin').value=v.control('Début').value;
 await v.save();
 assert.match(v.error(),/fin doit suivre/);
 assert.equal(v.saved.length,0);
 v.control('Fin').value='2032-03-01T10:00';
 await v.save();
 assert.equal(v.error(),'Conflit de révision');
 assert.equal(v.dialog.open,true);
 assert.equal(v.control('Titre').value,'Préparation');
 assert.equal(v.control('Répéter').disabled,true);
 refused=false;
 await v.save();
 assert.equal(v.saved[1][0].event.taskId,'b');
 assert.equal(v.dialog.open,false);
});
test('avancement et fractionnement cohérents, double validation sans doublon',async()=>{
 const v=view('task',{id:'abc',title:'Devis',minutes:120,due:'2032-03-01',priority:3,completedMinutes:50,minBlock:150,
  project:'Client',reminders:[{type:'bubble',minutes:60}]});
 await v.save();
 assert.match(v.error(),/durée totale/);
 assert.equal(v.saved.length,0);
 assert.ok(v.lookup(n=>n.textContent.includes('01/03/2032 à 19:00')).length);
 v.control('Bloc minimum (min)').value='30';
 await Promise.all([v.save(),v.save()]);
 assert.equal(v.saved.length,1);
 const {action,task}=v.saved[0][0];
 assert.equal(action,'task');
 assert.equal(task.completedMinutes,50);
 assert.equal(task.priority,3);
 assert.equal(task.minBlock,30);
});
test('réglages de nuit, voix et confidentialité, contrôle local uniquement sur demande',async()=>{
 let stopped=false;
 const v=view('settings',undefined,{stopVoice:()=>{stopped=true}});
 assert.equal(stopped,true);
 assert.deepEqual(v.calls,[]);
 v.control('Début').value='21:00';
 v.control('Fin').value='06:00';
 v.control('Mer').checked=false;
 v.control('Bilan du soir').value='';
 v.control('Autoriser les notifications Windows').checked=false;
 v.control('Autoriser les notifications Windows').onchange();
 assert.equal(v.control('Masquer les détails dans les notifications Windows').disabled,true);
 v.control('Volume des rappels et de la voix · 70 %').value='23';
 v.control('Débit de la voix · normal').value='-2';
 await v.button('Essayer le son').onclick();
 await v.button('Vérifier la voix locale').onclick();
 assert.deepEqual(v.calls,[['previewSound',{volume:23}],['voiceStatus',{}]]);
 assert.ok(v.lookup(n=>n.role==='status'&&/indisponible.*Hortense.*Installer le français/.test(n.textContent)).length);
 await v.save();
 const {action,settings}=v.saved[0][0];
 assert.equal(action,'settings');
 assert.deepEqual(settings,{
  dayStart:'21:00',dayEnd:'06:00',days:[1,7],morning:'08:00',evening:'',defaultReminders:[],
  windows:false,private:true,fallback:true,quiet:true,quietStart:'22:00',quietEnd:'07:00',
  sound:true,volume:23,readAloud:true,speechRate:-2
 });
});
