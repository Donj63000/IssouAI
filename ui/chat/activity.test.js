'use strict';
// node --test ui/chat/activity.test.js
// Ces tests vérifient les calculs et les transitions. Les shaders sont
// compilés par la vraie WebView lors du parcours --scene-visible.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');
function api(file,identifier,context={}){
 const script=readFileSync(join(__dirname,file),'utf8');
 return vm.runInNewContext(script+'\n'+identifier,{performance,...context})
}
const Activity=api('activity.js','Activity');
const Fusion=api('fusion.js','Fusion');

// Je conserve la vraie machine d’événements du chat et je remplace seulement
// l’affichage et le pont natif. Aucune saisie ni commande ne quitte le test.
function controller(){
 const events=[],nodes=new Map(),selection=[],planning=[];
 const $=key=>{
   if(!nodes.has(key))nodes.set(key,{
     focus(){},close(){},value:'',disabled:false,dataset:{},
     setAttribute(name,val){this[name]=val},querySelector:part=>$(key+' '+part)
   });
   return nodes.get(key)
 };
 const source=readFileSync(join(__dirname,'chat.js'),'utf8');
 return vm.runInNewContext(source+
   '\nrenderHistory=()=>{};updateButtons=updateThinking;returnValue={app,resume,restarted,onEvent,input,events,$,updateThinking,selection,answerPermission,answerNow,canRunPython,setMode,planning,setPermission:p=>permission=p}',
   {performance,Activity,events,$,selection,$$:key=>key==='#proposal .dev-tools input:checked'?selection:[],window:{},windowChrome(){},toast:message=>events.push({kind:'toast',message}),returnValue:null,
     GmPanel:{init(){}},DevDesk:{init(){},mode(){},layout(){},project:()=>'',ready:()=>true},
     planning,Planning:{init:()=>planning.push('init'),open:()=>planning.push('open'),active:()=>planning.at(-1)==='open',
       finalize:()=>planning.push('finalize')},
     MemoryPanel:{init(){},selection:()=>({mode:'off',ids:[]}),sync(){}},
     glyphs:{},matchMedia:()=>({matches:false}),addEventListener(){},clearTimeout,
     document:{addEventListener(){}},MutationObserver:class{observe(){}},
     send:(kind,data)=>events.push({kind,...data})})
}
test('ouvrir puis fermer le planning conserve le mode du chat',()=>{
 const {app,setMode,planning,events,onEvent}=controller();
 app.prefs.mode='dev';
 setMode('planning');
 assert.equal(app.prefs.mode,'dev');
 assert.deepEqual(planning,['init','open']);
 onEvent({type:'finalizing'});
 assert.deepEqual(planning,['init','open','finalize']);
 assert.equal(events.at(-1).kind,'close');
});
test('les actions Python visent uniquement les archives avec main.py',()=>{
 const {canRunPython}=controller();
 const files=[{kind:'code',name:'main.py'}];
 assert.equal(canRunPython({files}),true);
 assert.equal(canRunPython({files,project:'projet'}),false);
 assert.equal(canRunPython({files:[{kind:'code',name:'correctif.patch'}]}),false);
});
test('le suivi compact évite un second nom et ne montre que les nouvelles tentatives',()=>{
 const direct={mode:'chat',multi_agent:false};
 assert.equal(Activity.headline(direct,{role:'Issou.AI',attempt:1}).role,'');
 assert.equal(Activity.headline(direct,{role:'Issou.AI',attempt:1}).retry,'');
 const task={mode:'dev',multi_agent:true},step={role:'Correcteur',attempt:2};
 assert.equal(Activity.headline(task,step).role,'Correcteur');
 assert.equal(Activity.headline(task,step).retry,'Essai 2');
 assert.equal(Activity.headline(task,step,true).role,'Arrêt en cours');
 assert.equal(Activity.headline(task,step,true).retry,'');
 assert.equal(Activity.headline(direct,{phase:'search',attempt:1}).role,'Recherche web')
});
test('seuls les bancs visibles peuvent continuer à dessiner sans le focus',()=>{
 for(const mode of [undefined,'complete','scene','benchmark']){
   assert.equal(Activity.pausedWindow(mode,false,true),false);
   assert.equal(Activity.pausedWindow(mode,true,true),true);
   assert.equal(Activity.pausedWindow(mode,true,false),true);
   assert.equal(Activity.pausedWindow(mode,false,false),!['scene','benchmark'].includes(mode))
 }
});
test('le même bouton active les agents uniquement en Working et Dev',()=>{
 const {app,$,updateThinking}=controller();
 const toggle=$('#thinking'),route=$('#thinking .thinking-route');
 for(const mode of ['chat','work','dev']){
   app.prefs.mode=mode;app.prefs.thinking=false;updateThinking();
   assert.equal(route.hidden,mode==='chat');
   assert.equal(toggle.dataset.route,mode==='chat'?'single':'direct');
   if(mode!=='chat')assert.equal(route.querySelector('b').textContent,'Direct');
   toggle.onclick();
   assert.equal(toggle['aria-pressed'],'true');
   assert.equal(toggle.dataset.route,mode==='chat'?'single':'team');
   if(mode!=='chat')assert.equal(route.querySelector('b').textContent,'Multi-agents');
   toggle.onclick();
   assert.equal(toggle['aria-pressed'],'false');
   assert.equal(toggle.dataset.route,mode==='chat'?'single':'direct')
 }
 app.prefs.thinking=true;app.connection='atelier';updateThinking();
 assert.ok(route.hidden);
 assert.match(toggle.title,/accord/);
 assert.equal(toggle['aria-pressed'],'true')
});
test('le tour détermine le badge et les rôles, y compris après un changement de préférences',()=>{
 const model={phase:'model',role:'Architecte'};
 for(const mode of ['work','dev']){
   assert.equal(Activity.route({mode,thinking:true}),'');
   assert.equal(Activity.route({mode,multi_agent:true}),'Multi-agents');
   assert.equal(Activity.route({mode,multi_agent:false}),'Direct');
   assert.equal(Activity.actor({mode,multi_agent:true},model),'Architecte');
   assert.equal(Activity.actor({mode,multi_agent:false},model),'Issou.AI');
   assert.equal(Activity.actor({mode,multi_agent:false},{phase:'testing',role:'Python isolé'}),'Python isolé')
 }
 assert.equal(Activity.route({mode:'chat',multi_agent:false,thinking:true}),'');
 assert.equal(Activity.route({mode:'chat',multi_agent:true}),'')
});
test('aucune nouvelle reprise d’une mission ayant déjà un tour lié',()=>{
 const {app,resume,events,restarted}=controller();
 const previous={mode:'dev',id:'origine',resumable:true,multi_agent:true,thinking:true};
 app.turns=[previous,{id:'suite',mode:'dev',parent:'origine',multi_agent:true}];
 app.prefs.thinking=false;
 assert.equal(restarted(previous),true);
 assert.equal(restarted(app.turns[1]),false);
 assert.equal(Activity.route(app.turns[1]),'Multi-agents');
 resume(previous);
 assert.equal(events.filter(e=>e.kind==='resume').length,0)
});
test('la reprise conserve le brouillon, transmet les pièces attendues et ignore le double clic',()=>{
 const {app,resume,input,onEvent,events}=controller();
 const t={thread:'fil',id:'origine',attachments:['tableau.tsv']};
 app.thread=t.thread;input.value='Brouillon à préserver';
 app.attachments.set(t.thread,[{id:'piece'}]);
 resume(t);resume(t);
 const requests=events.filter(e=>e.kind==='resume');
 assert.equal(requests.length,1);
 assert.equal(requests[0].id,'origine');
 assert.equal(requests[0].attachments[0],'piece');
 assert.equal(requests[0].selection.mode,'off');
 input.value+=' entre-temps';
 onEvent({type:'started',resumed:true,turn:{...t,id:'nouveau'}});
 assert.equal(input.value,'Brouillon à préserver entre-temps');
 assert.equal(events.filter(e=>e.kind==='draft').at(-1).text,input.value);
 assert.equal(app.active.id,'nouveau');
 resume(t);
 assert.equal(events.filter(e=>e.kind==='resume').length,1)
});
test('dès le démarrage, le libellé visible correspond à la phase déjà transmise',()=>{
 const {app,onEvent}=controller();
 const activity=[{seq:1,phase:'testing',label:'Contrôle de la conversion'}];
 onEvent({type:'started',turn:{thread:'fil',id:'tour',project:'p',activity}});
 assert.equal(app.active.label,'Contrôle de la conversion')
});
test('l’arrêt durant une demande d’accord annule la mission sans transmettre de consentement',()=>{
 const {app,setPermission,$,events}=controller();
 setPermission({id:'travail'});
 app.active={id:'autre'};
 $('#halt').onclick();assert.equal(events.some(e=>e.kind==='stop'),false);
 app.active={id:'travail'};
 $('#halt').onclick();$('#halt').onclick();
 assert.equal(events.filter(e=>e.kind==='stop').length,1);
 assert.equal(events.some(e=>e.kind==='consent'),false);
 assert.equal($('#accept').disabled,true)
});

