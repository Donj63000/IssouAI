'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const vm=require('node:vm');
const ProfilePanel=require('./preferences.js');
const source=readFileSync(require.resolve('./gm.js'),'utf8');
const flush=()=>new Promise(resolve=>setImmediate(resolve));
const limits={webDepth:'auto',webQueries:8,webSources:24,webSeconds:90,memoryPassages:0,
 chatCycle:14,chatTotal:14,workCycle:14,workTotal:28,devCycle:20,devTotal:72};
const tuning={context:0,cpu:false,device:'',threads:6,batch:256,ubatch:128,reserveMib:0,idleMinutes:6,
 chatTokens:0,workTokens:0,devTokens:0,reasoningTokens:0,temperature:0.45,topP:0.92,topK:32,repeatPenalty:1.08};
function state(){
 return {model:'large',revision:4,active:'',profiles:[],history:[],initial:{name:'Initial',id:'initial',tuning,limits},
   models:[{key:'large',name:'27B',available:true},{key:'small',name:'9B',available:false},
     {key:'light',name:'4B',available:true}],reserveAutoMib:1792,tuning,limits,commands:[
     {op:'inspect',section:'inspect',label:'Examiner cette réponse',keywords:'étapes diagnostic'},
     {op:'reindex',section:'memory',label:'Reconstruire l’index',keywords:'réparer',sensitive:true,exclusive:true}
   ]}
}
// Je fais passer les clics par le panneau réel. Seuls le rendu et le pont
// vers Rust sont remplacés, pour livrer les événements dans l’ordre choisi.
function setup(){
 const events=[],nodes=new Map(),root=[];
 const doc={addEventListener(){},activeElement:null};
 class Node {
   constructor(tag,cls='',text){
     this.tag=tag;this.cls=cls;this.textContent=text;this.children=[];this.dataset={};
     this.style={};this.classList={toggle(){}};this.isConnected=true
   }
   append(...items){this.children.push(...items)}
   replaceChildren(...items){this.children=items}
   showModal(){this.open=true}
   close(){this.open=false}
   focus(){doc.activeElement=this}
   setAttribute(key,v){this[key]=v}
   removeAttribute(key){delete this[key]}
   click(){if(!this.disabled)this.onclick?.({detail:1})}
   scrollIntoView(){}
   closest(){return null}
   get firstChild(){return this.children[0]}
   get all(){return [this,...this.children.flatMap(n=>n instanceof Node?n.all:[])]}
   querySelector(q){return this.all.find(n=>n.id&&'#'+n.id===q)}
   querySelectorAll(q){return this.all.filter(n=>q==='[data-op]'?n.dataset.op:n.tag===q)}
   set innerHTML(_){assert.fail('Un diagnostic doit rester du texte.')}
 }
 const el=(...args)=>new Node(...args);
 const button=(_,label,onclick,cls)=>Object.assign(el('button',cls,label),{onclick});
 const $=key=>{
   const live=root.flatMap(node=>node.all).find(n=>n.id&&'#'+n.id===key);
   if(live)return live;
   if(!nodes.has(key)){
     const n=el('div');nodes.set(key,n);root.push(n)
   }
   return nodes.get(key)
 };
 const $$=q=>q.endsWith(' button')?$(q.split(' ')[0]).querySelectorAll('button'):root.flatMap(n=>n.all).filter(n=>'.'+n.cls===q);
 const app={thread:'fil',prefs:{gm:true,model:'large',mode:'chat',web:true},revision:4,
   turns:['premier','dernier'].map(id=>({id,thread:'fil',input:'Question',model:'large',mode:'chat'}))};
 const sandbox={module:{exports:{}},app,ProfilePanel,Activity:{states:{partial:'Partielle'},phases:{}},
   document:doc,$,$$,el,button,addEventListener(){},scrollArea:{scrollTop:321},titleFor:()=> '27B',
   MemoryPanel:{indexState:()=>({done:true})},humanSize:n=>n+' octets',hideMenu(){},toast(){},
   send:(action,data)=>events.push({action,...structuredClone(data)}),
   setTimeout:(...args)=>setTimeout(...args).unref(),clearTimeout};
 vm.runInNewContext(source,sandbox);
 const api=sandbox.module.exports;
 api.init();api.receive({type:'init'});
 const answer=(request,data,extra={})=>api.receive({type:'gm',request:request.request,op:request.op,status:'ok',sequence:1,data,...extra});
 const body=()=>$('#gmContent').all;
 const op=key=>body().find(n=>n.dataset.op===key);
 const tab=id=>$('#gmNav').all.find(n=>n.dataset.gmTo===id).click();
 const value=(key,n)=>{
   const node=body().find(c=>c.dataset.field===key);
   node.valueAsNumber=n;node.oninput()
 };
 const open=async()=>{
   $('#gmOpen').click();answer(events.at(-1),state());await flush()
 };
 return {api,app,events,answer,$,body,op,tab,value,open,scroll:sandbox.scrollArea}
}
test('activation par les préférences, accusé et refus de sauvegarde',()=>{
 const {api,app,events,$}=setup();
 app.prefs.gm=false;api.administration($('#admin'));
 const toggle=$('#gmToggle');
 assert.equal($('#gmOpen').hidden,true);
 toggle.checked=true;toggle.onchange();
 assert.equal(events.at(-1).action,'prefs');assert.equal(events.at(-1).gmToggle,true);
 assert.equal(events.at(-1).prefs.gm,true);assert.equal(app.prefs.gm,false);
 assert.equal(toggle.disabled,true);
 api.receive({type:'gmEnabled',enabled:false,error:'Disque plein'});
 assert.equal(toggle.checked,false);assert.equal(toggle.disabled,false);
 assert.equal($('#gmFeedback').textContent,'Disque plein');
 toggle.checked=true;toggle.onchange();
 api.receive({type:'gmEnabled',enabled:true});
 assert.equal($('#gmOpen').hidden,false);assert.equal(toggle.checked,true);
 assert.equal(app.prefs.model,'large')
});
test('palette sans accents et suggestions sans exécution, Échap prioritaire',async()=>{
 const {api,events,$,open}=setup();await open();
 for(const [text,section] of [['lenteur','overview'],['jetons','model'],['memoire','memory'],['réparer','maintenance']]){
   assert.ok(api.lookup(text,state().commands).some(hit=>hit.section===section))
 }
 const before=events.length;
 assert.equal(api.shortcut({key:'P',ctrlKey:true,shiftKey:true,preventDefault(){}}),true);
 $('#gmSearch').value='reparer';$('#gmSearch').oninput();
 $('#gmPalette').onkeydown({key:'Escape',preventDefault(){}});
 assert.equal($('#gmDialog').open,true);assert.equal($('#gmPalette').open,false);
 assert.equal(events.length,before);
 $('#gmClose').click();
 assert.equal(api.shortcut({key:'k',ctrlKey:true}),false)
});
test('retour au bon message et rejet des anciens diagnostics sans recherche',async()=>{
 const {api,app,events,$,answer,body,scroll}=setup();
 api.inspectButton(app.turns[0]).click();answer(events[0],state());await flush();
 const pending=events.at(-1);
 assert.equal(pending.op,'inspect');assert.equal(pending.turn,'premier');assert.equal(pending.thread,'fil');
 assert.equal(pending.text,undefined);
 const turn=$('#gmTurn');turn.value='dernier';turn.onchange();
 const result={id:'dernier',thread:'fil',status:'partial',stop:'Diagnostic récent',mode:'chat',
   web:{stop:'Quota atteint'},memory:{sent:0},tools:{},stages:[],references:{web:[],memory:[],unknown:0}};
 answer(events.at(-1),result);answer(pending,{...result,id:'premier',stop:'Ancien diagnostic'});await flush();
 assert.equal($('#gmReport').dataset.turn,'dernier');
 assert.ok(body().some(n=>n.textContent==='Quota atteint'));
 assert.ok(!body().some(n=>n.textContent==='Ancien diagnostic'));
 scroll.scrollTop=920;$('#gmClose').click();
 assert.equal(scroll.scrollTop,321);assert.equal(app.thread,'fil');
 assert.deepEqual(events.map(e=>e.op),['state','inspect','inspect'])
});
test('réglage borné, aucune écriture avant aperçu, révision et modèle attachés',async()=>{
 const {events,$,tab,value,open,answer}=setup();await open();tab('model');
 const before=events.length;value('threads',0);$('#gmReview').click();
 assert.match($('#gmStatus').textContent,/Fils CPU/);assert.equal(events.length,before);
 value('threads',8);$('#gmReview').click();
 assert.equal($('#gmConfirm').open,true);assert.equal(events.length,before);
 $('#gmConfirm .primary').click();$('#gmConfirm .primary').click();
 const write=events.at(-1);assert.equal(write.op,'save');assert.equal(events.length,before+1);
 assert.equal(write.tuning.threads,8);assert.equal(write.revision,4);assert.equal(write.model,'large');
 assert.deepEqual(write.limits,limits);assert.equal(write.id,undefined);
 answer(write,null,{status:'error',error:'Révision périmée'});await flush();
 assert.equal($('#gmStatus').textContent,'Révision périmée');assert.equal($('#gmReview').disabled,false)
});
test('un arrêt vise seulement son essai et conserve le verrou jusqu’au résultat',async()=>{
 const {events,answer,$,tab,op,open}=setup();await open();tab('profiles');
 const b=op('try');b.click();b.click();
 const trial=events.at(-1);assert.equal(trial.op,'try');assert.equal(events.filter(e=>e.op==='try').length,1);
 answer(trial,{message:'Deuxième étape'},{status:'progress',sequence:2});
 answer(trial,{message:'Ancienne étape'},{status:'progress',sequence:1});
 assert.equal($('#gmStatus').textContent,'Deuxième étape');
 $('#gmStop').click();const stop=events.at(-1);
 assert.equal(stop.op,'cancel');assert.equal(stop.target,trial.request);
 answer(stop,{});await flush();
 assert.equal($('#gmContent').inert,true);assert.equal($('#gmStop').disabled,true);
 answer(trial,null,{status:'error',sequence:3,error:'Essai arrêté'});await flush();
 assert.equal($('#gmContent').inert,false);assert.equal($('#gmStop').hidden,true);
 answer(trial,{message:'Ancien succès'},{sequence:4});await flush();
 assert.equal($('#gmStatus').textContent,'Essai arrêté')
});
test('désactivation avec un relevé en attente, série bornée et vrai zéro',async()=>{
 const {api,events,$,open,answer}=setup(),points=[];
 for(let i=0;i<150;i++)api.addSample(points,{engine:{pid:45},engineCpu:i});
 assert.equal(points.length,120);assert.equal(points[0].engineCpu,30);
 api.addSample(points,{engine:{pid:46},engineCpu:0});assert.equal(points.length,1);assert.equal(points[0].engineCpu,0);
 await open();const request=events.at(-1);assert.equal(request.op,'metrics');
 api.receive({type:'gmEnabled',enabled:false});answer(request,{engine:null});await flush();
 assert.equal($('#gmDialog').open,false);assert.equal($('#gmOpen').hidden,true);
 const previous=events.length;$('#gmOpen').click();
 assert.equal(events.length,previous);assert.equal(api.shortcut({ctrlKey:true,shiftKey:true,key:'p'}),false)
});
test('au repos, les courbes décrivent le PC et le préchargement exige une action distincte',async()=>{
 const {events,open,answer,body,$}=setup();await open();
 answer(events.at(-1),{engine:null,ramAvailable:123,ramTotal:456,appRam:80,appCpu:0});await flush();
 const labels=body().map(n=>n.textContent);
 assert.ok(labels.includes('Moteur au repos'));
 assert.ok(labels.includes('0 %'));assert.ok(labels.includes('123 octets'));
 assert.equal(labels.includes('RAM du moteur'),false);assert.equal(labels.includes('Indisponible'),false);
 body().find(n=>n.textContent==='Accéder au préchargement').click();
 assert.equal($('#gmContent').dataset.section,'model');
 assert.equal(events.some(e=>e.op==='preload'),false)
});
test('sélection du 9B absent et consultation des profils sans essai ni changement du chat',async()=>{
 const {events,open,app,answer,$,tab,op}=setup();await open();
 const select=$('#gmModel');select.value='small';select.onchange();
 const read=events.at(-1);assert.equal(read.model,'small');
 answer(read,{...state(),model:'small'});await flush();
 tab('profiles');
 assert.ok(op('create'));assert.ok(op('import'));assert.ok(op('export'));assert.equal(op('try'),undefined);
 assert.equal(app.prefs.model,'large')
});
test('le 4B garde son brouillon, affiche sa réserve et reçoit seul les changements',async()=>{
 const {events,open,app,answer,$,tab,body,op,value}=setup();await open();tab('model');
 const choose=async(model,reserveAutoMib)=>{
   const select=$('#gmModel');select.value=model;select.onchange();
   const read=events.at(-1);assert.equal(read.op,'state');assert.equal(read.model,model);
   answer(read,{...state(),model,reserveAutoMib});await flush()
 };
 value('threads',9);await choose('light',768);
 assert.ok(body().some(n=>n.textContent==='4B · Autre modèle'));
 assert.ok(body().some(n=>n.textContent?.includes?.('0 pour Auto, soit 768 Mio')));
 assert.equal($('#gmReview').hidden,true);
 value('threads',3);await choose('small',1024);
 assert.equal($('#gmReview').hidden,true);
 await choose('light',768);tab('profiles');
 assert.equal(op('qualify').textContent,'Vérifier mon 4B');
 assert.equal($('#gmReview').hidden,false);
 $('#gmReview').click();$('#gmConfirm .primary').click();
 const save=events.at(-1);
 assert.equal(save.op,'save');assert.equal(save.model,'light');assert.equal(save.tuning.threads,3);
 assert.equal(app.prefs.model,'large')
});
test('les bornes empêchent les combinaisons incohérentes et gardent les automatismes',()=>{
 const {api}=setup();
 assert.equal(api.validate({tuning,limits}),'');
 for(const [key,n] of [['temperature',NaN],['reserveMib',511],['reasoningTokens',63],['chatTokens',32769],['threads',65],['batch',64]]){
   assert.notEqual(api.validate({tuning:{...tuning,[key]:n},limits}),'')
 }
 for(const [key,n] of [['webSeconds',9],['memoryPassages',9],['devTotal',19],['workCycle',15]]){
   assert.notEqual(api.validate({tuning,limits:{...limits,[key]:n}}),'')
 }
 assert.equal(api.changed({tuning,limits},{tuning:{...tuning,topP:Math.fround(tuning.topP)},limits}).length,0)
});

test('diagnostic 27B partiel, aperçu puis export associé au bon jeton',async()=>{
 const {events,answer,tab,op,open,body}=setup();await open();tab('profiles');
 op('qualify').click();const job=events.at(-1);
 assert.equal(job.model,'large');assert.equal(job.op,'qualify');
 const preview={token:'actuel',report:'{"type":"diagnostic-modele"}'};
 answer(job,{preview,diagnostic:{profileUnchanged:true,status:'partiel',restoration:'repli',
   levels:[{requested:262144,state:'nonTeste'}],checks:[{test:'Conversation',correct:true,backend:'CPU',gpuFamily:'aucune',visibleTokens:3}]}});
 await flush();
 const find=label=>body().find(n=>n.textContent===label);
 assert.ok(find('Repli du moteur'));assert.ok(find('Indisponible'));
 assert.ok(body().some(n=>n.textContent?.includes?.('Non testé')));
 assert.equal(op('exportSupport'),undefined);
 find('Afficher le diagnostic avant export').click();
 assert.equal(find(preview.report).tag,'pre');
 op('exportSupport').click();assert.equal(events.at(-1).token,'actuel')
});
