'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const panel=require('./preferences.js');
test('le sélecteur conserve le mode automatique et les sept paliers sans arrondi',()=>{
 assert.deepEqual(panel.contexts,[0,4096,8192,16384,32768,65536,131072,262144]);
 assert.equal(panel.contextLabel(0),'Automatique');
 assert.equal(panel.contextLabel(262144).replace(/\s/g,' '),'262 144 jetons');
 for(const context of panel.contexts){
   const saved=JSON.parse(panel.snapshot({small:{context},large:{context:16384}}));
   assert.equal(saved.small.context,context);
   assert.equal(saved.large.context,16384);
 }
});
test('Performances transmet 262 144 puis Automatique sans modifier le second profil',()=>{
 const fs=require('node:fs'),vm=require('node:vm');
 const source=fs.readFileSync(require.resolve('./preferences.js'),'utf8');
 const profile={context:8192,cpu:false,temperature:0.45,topP:0.92,topK:32,repeatPenalty:1.08};
 const app={revision:2,models:[{key:'light',name:'Qwen 3.5 4B'},{key:'small',name:'Qwen 3.5 9B'},{key:'large',name:'Qwen 3.8 27B'}],prefs:{model:'small',mode:'chat'},profiles:{
   general:'',chat:'',work:'',dev:'',light:{...profile,context:4096},small:{...profile},large:{...profile,context:16384}
 }};
 const saved=[];
 // J’ouvre le même panneau qu’en production, avec seulement les opérations
 // du DOM nécessaires aux onglets, à la sélection et à l’enregistrement.
 const el=(tag,cls='',text='')=>({
   tag,cls,text,children:[],dataset:{},
   append(...items){this.children.push(...items)},
   replaceChildren(...items){this.children=items},
   setAttribute(key,value){this[key]=value},
   querySelector(selector){return this.children.find(x=>selector==='[data-id="'+x.dataset.id+'"]')}
 });
 const button=(_,text,click,cls)=>({...el('button',cls,text),click});
 const send=(event,data)=>{assert.equal(event,'profiles');assert.equal(data.revision,app.revision);saved.push(data.profiles)};
 const sandbox={app,el,button,send,module:{exports:{}}};
 vm.runInNewContext(source,sandbox);
 const view=sandbox.module.exports,root=el('div');
 view.open(root);
 const [nav,body,bar]=root.children[0].children;
 nav.querySelector('[data-id="tuning"]').click();
 const select=body.children[2].children.find(node=>node.tag==='label').children[1];
 assert.equal(Number(select.value),8192);
 assert.deepEqual(select.children.map(option=>Number(option.value)),panel.contexts);
 for(const context of [262144,0]){
   select.value=String(context);select.onchange();
   bar.children.find(node=>node.cls==='primary').click();
   view.saved();
   assert.equal(saved.at(-1).small.context,context);
   assert.equal(saved.at(-1).large.context,16384);
 }
 assert.equal(saved[0].small.context,262144);
 // Une écriture GM ne doit jamais être écrasée par une ancienne copie
 // des paramètres. Après relecture, le second modèle garde sa valeur.
 select.value='4096';select.onchange();
 app.revision++;app.profiles.large.context=65536;view.external();
 bar.children.find(node=>node.cls==='primary').click();
 assert.equal(saved.length,2);
 bar.children.find(node=>node.cls==='secondary').click();
 bar.children.find(node=>node.cls==='primary').click();
 assert.equal(saved[2].large.context,65536);
 view.saved();
 const tuning=body.children[2];
 const light=tuning.children.find(n=>n.cls==='prefs-pick').children.find(b=>b.text==='Qwen 3.5 4B');
 light.click();
 const lightContext=tuning.children.find(node=>node.tag==='label').children[1];
 assert.equal(Number(lightContext.value),4096);
 lightContext.value='16384';lightContext.onchange();
 bar.children.find(node=>node.cls==='primary').click();
 assert.equal(saved[3].light.context,16384);
 assert.equal(saved[3].small.context,8192);
 assert.equal(saved[3].large.context,65536);
});
test('les flottants du profil Rust restent lisibles et stables après sauvegarde',()=>{
 for(const x of [0.05,0.1,0.45,0.7,0.92,1.08,1.2,1.3,40]){
   assert.equal(panel.decimal(Math.fround(x)),x);
   assert.equal(panel.snapshot({small:{topP:Math.fround(x)}}),panel.snapshot({small:{topP:x}}));
 }
 assert.notEqual(panel.snapshot({temperature:0.7}),panel.snapshot({temperature:0.75}));
 assert.notEqual(panel.snapshot({dev:'0.7000001'}),panel.snapshot({dev:'0.7'}));
});
test('les consignes communes suivent le mode sans mélanger les autres textes',()=>{
 const p={general:'Français',work:'Sources',chat:'Humour',dev:'Tests'};
 assert.equal(panel.preview(p,'work'),'Français\n\nSources');
 assert.equal(panel.preview({...p,general:''},'dev'),'Tests');
});
test('restaurer un profil sans écraser un autre modèle ni ses consignes',()=>{
 const initial={small:{cpu:false,context:4096},large:{cpu:false,context:8192},work:'A'};
 const draft={small:{cpu:true,context:8192},large:{cpu:true,context:16384},work:'B'};
 const after=panel.section(draft,initial,'small');
 assert.deepEqual(after.small,initial.small);
 assert.deepEqual(after.large,draft.large);
 assert.equal(after.work,'B');
 after.small.context=16384;
 assert.equal(initial.small.context,4096);assert.equal(draft.small.context,8192);
});