test('outils système, aucun accord vide et seules les versions cochées sont envoyées',()=>{
 const {setPermission,answerPermission,events,selection}=controller();
 const p={kind:'tools',key:'installation'};
 setPermission(p);answerPermission(true);
 assert.equal(events.some(e=>e.kind==='consent'),false);
 selection.push({value:'Git.Git@2.49.0'});answerPermission(true);
 const ack=events.at(-1);
 assert.equal(ack.kind,'consent');assert.equal(ack.key,p.key);
 assert.deepEqual(JSON.parse(ack.value),['Git.Git@2.49.0']);
 setPermission(p);answerPermission(false);assert.equal(events.at(-1).value,null)
});
test('animations actives au démarrage même si Windows réduit les mouvements',()=>{
 for(const system of [false,true]){
   for(const old of [{},{forceScene:true},{forceScene:false,reduceMotion:false}]){
     assert.equal(Activity.motionMode(old),'on');
     assert.equal(Activity.animated(old,system),true);
     assert.equal(Activity.offerMotion(old,system),false)
   }
   assert.equal(Activity.animated({reduceMotion:true,forceScene:true},system),false)
 }
});

test('choix de mouvement, relecture et retour volontaire aux animations',()=>{
 const prefs={web:false};
 for(const value of ['off','auto','on']){
   Activity.setMotion(prefs,value);
   const saved=JSON.parse(JSON.stringify(prefs));
   assert.equal(saved.web,false);
   assert.equal(Activity.motionMode(saved),value);
   for(const system of [true,false]){
     assert.equal(Activity.animated(saved,system),value==='on'||value==='auto'&&!system);
     assert.equal(Activity.offerMotion(saved,system),value==='auto'&&system)
   }
 }
 assert.equal(Activity.motionMode({reduceMotion:true,followSystemMotion:true}),'off')
});

