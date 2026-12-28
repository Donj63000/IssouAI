'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');

// Je garde les vrais événements de l'installateur, sans processus ni accès réseau.
function controller(auto=false){
 const nodes=new Map(),events=[];
 const el=(tag,className,textContent)=>({tag,className,textContent,children:[],
   append(...items){this.children.push(...items)},
   replaceChildren(...items){this.children=items}});
 const $=key=>{
   if(!nodes.has(key))nodes.set(key,{...el('div'),id:key.slice(1),disabled:false,checked:true,dataset:{},style:{},
    classList:{toggle(){}},getContext(){return null},getAttribute(){},setAttribute(){},removeAttribute(){}});
   return nodes.get(key)
 };
 const panels=['start','review','maintenance','progress','finish','issue'].map(id=>$('#'+id));
 return vm.runInNewContext(readFileSync(join(__dirname,'installer.js'),'utf8')+
    '\n({wizard,events,$,setupEvent,startInstall})',{
      window:{defaultInstall:auto},windowChrome(){},events,$,el,$$:key=>key==='#deck>div'?panels:[],icon(){},humanSize:String,
      addEventListener(){},setTimeout:f=>f(),send:(kind,args)=>events.push({kind,...args}),
      document:{body:$('body'),createTextNode:String,addEventListener(){}}
    });
}
const models=[
 {id:'large',name:'Qwen 3.8 27B',size:80,need:75,borrow:false},
 {id:'small',name:'Qwen 3.5 9B',size:25,need:25,borrow:false},
 {id:'light',name:'Qwen 3.5 4B',size:15,need:15,borrow:false}
];
const inspection={type:'inspection',dir:'D:/IssouAI',suggested:'large',card:'GPU',video:1024,ram:4096,
  package:72,disk:100,margin:4,models};
const maintenance={status:'update',dir:inspection.dir,installedVersion:'V0.2.0 bêta',installedEdition:'beta-20261225.2',
 edition:'beta-20261225.3',canRemove:true};
const welcome={type:'welcome',version:'V0.2.0 bêta',maintenance};
function select(c,id){
 const options=c.$('#models').children.map(card=>card.children[0]);
 for(const radio of options)radio.checked=radio.value===id;
 options.find(r=>r.checked).onchange()
}

test('la voix est facultative et son contrôle ne déclenche aucun appareil',()=>{
 const c=controller();
 c.setupEvent(inspection);
 const dialog=c.$('#voiceInfo');
 let shown=0;dialog.showModal=()=>{dialog.open=true;shown++};
 c.$('#checkVoice').onclick();
 assert.equal(dialog.open,true);
 c.setupEvent({type:'voiceStatus',input:false,output:true,outputName:'Hortense',help:'Installer le français'});
 assert.match(c.$('#voiceInput').textContent,/absente/);
 assert.match(c.$('#voiceOutput').textContent,/Hortense/);
 assert.equal(c.$('#voiceHelp').textContent,'Installer le français');
 c.$('#refreshVoice').onclick();
 assert.equal(shown,1);
 c.setupEvent({type:'voiceStatus',input:true,inputName:'Dictée locale',output:false,help:'Activer une voix'});
 assert.match(c.$('#voiceInput').textContent,/Dictée locale/);
 assert.match(c.$('#voiceOutput').textContent,/absente/);
 assert.equal(c.$('#install').disabled,false);
 assert.deepEqual(c.events.map(e=>e.kind),['ready','voiceStatus','voiceStatus']);
});

