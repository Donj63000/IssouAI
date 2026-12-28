'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const vm=require('node:vm');
const panel=require('./memory.js');
const source=readFileSync(require.resolve('./memory.js'),'utf8');

// Je simule le pont uniquement. Les messages parcourent la vraie file de
// requêtes, et les lectures ont le droit de répondre dans le désordre.
function setup(){
 const events=[],nodes=new Map();
 class Node {
   constructor(tag,cls='',text=''){
     this.tag=tag;this.tagName=tag.toUpperCase();this.textContent=text;this.children=[];this.dataset={};this.cls=cls;this.isConnected=true;this.style={};this.value='';
     this.classList={add(){},remove(){},toggle(){}}
   }
   append(...items){this.children.push(...items)}
   prepend(...items){this.children.unshift(...items)}
   replaceChildren(...items){this.children=items}
   setAttribute(key,value){this[key]=value}
   querySelector(tag){return this.querySelectorAll(tag)[0]}
   querySelectorAll(selector){
     const tags=selector.split(',');
     return this.children.flatMap(n=>typeof n==='string'?[]:[
       ...(tags.some(t=>t===n.tag||t==='#'+n.id||n.cls.split(' ').some(c=>t==='.'+c))?[n]:[]),...n.querySelectorAll(selector)])
   }
   get firstElementChild(){return this.children[0]}
   checkValidity(){return true}
   focus(){}
   scrollIntoView(){}
   showModal(){this.open=true}
   close(){this.open=false;this.onclose?.()}
   click(){return this.onclick()}
   set innerHTML(_){assert.fail('Un aperçu local ne doit pas interpréter le HTML')}
 }
 const el=(...args)=>new Node(...args),button=(glyph,text,handler,cls)=>{
   const b=el('button',cls);b.append(el('span','',text));b.onclick=handler;return b
 };
 const $=key=>{if(!nodes.has(key))nodes.set(key,el('div'));return nodes.get(key)};
 $('#memoryScope').append(el('span'));
 const app={ready:true,thread:'fil',turns:[]};
 const context={module:{exports:{}},app,DevDesk:{project:()=>app.project||''},$,el,button,icon:()=>el('svg'),humanSize:n=>n+' octets',
   document:{createDocumentFragment:()=>el('fragment')},AbortController,addEventListener(){},
   modal:{open:true},dialog:()=>$('#modal'),requestAnimationFrame:cb=>cb(),
   TextEncoder,TextDecoder,setTimeout:(...args)=>setTimeout(...args).unref(),clearTimeout,send:(action,data)=>events.push({action,...data})};
 vm.runInNewContext(source,context);
 const api=context.module.exports;
 const reply=(entry,extra={})=>api.receive({type:'memory',request:entry.request,op:entry.op,...extra});
 return {api,app,events,reply,$,el}
}
test('les imports préservent les accents, le BOM et les fins de ligne de la fiche',()=>{
 const text='\uFEFFCrème\r\nSucre\r\n';
 assert.equal(panel.decode(new TextEncoder().encode(text)),text);
 assert.equal(panel.restoreFormat(text,'Crème\nSucre\n'),text);
 assert.equal(panel.restoreFormat(text,'Crème\n120 g\n'),'\uFEFFCrème\r\n120 g\r\n');
 assert.equal(panel.restoreFormat('a\r\nb\nc\r\n','a\nmodifiée\nb\nc\n'),'a\r\nmodifiée\r\nb\nc\r\n');
 assert.equal(panel.restoreFormat('\uFEFFa\r\nb\nc\r\n','b\nc\n'),'\uFEFFb\nc\r\n');
 assert.throws(()=>panel.decode(Uint8Array.from([0xff,0xff])),/UTF-8/);
 assert.throws(()=>panel.decode(Uint8Array.from([97,0,98])),/binaires/);
 assert.throws(()=>panel.decode(new Uint8Array(2000001)),/limite/);
 assert.equal(panel.alternative('Cuisine/Été.md',[{path:'Cuisine/été (2).md'}]),'Cuisine/Été (3).md')
});
test('2 Mo UTF-8 passent par blocs numérotés et acquittés sans couper les paires Unicode',async()=>{
 const {api,events,reply}=setup();
 const text='a'.repeat(63999)+'🍏'+'é'.repeat(965000)+'b'.repeat(5997);
 assert.equal(Buffer.byteLength(text),2000000);
 const save=api.write({path:'Recette.md',id:'',rev:'',origin:'import'},text);
 let parts=[];
 while(events.at(-1).op==='chunk'){
   const packet=events.at(-1);
   assert.equal(packet.index,parts.length);
   assert.ok(Buffer.byteLength(JSON.stringify(packet))<550000);
   assert.equal(Buffer.from(packet.text).toString('utf8'),packet.text);
   assert.equal(packet.request,events[0].request);parts.push(packet.text);
   reply(packet,{index:packet.index});await Promise.resolve()
 }
 const final=events.at(-1);
 assert.equal(final.op,'save');assert.equal(final.total,parts.length);assert.equal(final.text,undefined);
 assert.equal(final.request,events[0].request);assert.equal(parts.join(''),text);
 reply(final,{id:'fiche'});assert.equal((await save).id,'fiche')
});
test('annulation, accusé incorrect et conflit empêchent de publier un texte partiel',async()=>{
 for(const cancel of [true,false]){
   const {api,events,reply}=setup(),controller=new AbortController();
   const save=api.write({path:'Recette.md'},'a'.repeat(200000),controller.signal);
   if(cancel)controller.abort();
   reply(events[0],{index:cancel?0:7});
   await assert.rejects(save,cancel?/annulé/:/incomplet/);
   assert.deepEqual(events.map(e=>e.op),['chunk','cancel']);reply(events[1])
 }
 const {api,events,reply}=setup();
 const save=api.write({id:'f',rev:'1'},'modification');
 assert.equal(events[0].rev,'1');reply(events[0],{error:'Version périmée'});
 await assert.rejects(save,/périmée/);assert.equal(events.length,1)
});
test('un résultat tardif de l’ancien fil ne modifie pas la sélection du projet Dev',async()=>{
 const {api,app,events,reply,$}=setup();
 const first=api.sync();
 app.thread='autre';app.project='projet-dev';
 assert.equal(api.selection(),undefined);
 const second=api.sync();
 assert.equal(events[1].thread,'autre');assert.equal(events[1].project,'projet-dev');
 reply(events[1],{selection:{mode:'auto',ids:[]},projectSelection:{mode:'custom',ids:['d']},
   entries:[{id:'d',path:'Cuisine',dir:true,rules:{enabled:true}}]});
 await second;
 reply(events[0],{selection:{mode:'off',ids:[]},entries:[]});await first;
 assert.equal(api.selection().mode,'auto');assert.match($('#memoryScope').title,/Projet · Cuisine/);
 assert.equal(api.describe({mode:'custom',ids:['disparu']},[]),'Aucun dossier disponible')
});
test('un fil sans identifiant conserve son choix jusqu’au premier envoi sans écrire un faux fil',async()=>{
 const {api,app,events,reply,$}=setup();app.thread='';
 const open=api.choose();await Promise.resolve();
 reply(events[0],{selection:{mode:'auto',ids:[]},projectSelection:{mode:'auto',ids:[]},entries:[]});
 await open;
 const options=$('#memoryContent').children[1];
 options.children[0].value='off';options.children[0].onchange();
 await options.children.at(-1).children.at(-1).click();
 assert.equal(api.selection().mode,'off');assert.equal(events.length,1)
});
test('avant le premier envoi, le dossier du fil reste prioritaire après changement de projet Dev',async()=>{
 const {api,app,events,reply,$}=setup();
 app.thread='';app.project='projet-A';
 const entries=[{id:'d',dir:true,path:'Cuisine',rules:{enabled:true}}];
 const first=api.choose();await Promise.resolve();
 reply(events[0],{selection:{mode:'auto',ids:[]},projectSelection:{mode:'auto',ids:[]},entries});
 await first;
 const options=$('#memoryContent').children[1],mode=options.querySelector('select');
 mode.value='custom';mode.onchange();
 const check=options.querySelector('input');check.checked=true;check.onchange();
 await options.querySelector('#memoryApply').click();
 app.project='projet-B';
 const next=api.sync();
 assert.equal(events.at(-1).project,'projet-B');
 assert.deepEqual([...api.selection().ids],['d']);
 reply(events.at(-1),{selection:{mode:'auto',ids:[]},projectSelection:{mode:'off',ids:[]},entries});
 await next;
 assert.equal(api.selection().mode,'custom');assert.deepEqual([...api.selection().ids],['d']);
 assert.match($('#memoryScope').title,/Cuisine/);assert.equal(events.length,2)
});
const step=()=>new Promise(resolve=>setImmediate(resolve));
function library(){
 const ctx=setup(),rules={enabled:true,web:false,keywords:null,priority:'smart',write:'read',versions:30,days:30};
 const dir={id:'root',path:'',dir:true,rev:'d',rules},file={id:'f',path:'Note.md',dir:false,rev:'one',size:10,rules};
 const list=()=>ctx.$('#memoryContent');
 const open=async id=>{
   const operation=ctx.api.open(id);await step();
   ctx.reply(ctx.events.at(-1),{entries:[dir,file]});await step();
   if(id==='f')ctx.reply(ctx.events.at(-1),{text:'Première',rev:file.rev});
   await operation
 };
 return {...ctx,open,dir,file,list}
}
test('gestionnaire · tout accès plus large est explicite et une liste Web vide reste restrictive',async()=>{
 const {open,list,events,reply,dir,file}=library();
 await open('root');
 const settings=list().querySelector('.mem-settings');
 const select=label=>settings.querySelectorAll('select').find(s=>s['aria-label']===label);
 assert.equal(select('Recherche Internet').value,'private');
 assert.equal(select('Écriture par Issou').value,'read');
 select('Recherche Internet').value='list';select('Recherche Internet').onchange();
 select('Écriture par Issou').value='confirm';settings.oninput();
 const save=settings.querySelector('.primary').click(),packet=events.at(-1);
 assert.equal(packet.op,'rules');assert.equal(packet.id,dir.id);assert.equal(packet.rules.web,true);
 assert.equal(packet.rules.keywords.length,0);assert.equal(packet.rules.write,'confirm');
 reply(packet,{entries:[{...dir,rules:packet.rules},file]});await save;
 assert.equal(list().querySelectorAll('select').find(s=>s['aria-label']==='Recherche Internet').value,'list')
});
test('gestionnaire · un lot ne valide que les révisions affichées, même après changement de page',async()=>{
 const {api,list,dir,file,events,reply,$}=library();
 const files=Array.from({length:201},(_,i)=>({...file,id:'id'+i,path:i+'.txt',rev:'rev'+i,pending:true}));
 const operation=api.open();await step();reply(events.at(-1),{entries:[dir,...files]});await operation;
 const details=list().querySelector('.mem-grant'),rows=details.querySelector('.mem-choice');
 assert.equal(rows.children.length,0);
 details.open=true;details.ontoggle();assert.equal(rows.children.length,200);
 const check=()=>{const input=rows.querySelector('input');input.checked=true;input.onchange()};
 check();details.querySelector('.mem-actions').querySelectorAll('button')[1].click();check();
 const request=details.querySelector('.secondary').click();await step();
 $('#memoryAction > div').querySelector('.primary').click();await step();
 const grant=events.at(-1);assert.equal(grant.op,'grant');
 assert.deepEqual([...grant.ids],['id0','id200']);
 assert.deepEqual({...grant.revisions},{id0:'rev0',id200:'rev200'});
 reply(grant,{error:'Révision modifiée'});await request;
 assert.equal($('#memoryStatus').textContent,'Révision modifiée');
 assert.equal(events.filter(x=>x.op==='grant').length,1)
});
test('gestionnaire · Annuler reste accessible pendant un gros import et aucun bloc partiel n’est enregistré',async()=>{
 const {open,list,events,reply,$}=library();await open('root');
 const picker=list().querySelectorAll('input').find(x=>x.type==='file');
 picker.files=[{name:'Grande.md',size:2000000,arrayBuffer:async()=>new Uint8Array(2000000).fill(97).buffer}];
 const importing=picker.onchange();await step();
 const chunk=events.at(-1),stop=$('#memoryStop');
 assert.equal(chunk.op,'chunk');assert.ok(list().inert&&!stop.hidden&&!stop.disabled);
 stop.click();reply(chunk,{index:0});await importing;
 const cancel=events.at(-1);assert.equal(cancel.op,'cancel');assert.equal(cancel.request,chunk.request);
 reply(cancel);assert.ok(stop.hidden&&!list().inert);assert.match($('#memoryStatus').textContent,/interrompu/);
 assert.ok(!events.some(e=>e.op==='save'))
});
test('gestionnaire · une lecture lente et une indexation ne retiennent pas le fil ni les réponses tardives',async()=>{
 const {api,list,open,events,reply,dir,file,$}=library();
 api.init();
 const opening=api.open();await step();const late=events.at(-1);
 await $('#memoryClose').click();assert.ok(!$('#memoryDialog').open);
 await open('root');
 reply(late,{entries:[dir,{...file,path:'Périmée.md'}]});await opening;
 const query=list().querySelector('.mem-filter').querySelector('input');
 query.value='fiche';query.oninput();
 await new Promise(resolve=>setTimeout(resolve,250));
 const lookup=events.at(-1);assert.equal(lookup.op,'search');
 assert.ok(!list().inert&&!list().querySelector('.mem-searching').hidden);
 await $('#memoryClose').click();
 reply(lookup,{ids:['f']});await step();
 assert.ok(!$('#memoryDialog').open);assert.equal(list().children.length,0)
});
test('préchargement · suspension et reprise indépendantes de la navigation et des modifications en cours',async()=>{
 const {api,list,open,events,reply,$}=library();
 api.init();
 const row=$('#memoryProgress'),control=$('#memoryIndexToggle'),bar=$('#memoryIndexBar');
 assert.equal(row.hidden,true);
 api.receive({type:'memoryProgress',current:13,total:200,done:false});
 await open('f');
 const editor=list().querySelector('#memoryText');editor.value='Ma modification';editor.oninput();
 assert.equal(row.hidden,false);assert.equal(bar.max,200);assert.equal(bar.value,13);
 assert.equal(control.textContent,'Suspendre');
 const stopping=control.click();control.click();
 assert.equal(events.at(-1).op,'stopIndex');assert.equal(events.filter(x=>x.op==='stopIndex').length,1);
 assert.equal(control.disabled,true);assert.ok(!list().inert);
 api.receive({type:'memoryProgress',current:14,total:200,done:true,paused:true});
 reply(events.at(-1));await stopping;
 assert.equal(control.textContent,'Reprendre');assert.equal($('#memoryIndexHint').hidden,false);
 const starting=control.click();
 assert.equal(events.at(-1).op,'startIndex');
 api.receive({type:'memoryProgress',current:16,total:200,done:false});
 reply(events.at(-1));await starting;
 assert.equal(row.hidden,false);assert.equal(bar.value,16);assert.equal(control.textContent,'Suspendre');
 assert.equal(list().querySelector('#memoryText').value,'Ma modification');
 assert.equal(list().querySelector('#memorySave').disabled,false);
 api.receive({type:'memoryProgress',current:20,total:200,done:true});
 assert.equal(row.hidden,true)
});
test('préchargement · un refus permet de réessayer et une reprise sans événement masque la progression',async()=>{
 const {api,events,reply,$}=setup();api.init();
 api.receive({type:'memoryProgress',current:4,total:12,done:true,paused:true});
 const control=$('#memoryIndexToggle'),first=control.click();
 reply(events.at(-1),{error:'Préchargement indisponible'});await first;
 assert.equal($('#memoryStatus').textContent,'Préchargement indisponible');
 assert.equal(control.disabled,false);assert.equal(control.textContent,'Reprendre');
 const again=control.click();reply(events.at(-1));await again;
 assert.equal($('#memoryProgress').hidden,true);
 api.receive({type:'memoryProgress',current:12,total:12,done:true});
 assert.equal($('#memoryProgress').hidden,true)
});
test('préchargement · une fin de lot entre le clic et la suspension ne masque pas la reprise',async()=>{
 const {api,events,reply,$}=setup();api.init();
 api.receive({type:'memoryProgress',current:199,total:200,done:false});
 const control=$('#memoryIndexToggle'),action=control.click();
 api.receive({type:'memoryProgress',current:200,total:200,done:true});
 reply(events.at(-1));await action;
 assert.equal($('#memoryProgress').hidden,false);assert.equal(control.textContent,'Reprendre')
});
test('gestionnaire · une modification Windows conserve les deux contenus sans nouvel enregistrement',async()=>{
 const {open,list,events,reply,dir,file}=library();
 await open('f');
 const editor=list().querySelector('#memoryText');
 editor.value='Brouillon';editor.oninput();
 const save=list().querySelector('#memorySave').click();
 const packet=events.at(-1);
 assert.equal(packet.op,'save');assert.equal(packet.id,file.id);assert.equal(packet.rev,'one');
 reply(packet,{error:'Révision modifiée'});await step();
 assert.equal(events.at(-1).op,'list');reply(events.at(-1),{entries:[dir,{...file,rev:'two'}]});await step();
 assert.equal(events.at(-1).rev,'two');reply(events.at(-1),{text:'Bloc-notes',rev:'two'});await save;
 assert.equal(list().querySelector('#memoryText').value,'Brouillon');
 const versions=list().querySelector('.mem-conflict').querySelectorAll('mark');
 assert.deepEqual(versions.map(x=>x.textContent),['loc-notes','rouillon']);
 assert.equal(events.filter(x=>x.op==='save').length,1)
});
test('gestionnaire · la comparaison relit les deux révisions et la restauration cible toujours la version courante',async()=>{
 const {open,list,events,reply,dir,file,$}=library();
 await open('f');
 const browse=list().querySelector('#memoryHistory').click();await step();
 reply(events.at(-1),{items:[{...file,rev:'zero',origin:'windows',stamp:0,pinned:false}]});await browse;
 const [compare,restore]=list().querySelector('.mem-version').querySelectorAll('button');
 const action=compare.click();assert.equal(events.at(-1).rev,'zero');reply(events.at(-1),{text:'Original'});await step();
 assert.equal(events.at(-1).rev,'one');reply(events.at(-1),{text:'Première'});await action;
 assert.ok(list().querySelector('.mem-diff'));
 const request=restore.click();
 assert.equal(events.at(-1).op,'read');
 // Le bouton de confirmation est porté par le dialogue secondaire.
 $('#memoryAction > div').querySelector('.primary').click();await step();
 const packet=events.at(-1);
 assert.equal(packet.op,'restore');assert.equal(packet.rev,'zero');assert.equal(packet.current,'one');
 reply(packet,{entries:[dir,{...file,rev:'two'}]});await step();
 assert.equal(events.at(-1).rev,'two');reply(events.at(-1),{rev:'two',text:'Original'});await request;
 assert.equal(list().querySelector('#memoryText').value,'Original')
});
test('aucun élément actif n’est créé à partir d’une fiche Markdown ou d’une comparaison',()=>{
 const {api}=setup(),payload='<script>alert(1)</script><img src="https://invalid.invalid">';
 for(const view of [api.preview('# Titre\n**Important** '+payload+'\n![image](https://invalid.invalid)',true),api.preview(payload,false),api.diff(payload,'Modifié')]){
   const nodes=[],visit=node=>{nodes.push(node);node.children?.forEach(visit)};
   visit(view);
   assert.ok(!nodes.some(n=>['a','script','img','iframe','video'].includes(n.tag)));
   assert.ok(nodes.some(n=>String(n.textContent||n).includes('script')))
 }
});
test('la citation envoie uniquement le tour et le numéro, et ne remplace jamais une version absente',async()=>{
 for(const exists of [true,false]){
   const {api,reply,events,$}=setup();
   api.references({id:'tour',memory:[{id:'fiche',rev:'r',start:1,end:3}]});
   assert.equal(events[0].op,'citation');assert.equal(events[0].turn,'tour');assert.equal(events[0].index,0);
   assert.equal(events[0].path,undefined);assert.equal(events[0].id,undefined);
   reply(events[0],exists?{path:'Cuisine/Recette.md',text:'120 g',changed:true,section:'Sucre'}:{error:'Droits retirés'});
   await Promise.resolve();
   const detail=$('#modal').children[1].children[0].children[1].children.map(n=>n.textContent).join(' ');
   if(exists){assert.match(detail,/plus récente/);assert.match(detail,/120 g/)}
   else assert.equal(detail,'Version indisponible');
   assert.equal(events.length,1)
 }
});
test('une référence sur une ligne garde le numéro de révision complet au survol',async()=>{
 const {api,reply,events,$}=setup();
 api.references({id:'tour',memory:[{id:'fiche',rev:'a1234567b6789012',start:4,end:4}]});
 reply(events[0],{path:'Test.md',text:'Fiche de test',changed:false,section:''});
 await Promise.resolve();
 const [meta,detail]=$('#modal').children[1].children[0].children;
 assert.equal(meta.children[1].textContent,'Ligne 4');
 assert.equal(detail.children[1].textContent,'Version actuelle · a1234567');
 assert.equal(detail.children[1].title,'a1234567b6789012')
});
test('la validation d’une proposition modifiée ne part qu’une fois et conserve le brouillon en cas de refus',async()=>{
 const {api,events,reply,el}=setup(),node=el('div');
 api.proposal(node,{id:'tour',proposal:{status:'pending',path:'Cuisine/Recette.md',before:'100 g',after:'150 g'}});
 const [,,editor,message,controls]=node.children[0].children;
 editor.value='120 g';editor.oninput();
 const save=controls.children[2],ack=save.click();save.click();
 assert.equal(events.length,1);assert.equal(events[0].op,'approve');assert.equal(events[0].text,'120 g');
 reply(events[0],{error:'Fiche modifiée dans Windows'});await ack;
 assert.equal(editor.value,'120 g');assert.match(message.textContent,/Windows/);
 editor.value='é'.repeat(30001);editor.oninput();assert.equal(save.disabled,true);
 const ignored=controls.children[1].click();assert.equal(events[1].op,'ignore');assert.equal(events[1].text,undefined);
 reply(events[1],{});await ignored
});