test('horloges distinctes, décalage d’arrivée, précision et longue durée',()=>{
 const evt={state:'running',phase:'thinking',active_ms:27160,thinking_ms:1970,at_ms:500000};
 const base=Activity.anchor(evt,100,500040);
 assert.equal(base,60);
 assert.equal(Activity.anchor(evt,100,499900),100);
 const t=Activity.duration(evt,base,2030,true);
 assert.equal(t.active,29130);
 assert.equal(t.thinking,3940);
 assert.equal(Activity.clock(t.active),'00:29');
 assert.equal(Activity.clock(65000),'01:05');
 assert.equal(Activity.clock(6609000),'01:50:09');
 assert.equal(Activity.clock(-40),'00:00')
});
test('les deux temps mesurés sur le calcul des pions restent distincts au bilan',()=>{
 const values={active:23739,thinking:23309,measured:true};
 assert.deepEqual([...Activity.clocks(values,true)],['00:23,7','00:23,3']);
 assert.deepEqual([...Activity.clocks(values,false)],['00:23','00:23']);
 assert.deepEqual([...Activity.clocks({...values,thinking:23735},true)],['00:23,739','00:23,735']);
 assert.deepEqual([...Activity.clocks({active:87,thinking:0},true)],['87 ms','00:00'])
});

test('la réflexion ne compte ni modèle structuré, ni recherche, ni outils ou attente',()=>{
 const evt={state:'running',active_ms:9200,thinking_ms:500};
 for(const phase of ['loading','model','search','testing','correction','export']){
   const now=Activity.duration({...evt,phase},0,60000,true);
   assert.equal(now.thinking,500);
   assert.equal(now.active,69200);
   assert.equal(Activity.duration({...evt,phase,thinking_ms:0},0,60,true).measured,false)
 }
 for(const state of ['waiting','done','cancelled','partial','error']){
   const t=Activity.duration({...evt,state},0,60000,true);
   assert.equal(t.active,9200);
   assert.equal(t.thinking,500)
 }
 assert.equal(Activity.duration({...evt,phase:'thinking'},0,60000,false).active,9200)
});

