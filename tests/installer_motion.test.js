'use strict';
// node --test tests/installer_motion.test.js
// Le navigateur, l’horloge et le pont natif sont simulés. Rien n’est installé.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');
const source=readFileSync(join(__dirname,'../ui/installer/installer.js'),'utf8');

function renderer(systemReduced){
 const frames=new Map(),events={},calls=[],classes=new Set(),nodes=new Map();
 let frame=0,painted=0;
 const brush={clearRect(){painted++},beginPath(){},ellipse(){},fill(){}};
 function $(name){
   if(!nodes.has(name))nodes.set(name,{
     style:{},dataset:{},clientWidth:960,clientHeight:540,
     getContext:()=>brush,
     setAttribute(k,v){this[k]=v},getAttribute(k){return this[k]},
     click(){this.onclick()},replaceChildren(icon){this.icon=icon}
   });
   return nodes.get(name)
 }
 const classList={
   contains:name=>classes.has(name),
   toggle(name,on){if(on)classes.add(name);else classes.delete(name)}
 };
 const addEventListener=(name,fn)=>{events[name]=fn};
 const document={body:{classList},hidden:false,addEventListener};
 const api=vm.runInNewContext(source+'\n;({wizard,scene})',{
   window:{},windowChrome(){},matchMedia:()=>({matches:systemReduced}),
   $,document,addEventListener,$$:()=>[],icon:name=>name,
   send:action=>calls.push(action),requestAnimationFrame:cb=>{frames.set(frame,cb);return frame++},
   cancelAnimationFrame:id=>frames.delete(id)
 });
 function draw(){
   for(const [id,cb] of [...frames]){
     frames.delete(id);cb(200+id*60)
   }
   return painted
 }
 return {...api,frames,calls,draw,classes,events,document,button:$('#motion')}
}
for(const systemReduced of [true,false]){
 test('Démarrage animé, pause et reprise, réduction Windows '+(systemReduced?'activée':'désactivée'),()=>{
   const r=renderer(systemReduced);
   assert.equal(r.wizard.reduce,false);
   assert.equal(r.button.icon,'pause');
   assert.equal(r.frames.size,1);
   assert.equal(r.draw(),1);
   r.button.click();
   assert.ok(r.classes.has('reduce'));
   assert.equal(r.frames.size,0);
   assert.equal(r.button.icon,'play');
   assert.equal(r.button['aria-label'],'Réactiver les animations');
   r.events.resize();r.scene(8);
   assert.equal(r.draw(),1);
   r.button.click();
   assert.ok(!r.classes.has('reduce'));
   assert.equal(r.button['aria-label'],'Mettre les animations en pause');
   assert.equal(r.frames.size,1);
   assert.equal(r.draw(),2);
   assert.deepEqual(r.calls,['ready'])
 })
}
test('Une seule boucle, arrêt en arrière-plan et conservation de la pause manuelle',()=>{
 const r=renderer(true);
 r.events.resize();r.events.resize();r.scene(2);r.scene(9);
 assert.equal(r.frames.size,1);
 r.document.hidden=true;r.events.visibilitychange();
 assert.equal(r.frames.size,0);
 r.document.hidden=false;r.events.visibilitychange();
 assert.equal(r.frames.size,1);
 r.button.click();
 r.document.hidden=true;r.events.visibilitychange();
 r.document.hidden=false;r.events.visibilitychange();
 assert.equal(r.frames.size,0);
 assert.equal(r.wizard.frame,null);
 assert.equal(r.draw(),0)
});
