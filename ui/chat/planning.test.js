'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');
const {day,local,plus,monday,timeSpan,duration,onDay,canListen,ratio,expired}=require('./planning.js');

test('Je peux confirmer uniquement un aperçu de la révision courante',()=>{
 assert.equal(expired(null,8),false);
 const proposal={request:{revision:7}};
 assert.equal(expired(proposal,7),false);
 assert.equal(expired(proposal,8),true)
});

test('Je garde la date civile pendant les passages à l’heure d’été et d’hiver',()=>{
 for(const [d,after] of [['2026-03-29','2026-03-30'],['2026-10-25','2026-10-26'],['2028-02-28','2028-02-29'],['0099-12-31','0100-01-01']]){
   assert.equal(day(local(d)),d);
   assert.equal(plus(d,1),after);
   assert.equal(plus(after,-1),d)
 }
 assert.equal(monday('2027-01-03'),'2026-12-28');
 assert.equal(monday('2027-01-04'),'2027-01-04')
});
test('Les postes de nuit sont visibles les deux jours, sans débordement à minuit',()=>{
 const night={start:'2027-01-01T22:00',end:'2027-01-02T06:00'};
 const late={...night,end:'2027-01-02T00:00'};
 assert.deepEqual(onDay([night,late],'2027-01-01'),[night,late]);
 assert.deepEqual(onDay([night,late],'2027-01-02'),[night]);
 assert.match(timeSpan(night),/^22 h 00 – .+06 h 00$/);
 assert.equal(duration(30),'30 min');assert.equal(duration(60),'1 h');assert.equal(duration(181),'3 h 01')
});
test('Une écoute interrompue, vide ou douteuse ne part pas au modèle',()=>{
 assert.ok(canListen({text:'Demain à midi'}));
 for (const reply of [{},{text:'  '},{timeout:true,text:'Oui'},{uncertain:true,text:'Oui'},{cancelled:true,text:'Je confirme'}]){
   assert.equal(canListen(reply),false)
 }
});
test('En largeur normale, les deux volets restent accessibles à la souris et au clavier',()=>{
 assert.equal(ratio(1024,100),305);
 assert.equal(ratio(1024,7000),544);
 assert.equal(ratio(1520,630),630)
})

// Je passe par les vrais boutons et le pont de la conversation, sans agenda ni moteur.
async function conversation(){
 const elements=new Map(),calls=[],events={},warnings=[];
 const element=(tag,className='',textContent='')=>({
   tag,className,textContent,dataset:{},value:'',children:[],isConnected:true,
   classList:{toggle(){},contains(){return true}},
   focus(){},close(){},before(){},scrollIntoView(){},
   setAttribute(key,value){this[key]=value},
   append(...children){for(const c of children){c.parent=this;this.children.push(c)}},
   replaceChildren(...children){this.children=[];this.append(...children)},
   remove(){this.isConnected=false;this.parent.children=this.parent.children.filter(c=>c!==this)},
   querySelector(key){return key==='.pl-failure'?this.children.find(c=>c.className==='pl-failure'):element(key)}
 });
 const $=key=>{
   if(!elements.has(key))elements.set(key,element(key));
   return elements.get(key)
 };
 const session={thread:'fil',threads:[],turns:[],draft:'',today:'2027-01-11',settings:{}};
 const reply=(call,data,error)=>events.issou({detail:{type:'planning',rpc:call.rpc,data,error}});
 const send=(kind,call)=>{
   calls.push(call);
   if(call.op==='ask')return;
   const data={open:session,list:{revision:1,events:[],tasks:[],free:[]},inbox:{alerts:[]}};
   reply(call,data[call.op]||{})
 };
 const source=readFileSync(join(__dirname,'planning.js'),'utf8');
 const planning=vm.runInNewContext(source+'\nwindow.Planning',{
   window:{},glyphs:{},$, $$:()=>[],send,el:element,icon:()=>element('icon'),
   button:(_,name,onclick)=>Object.assign(element('button','',name),{onclick}),
   document:{getElementById:key=>$('#'+key),addEventListener(){}},
   matchMedia:()=>({addEventListener(){}}),addEventListener:(key,handler)=>{events[key]=handler},
   toast:text=>warnings.push(text),storeDraft(){},hideMenu(){},clearTimeout,setTimeout
 });
 $('#planner').hidden=true;
 planning.init();await planning.open();
 assert.deepEqual(warnings,[]);
 const input=$('#plInput'),failure=()=>$('#plMessages').querySelector('.pl-failure');
 input.value='Demain à 13 h, rendez-vous';
 const asks=()=>calls.filter(c=>c.op==='ask');
 const tick=()=>new Promise(resolve=>setImmediate(resolve));
 const click=(detail=1)=>$('#plSend').onclick({detail});
 return {input,failure,asks,reply,calls,tick,click,planning,warnings,session,$}
}

test('Un échec reste lisible et le bouton de reprise envoie une seule fois le brouillon',async()=>{
 const {input,asks,failure,reply,tick,click,warnings,session,$}=await conversation();
 const text=input.value,first=click();await tick();
 assert.equal(input.readOnly,true);
 reply(asks()[0],null,'Le moteur est indisponible.');
 await first;
 assert.equal(input.readOnly,false);
 assert.equal(input.value,text);
 assert.deepEqual(warnings,[]);
 assert.equal(failure().children[1].role,'alert');
 assert.match(failure().children[1].textContent,/moteur/);
 const retry=failure().children[0].children[1];
 const turn=retry.onclick();await retry.onclick();
 assert.equal(asks().length,2);
 assert.equal(asks()[1].text,text);
 reply(asks()[1],{...session,turns:[{input:text,answer:'Quelle durée ?'}]});
 await turn;
 assert.equal(input.value,'');
 assert.equal(failure(),undefined);
 assert.equal($('#plMessages').children.length,2);
 assert.deepEqual(warnings,[])
});
test('Un double clic ne stoppe pas la demande. Un arrêt volontaire garde le brouillon',async()=>{
 const {calls,asks,tick,reply,input,click,failure}=await conversation();
 const first=click();await click(2);
 assert.equal(calls.some(c=>c.op==='cancelAsk'),false);
 await click();await click();
 assert.equal(calls.filter(c=>c.op==='cancelAsk').length,1);
 reply(asks()[0],null,'Génération arrêtée.');await first;
 assert.equal(failure().children[0].children[0].textContent,'Demande interrompue');
 const retry=failure().children[0].children[1];
 input.value='Autre demande';input.oninput();await tick();
 assert.equal(failure(),undefined);
 await retry.onclick();
 assert.equal(asks().length,1)
});
test('Une erreur retournée après la fermeture ne traverse pas les modes',async()=>{
 const {asks,tick,reply,click,failure,planning,warnings}=await conversation();
 const first=click();await tick();
 planning.close();
 reply(asks()[0],null,'Annulation tardive');await first;
 assert.equal(failure(),undefined);
 assert.deepEqual(warnings,[])
});