test('ordre strict du journal, changement de fil et annulation',()=>{
 const task={id:'a',thread:'b'};
 const send=(seq,extra={})=>Activity.receive(task,{id:'a',thread:'b',activity:[{seq,label:'Essai '+seq}],...extra});
 assert.equal(send(1),true);
 assert.equal(send(4),true);
 assert.equal(send(4),false);
 assert.equal(send(2),false);
 assert.equal(send(5,{id:'c'}),false);
 assert.equal(send(5,{thread:'autre'}),false);
 assert.equal(send(5,{activity:[]}),false);
 task.stopping=true;
 assert.equal(send(5),false);
 assert.equal(task.label,'Essai 4');
 assert.equal(Activity.receive(null,{}),false)
});

function thinkingTurn(mode='chat'){
 const chat=controller(),{app,onEvent}=chat;
 const turn={id:'tour',thread:'fil',mode,status:'running'};
 onEvent({type:'started',turn});
 const step=(seq,extra={},item={})=>onEvent({type:'activity',id:turn.id,thread:turn.thread,canAnswerNow:true,
   activity:[{seq,phase:'thinking',state:'running',label:'Réflexion',...item}],...extra});
 const ack=(seq,extra={})=>onEvent({type:'answerNow',id:turn.id,thread:turn.thread,seq,accepted:false,message:'Budget insuffisant',...extra});
 return {...chat,turn,active:app.active,step,ack}
}
test('seule une réflexion en cours explicitement autorisée par le moteur propose une réponse immédiate',()=>{
 const {active,step,answerNow,events}=thinkingTurn();
 answerNow(active);
 for(const [seq,extra,item] of [
   [1,{canAnswerNow:undefined},{canAnswerNow:true}],[2,{canAnswerNow:1}],[3,{}, {phase:'search'}],
   [4,{}, {state:'waiting'}],[5,{}, {state:'done'}],[6,{canAnswerNow:false}],
   [7,{id:'autre'}],[8,{thread:'autre'}],[undefined],['9']
 ]){
   step(seq,extra,item);answerNow(active);
   assert.notEqual(active.answerNow,'ready')
 }
 assert.equal(events.some(e=>e.kind==='answerNow'),false);
 step(7);step(6,{canAnswerNow:false});
 assert.equal(active.answerNow,'ready');
 step(8,{}, {phase:'testing'});
 assert.equal(active.answerNow,null)
});
test('le raccourci vise la dernière étape du bon fil, ignore les doublons et laisse Arrêter accessible',()=>{
 const {app,active,step,ack,onEvent,events,answerNow,$}=thinkingTurn();
 step(7);
 onEvent({type:'delta',id:'tour',thread:'fil',seq:92,text:'texte'});
 app.thread='autre';answerNow(active);app.thread='fil';answerNow({...active});
 assert.equal(events.some(e=>e.kind==='answerNow'),false);
 answerNow(active);answerNow(active);
 assert.deepEqual(events.filter(e=>e.kind==='answerNow'),[{kind:'answerNow',id:'tour',thread:'fil',seq:7}]);
 ack(6);ack(7,{thread:'autre'});ack(7,{id:'autre'});ack(7,{accepted:1});
 assert.equal(active.answerNow,'pending');
 ack(7,{accepted:true});ack(7);
 assert.equal(active.answerNow,'accepted');
 step(8,{canAnswerNow:false});answerNow(active);
 assert.equal(active.answerNow,null);
 $('#go').onclick({detail:1});step(9);answerNow(active);
 assert.equal(active.stopping,true);
 assert.equal(events.filter(e=>e.kind==='stop').length,1);
 assert.equal(events.filter(e=>e.kind==='answerNow').length,1);
 assert.equal(events.some(e=>e.kind==='toast'),false)
});
test('un refus explique la limite une fois, seule une nouvelle étape éligible réarme la commande',()=>{
 const {active,step,ack,events,answerNow}=thinkingTurn();
 step(1);answerNow(active);ack(1);ack(1);step(1);answerNow(active);
 assert.equal(active.answerNow,null);
 step(2);answerNow(active);ack(2,{message:'  '});
 assert.equal(active.answerNow,null);
 step(3);answerNow(active);step(4,{canAnswerNow:false});ack(3);
 step(5);answerNow(active);ack(5,{message:{}});
 assert.equal(active.answerNow,null);
 assert.deepEqual(events.filter(e=>e.kind==='answerNow').map(e=>e.seq),[1,2,3,5]);
 assert.deepEqual(events.filter(e=>e.kind==='toast').map(e=>e.message),['Budget insuffisant'])
});
test('le bouton du suivi reste lié au mode du tour, préserve le focus et disparaît des archives',()=>{
 for(const mode of ['chat','work','dev']){
   const {app,active,turn,step,ack,answerNow}=thinkingTurn(mode);
   app.prefs.mode=mode==='chat'?'dev':'chat';app.prefs.reduceMotion=true;
   // J’utilise les constructeurs réels, sans lancer les horloges ni la scène 3D.
   const nodes=[];
   function make(tag){
     const node={tag,dataset:{},classList:{add(){}},querySelector:()=>make('img'),
       append(...items){this.children=items;this.lastChild=items.at(-1)},setAttribute(key,value){this[key]=value},
       replaceWith(){},replaceChildren(){},prepend(){},addEventListener(){},focus(){document.activeElement=this}};
     nodes.push(node);return node
   }
   const document={hidden:true,hasFocus:()=>false,createElement:make,createElementNS:(_,tag)=>make(tag)};
   const helpers=api('../shared/common.js','({button,icon,el})',{document});
   const view=api('activity.js','Activity',{app,answerNow,...helpers,document,window:{},clearTimeout,
     reduced:{matches:false},ResizeObserver:class{observe(){}disconnect(){}}});
   const find=cls=>nodes.find(n=>n.className===cls);
   active.panel=view.makePanel(make('div'),turn,active);
   const control=find('run-answer-now'),action=find('run-action');
   assert.equal(find('run-controls').children[0],find('run-times'));
   assert.equal(find('run-controls').children[1],control);
   assert.equal(control.tag,'button');assert.equal(control['aria-label'],'Répondre maintenant');
   assert.equal(control.dataset.answerNow,'');assert.ok(control.hidden&&control.disabled);
   step(1);assert.ok(!control.hidden&&!control.disabled);
   control.focus();
   let prevented=false;
   control.onclick({preventDefault(){prevented=true},stopPropagation(){}});
   assert.ok(prevented&&control.hidden&&control.disabled);
   assert.equal(document.activeElement,find('run-head'));
   const label=mode==='chat'?'Préparation de la réponse…':'Poursuite de la tâche…';
   assert.equal(action.textContent,label);
   ack(1,{accepted:true});assert.equal(action.textContent,label);
   step(2,{canAnswerNow:false},{phase:'model',label:'Génération'});
   assert.equal(action.textContent,'Génération');
   active.panel.dispose();nodes.length=0;
   view.makePanel(make('div'),{...turn,status:'done',activity:active.activity},null);
   assert.equal(find('run-answer-now'),undefined)
 }
});

