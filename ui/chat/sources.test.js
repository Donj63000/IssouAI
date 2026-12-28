'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');

// Je branche le contrôleur du Chat sur un DOM minimal. Les liens ne partent
// jamais dans un navigateur et les clics passent par le pont IPC simulé.
class Element {
 constructor(tag='',cls='',text=''){
   this.tag=tag;this.textContent=text;this.children=[];this.isConnected=true;
   this.classes=new Set(cls.split(' '));this.classList={add:c=>this.classes.add(c),toggle(){}}
 }
 append(...nodes){this.children.push(...nodes)}
 replaceChildren(...nodes){this.children=nodes}
 replaceWith(node){this.replacement=node}
 setAttribute(name,value){this[name]=value}
 focus(){this.focused=true}
 scrollIntoView(){this.visible=true}
 showModal(){this.open=true}
 close(){this.open=false}
 querySelectorAll(){return []}
 querySelector(selector){return this.children.find(x=>x.classes?.has(selector.slice(1)))}
}
const chat=readFileSync(join(__dirname,'chat.js'),'utf8');
function setup(){
 const elements=new Map(),events=[];
 const $=key=>{if(!elements.has(key))elements.set(key,new Element());return elements.get(key)};
 const api=vm.runInNewContext(chat+'\n({sources,sourceDetails,sourcePassages,rich,app,onEvent,answerPermission})',{
   URL,window:{},glyphs:{},$: $, $$:()=>[],matchMedia:()=>({}),windowChrome(){},
   document:{addEventListener(){},createDocumentFragment:()=>new Element(),
     createTreeWalker(node){let i=0;return {nextNode(){return this.currentNode=node.children[i++]}}}},
   NodeFilter:{SHOW_TEXT:4},MutationObserver:class {observe(){}},addEventListener(){},
   Planning:{init(){},active:()=>false,open(){},finalize(){}},
   GmPanel:{init(){}},DevDesk:{init(){}},MemoryPanel:{init(){},receive:e=>events.push(e),references:(turn,index)=>events.push({turn:turn.id,index})},
   send:(action,data)=>events.push({action,...data}),requestAnimationFrame:cb=>cb(),
   el:(...args)=>new Element(...args),button:(_,label,cb,cls)=>Object.assign(new Element('button',cls,label),{onclick:cb})
 });
 return {...api,$,events}
}
function turn(){
 return {id:'item42',sources:[
   {title:'Ancien relevé',url:'https://exemple.fr/anciennes',excerpt:'5,75 € le 12/08/2025',read:false},
   {title:'Patch 3.25.0b',url:'https://www.exemple.fr/notes',excerpt:'Publié le 2024-07-26 · <script>texte brut</script>',read:true}
 ]}
}
test('référence intégrée, sélection du bon passage et lien stable après ajout d’une source',()=>{
 const {rich,$,events}=setup(),t=turn(),root=new Element(),phrase=new Element(),code=new Element();
 phrase.nodeValue='Extrait [1], correctif [2] et référence inconnue [99].';
 phrase.parentElement={closest:()=>false};code.nodeValue='tableau[1]';code.parentElement={closest:()=>true};
 root.append(phrase,code);rich(root,'',t);
 const buttons=phrase.replacement.children.filter(x=>x.tag==='button');
 assert.equal(buttons.length,2);assert.equal(code.replacement,undefined);
 assert.equal(buttons[1]['aria-label'],'Source 2 · Patch 3.25.0b');
 assert.equal(buttons[1]['aria-haspopup'],'dialog');
 t.sources.push({...t.sources[0]});
 buttons[1].onclick();
 const cards=$('#modal .inside').children[1].children;
 assert.equal(cards.length,3);assert.ok(cards[1].focused&&cards[1].visible);
 assert.ok(!cards[0].focused);assert.ok(cards[1].classes.has('ref-current'));
 assert.equal(cards[0].children[0].children[2].textContent,'Extrait de recherche uniquement');
 assert.equal(cards[1].children[0].children[2].textContent,'Page lue par Issou');
 assert.equal(cards[1].children[3].textContent,t.sources[1].excerpt);
 cards[1].children.at(-1).onclick();
 assert.deepEqual(events.at(-1),{action:'source',id:t.id,index:1})
});
test('date et version uniquement lorsqu’elles sont annoncées, anciennes données tolérées',()=>{
 const {sourceDetails}=setup(),[old,page]=turn().sources;
 const a=sourceDetails(old),b=sourceDetails(page);
 assert.equal(a.date,undefined);assert.equal(a.versions.length,0);
 assert.equal(b.host,'exemple.fr');assert.equal(b.date,'2024-07-26');
 assert.deepEqual([...b.versions],['3.25.0b']);
 assert.equal(sourceDetails({...old,url:'javascript:alert()'}).host,'');
 assert.equal(sourceDetails({...old,url:'lien illisible'}).host,'')
});
test('les références locales et Web restent distinctes et ne transforment pas les exemples de code',()=>{
 const {rich,events}=setup(),t={...turn(),memory:[{id:'a'},{id:'b'}]},root=new Element(),phrase=new Element(),code=new Element();
 phrase.nodeValue='Valeur privée [M2], donnée publique [1]. [M1] [M3] [M01]';
 phrase.parentElement={closest:()=>false};code.nodeValue='[M1]';code.parentElement={closest:()=>true};
 root.append(phrase,code);rich(root,'',t);
 const buttons=phrase.replacement.children.filter(x=>x.tag==='button');
 assert.deepEqual(buttons.map(b=>b.textContent),['[M2]','[1]','[M1]']);
 assert.equal(buttons[0]['aria-label'],'Mémoire locale · M2');
 assert.equal(buttons[1]['aria-label'],'Source 1 · Ancien relevé');
 assert.equal(code.replacement,undefined);
 buttons[0].onclick();assert.deepEqual(events.at(-1),{turn:t.id,index:1});
 const solo=new Element(),part=new Element();
 part.nodeValue='[M1].';part.parentElement=phrase.parentElement;solo.append(part);
 rich(solo,'',{...t,sources:[]});assert.ok(part.replacement.children.some(x=>x.textContent==='[M1]'))
});
test('deux faits citant la même page sélectionnent deux passages différents',()=>{
 const {sourcePassages}=setup();
 const text='Version 3.25.0 et dégâts de feu. […] Version 3.25.1 et dégâts de glace.';
 assert.equal(sourcePassages(text,'Les dégâts de feu en version 3.25.0').chosen,0);
 assert.equal(sourcePassages(text,'Les dégâts de glace en version 3.25.1').chosen,1);
 assert.equal(sourcePassages(text,'Prix inconnu').chosen,-1)
});
test('le contexte automatique et le repli restent attachés au seul message actif',()=>{
 const {onEvent,app,$}=setup(),t=turn(),bot=$('#msg-'+t.id+' .bot'),head=new Element('div','bot-head');
 head.after=node=>{head.status=node};bot.append(head);
 app.active=t;app.thread='fil';app.turns=[t];
 const loaded={type:'contextLoaded',id:t.id,thread:'fil',requested:0,effective:32768,confirmed:true};
 onEvent({...loaded,thread:'autre'});assert.equal(head.status,undefined);
 onEvent(loaded);assert.equal(t.context_loaded.effective,32768);
 assert.match(head.status.children[0].textContent,/automatique · 32\s768 jetons/);
 onEvent({...loaded,requested:262144,confirmed:false,notice:'Mémoire insuffisante.'});
 assert.match(head.status.children[0].textContent,/non confirmée/);
 assert.match(head.status.children[1].textContent,/262\s144/);
 assert.equal(head.status.children[2].textContent,'Mémoire insuffisante.');
 assert.equal(t.info,undefined)
});
test('l’autorisation d’une commande reste explicite',()=>{
 const {onEvent,events,$,answerPermission}=setup();
 onEvent({type:'permission',key:'commande',kind:'command',title:'Vérification',detail:'Action locale'});
 assert.ok($('#permit').open&&$('#deny').focused);
 assert.ok(!events.some(e=>e.action==='consent'));
 answerPermission(false);
 assert.deepEqual(events.at(-1),{action:'consent',key:'commande',value:null})
});
test('les événements de préchargement arrivent au gestionnaire sans remplacer le suivi de la mission',()=>{
 const {onEvent,app,events}=setup();
 app.active={id:'tour',label:'Réponse en cours'};
 const progress={type:'memoryProgress',current:13,total:20,done:false};
 const ack={type:'memory',op:'stopIndex',request:'abc'};
 onEvent(progress);onEvent(ack);
 assert.deepEqual(events.slice(-2),[progress,ack]);assert.equal(app.active.label,'Réponse en cours')
});