test('sans accord natif, une action explicite installe le modèle affiché',()=>{
 const c=controller();
 c.setupEvent({type:'welcome',version:'V0.2.0 bêta'});
 assert.equal(c.$('#edition').textContent,'V0.2.0 bêta');
 assert.equal(c.events.at(-1).kind,'inspect');
 c.setupEvent({...inspection,suggested:'small'});
 assert.equal(c.events.some(e=>e.kind==='install'),false);
 c.startInstall();c.startInstall();
 assert.equal(c.events.filter(e=>e.kind==='install').length,1);
 assert.equal(c.events.at(-1).model,'small');
});
test('même après accord WebView2, chacun des trois modèles attend une confirmation explicite',()=>{
 for(const {id} of models){
   const c=controller(true);
   c.setupEvent(inspection);
   assert.equal(c.$('#models').children.length,3);
   select(c,id);
   assert.deepEqual(c.events.map(e=>e.kind),['ready']);
   c.$('#install').onclick();
   assert.deepEqual(c.events.at(-1),{kind:'install',model:id,borrow:false,shortcut:true});
 }
});
test('poids locaux empruntés uniquement pour le modèle correspondant',()=>{
 const c=controller();
 c.setupEvent({...inspection,suggested:'small',borrow:true,models:models.map(m=>({...m,borrow:m.id==='small'}))});
 assert.match(c.$('#need').textContent,/lecture seule/);
 select(c,'light');
 assert.match(c.$('#need').textContent,/15 à télécharger/);
 c.$('#install').onclick();
 assert.equal(c.events.at(-1).borrow,false)
});
test('espace recalculé à chaque choix, y compris à la limite du disque',()=>{
 const c=controller();
 c.setupEvent({...inspection,disk:19});
 c.startInstall();
 assert.equal(c.events.at(-1).kind,'ready');
 assert.match(c.$('#need').textContent,/Il manque 60/);
 select(c,'light');
 assert.equal(c.$('#install').disabled,false);
 c.startInstall();
 assert.equal(c.events.at(-1).model,'light')
});
test('un profil trop petit, un paquet manquant ou un catalogue vide bloquent le démarrage',()=>{
 for(const change of [{profileMissing:8},{package:0},{models:[]},{pilot:true}]){
   const c=controller(true);
   c.setupEvent({...inspection,...change});
   c.startInstall();
   assert.equal(c.events.some(e=>e.kind==='install'),false)
 }
});
test('le passage de la 0.4.0 à la 0.5.0 affiche les numéros publics dans la maintenance',()=>{
 const c=controller();
 c.setupEvent({...welcome,version:'V0.5.0 bêta',maintenance:{...maintenance,
   installedVersion:'V0.4.0 bêta',installedEdition:'beta-20261227.2',edition:'beta-20261227.3'}});
 assert.equal(c.$('#edition').textContent,'V0.5.0 bêta');
 assert.equal(c.$('#versions').textContent,'V0.4.0 bêta → V0.5.0 bêta');
 assert.equal(c.$('#update').hidden,false);
 assert.deepEqual(c.events.map(e=>e.kind),['ready'])
});
test('mise à jour explicite de la bêta, conservation du modèle suggéré, reprise sans réinstallation',()=>{
 const c=controller(true);
 c.setupEvent(welcome);
 assert.equal(c.$('#maintenance').hidden,false);
 assert.equal(c.$('#update').hidden,false);
 assert.equal(c.$('#versions').textContent,'beta-20261225.2 → beta-20261225.3');
 assert.deepEqual(c.events.map(e=>e.kind),['ready']);
 c.$('#update').onclick();c.$('#update').onclick();c.$('#remove').onclick();
 assert.deepEqual(c.events.map(e=>e.kind),['ready','inspect']);
 c.setupEvent({...inspection,maintenance,suggested:'light',repair:true});
 assert.equal(c.$('#review').hidden,false);
 assert.equal(c.$('#folder').disabled,true);
 assert.equal(c.$('#models').children[2].children[0].checked,true);
 c.$('#shortcut').checked=false;
 c.$('#install').onclick();c.$('#install').onclick();
 assert.deepEqual(c.events.at(-1),{kind:'update',model:'light',borrow:false,shortcut:false});
 c.setupEvent({type:'paused'});
 c.$('#resume').onclick();
 assert.deepEqual(c.events.map(e=>e.kind),['ready','inspect','update','update']);
});
test('une installation courante, plus récente ou non comparable ne peut jamais être écrasée',()=>{
 for(const status of ['current','newer','unknown']){
   const c=controller(true);
   c.setupEvent({...welcome,maintenance:{...maintenance,status}});
   assert.equal(c.$('#update').hidden,true);
   c.$('#update').onclick();c.startInstall();
   assert.deepEqual(c.events.map(e=>e.kind),['ready']);
   c.$('#remove').onclick();
   assert.equal(c.events.at(-1).kind,'remove');
   c.$('#quit').onclick();
   assert.equal(c.events.at(-1).kind,'close')
 }
});
test('inventaire ou enregistrement illisible, retrait bloqué',()=>{
 const c=controller();
 c.setupEvent({...welcome,maintenance:{...maintenance,status:'unknown',canRemove:false}});
 assert.equal(c.$('#remove').disabled,true);
 c.$('#remove').onclick();c.$('#quit').onclick();
 assert.deepEqual(c.events.map(e=>e.kind),['ready','close'])
});
test('un changement de dossier ou de version pendant le contrôle redemande une décision',()=>{
 for(const change of [{dir:'C:/Autre'},{status:'current'},{installedEdition:'beta-20261225.1'},{installedVersion:'V0.1.0 bêta'}]){
   const c=controller();
   c.setupEvent(welcome);c.$('#update').onclick();
   c.setupEvent({...inspection,maintenance:{...maintenance,...change}});
   assert.equal(c.$('#maintenance').hidden,false);
   c.startInstall();
   assert.deepEqual(c.events.map(e=>e.kind),['ready','inspect'])
 }
});
test('retour après erreur de contrôle, retrait confirmé puis réinstallation propre',()=>{
 const c=controller();
 c.setupEvent(welcome);c.$('#update').onclick();
 c.setupEvent({type:'error',message:'Disque inaccessible'});
 assert.equal(c.$('#resume').hidden,true);
 c.$('#options').onclick();c.$('#update').onclick();
 c.setupEvent({...inspection,maintenance});
 c.$('#back').onclick();c.$('#remove').onclick();
 assert.equal(c.$('#maintenance').hidden,false);
 c.setupEvent({type:'removed'});
 assert.equal(c.$('#start').hidden,false);
 c.$('#inspect').onclick();c.setupEvent(inspection);c.startInstall();
 assert.equal(c.events.at(-1).kind,'install')
});
test('diagnostic du modèle emprunté, sans maintenance ou démarrage automatique',()=>{
 const c=controller(true);
 c.setupEvent({...welcome,pilot:true});
 assert.equal(c.$('#start').hidden,false);
 c.$('#inspect').onclick();
 c.setupEvent({...inspection,pilot:true,suggested:'small',models:[{...models[1],borrow:true}]});
 assert.equal(c.$('#folder').disabled,true);
 assert.deepEqual(c.events.map(e=>e.kind),['ready','inspect']);
 c.$('#install').onclick();
 assert.deepEqual(c.events.at(-1),{kind:'install',model:'small',borrow:true,shortcut:true})
});
test('la fenêtre attend les trois réponses et le signal du moteur installé',()=>{
 const c=controller();
 const essais=[{valide:true},{valide:true},{valide:true}];
 for(const summary of [{essais},{essais:essais.slice(1),ouverture:true},{essais:[...essais.slice(1),{valide:false}],ouverture:true}]){
    c.setupEvent({type:'installed',summary});
    assert.equal(c.events.some(e=>e.kind==='close'),false);
 }
 c.setupEvent({type:'installed',summary:{essais,ouverture:true,modele:'Qwen',carte:'GPU'}});
 assert.equal(c.events.at(-1).kind,'close')
});