test('ancien diagnostic Python, erreur avant les en-têtes sans masquer le journal',()=>{
 const src={mode:'dev',info:'Tests incomplets. Issou-tests 2\n'+ '='.repeat(55),
   extra:{tested:false,checks:[{text:'test_initialisation ... ERROR\nAttributeError: Vis3D.screen\nFAILED'}]}};
 assert.equal(Activity.cause(src),'AttributeError: Vis3D.screen\nTests incomplets.');
 assert.match(src.extra.checks[0].text,/test_initialisation/);
 assert.equal(Activity.cause({...src,info:'Erreur absente',extra:{}}),'Erreur absente');
 assert.equal(Activity.cause({...src,mode:'work'}),src.info)
});

test('géométrie en profondeur, surfaces et indices valides pour la carte graphique',()=>{
 for(const [obj,size] of [[Fusion.panda(),9],[Fusion.ribbons(),3],[Fusion.stars(),4]]){
   const {mesh}=obj,indices=obj.indices||obj.links;
   assert.equal(mesh.length%size,0);
   assert.ok(mesh.every(Number.isFinite));
   assert.ok(indices.length>0&&indices.length%(obj.indices?3:2)===0);
   assert.ok(indices.every(i=>Number.isInteger(i)&&i>=0&&i<mesh.length/size&&i<65536));
 }
 const {mesh}=Fusion.panda();
 const z=mesh.filter((_,i)=>i%9===2);
 assert.ok(Math.max(...z)-Math.min(...z)>1);
 for(let i=3;i<mesh.length;i+=9)assert.ok(Math.hypot(mesh[i],mesh[i+1],mesh[i+2])>.25)
});

test('les poses répondent aux relais, à la correction et à la fin de mission',()=>{
 for(const p of ['loading','done','partial','cancelled','error']){
   const pose=Fusion.pose(p,6500,500);assert.equal(pose[0],0);assert.equal(pose[1],0)
 }
 assert.equal(Fusion.pose('thinking',400,200)[0],0);
 assert.equal(Fusion.pose('thinking',2300,1600)[0]>0,true);
 assert.equal(Fusion.pose('model',8000,5)[0],1);
 assert.equal(Fusion.pose('search',8100,2090)[1],1);
 assert.equal(Fusion.pose('correction',8000,1200)[2],1);
 assert.equal(Fusion.pose('correction',8000,1200)[1],0);
 assert.equal(Fusion.pose('thinking',6700,125)[1],0);
 for(const p of ['model','thinking','export','search','correction']){
   for(let ms=0;ms<80000;ms+=359){
     const result=Fusion.pose(p,ms,ms);
     assert.ok(result.every(v=>Number.isFinite(v)&&v>=0&&v<=1));
     assert.ok(result[1]<=result[0])
   }
 }
});

test('la scène ne rend jamais hors écran, se met en pause et accepte le repli sans WebGL',()=>{
 const calls=[],frames=new Map();
 let watch,closed=false,key=0;
 const scene=api('fusion.js','Fusion',{
   IntersectionObserver:class{
     constructor(callback){watch=isIntersecting=>callback([{isIntersecting}])}
     observe(){}
     disconnect(){closed=true}
   },
   requestAnimationFrame:fn=>{frames.set(++key,fn);return key},
   cancelAnimationFrame:id=>frames.delete(id)
 });
 const stage={isConnected:true,classList:{remove(){}},
   querySelector:()=>({getContext:()=>null,addEventListener(){},removeEventListener(){}})};
 const run=scene.create(stage,'dev',msg=>calls.push(msg));
 const event={role:'Testeur',phase:'testing'};
 run.update(event,10,true,false);
 assert.equal(frames.size,0);
 watch(true);
 assert.equal(frames.size,1);
 run.update(event,500,true,false);
 assert.equal(frames.size,1);
 run.update(event,800,true,true);
 assert.equal(frames.size,0);
 run.update(event,800,false,false);
 assert.equal(frames.size,0);
 run.update(event,800,true,false);watch(false);
 assert.equal(frames.size,0);
 watch(true);
 for(const [id,fn] of [...frames]){frames.delete(id);fn(1000)}
 assert.match(calls[0],/WebGL/);
 assert.equal(frames.size,0);
 run.release();assert.ok(closed)
});

test('recherche ciblée, navigation dans le fil et pièces libérées après suppression',()=>{
 const script=readFileSync(join(__dirname,'chat.js'),'utf8');
 const cut=(a,b)=>script.slice(script.indexOf(a),script.indexOf(b,script.indexOf(a)));
 const make=()=>({children:[],append(...xs){this.children.push(...xs)},replaceChildren(...xs){this.children=xs}});
 const events=[],messages=make(),hits=make();
 const app={thread:'fil',attachments:new Map(),turns:[{id:'début'},{id:'fin'}]};
 let seen=false;
 const sandbox={app,messages,draftTimer:0,clearTimeout,drawTags(){},updateScroll(){},threads(){},updateButtons(){},particles(){},resizeInput(){},
   hideMenu(){},modal:{open:false},storeDraft(){events.push('brouillon')},
   send:(...args)=>events.push(args),$:()=>hits,el:make,button:(_key,title,click)=>({title,click}),drawTurn:t=>t,
   document:{body:{classList:{toggle(){},remove(){}}},getElementById:id=>({classList:{add(){}},scrollIntoView(){seen=id}})},
   requestAnimationFrame:cb=>cb()};
 vm.runInNewContext(cut('function gotoThread','function setMode')+cut('function renderHistory','function permissionDialog')+
     cut('function filterResults','function searchDialog')+cut('function onEvent','window.issouEvent'),sandbox);
 sandbox.filterResults([{id:'fil',focus:'ancien',title:'Fil'}]);
 hits.children[0].click();assert.equal(events[0],'brouillon');assert.equal(events[1][1].anchor,'ancien');
 sandbox.renderHistory({thread:'fil',focus:'ancien',turns:app.turns,previous:true,next:true});
 assert.equal(seen,'msg-ancien');messages.children[0].click();assert.equal(events.at(-1)[1].anchor,'début');
 messages.children.at(-1).children[0].click();assert.equal(events.at(-1)[1].direction,'after');
 for(const thread of ['fil','autre'])for(let i=0;i<6;i++)sandbox.onEvent({type:'attachment',id:thread+i,thread});
 sandbox.onEvent({type:'deleted',thread:'fil'});assert.equal(app.attachments.has('fil'),false);
 assert.equal(app.attachments.get('autre').length,6);
});
