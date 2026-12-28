'use strict';
// node --test ui/chat/dev.test.js
// Je remplace uniquement le navigateur et le pont IPC. Les changements
// d’onglet et les réponses asynchrones passent par le contrôleur livré.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');
const source=readFileSync(join(__dirname,'dev.js'),'utf8');
class Node {
 constructor(tag='',cls='',text=''){
   this.tag=tag;this.className=cls;this.textContent=text;this.children=[];this.dataset={};
   this.style={setProperty(){}};this.classList={toggle(){},remove(){}};
   this.value='';this.clientWidth=600;this.clientHeight=200;this.scrollTop=0;this.scrollLeft=0;
   this.selectionStart=0;this.selectionEnd=0
 }
 get options(){return this.children}
 get childElementCount(){return this.children.length}
 append(...nodes){this.children.push(...nodes)}
 prepend(...nodes){this.children.unshift(...nodes)}
 insertBefore(n){this.children.splice(-1,0,n)}
 replaceChildren(...nodes){this.children=nodes}
 focus(){}
 contains(){return true}
 select(){}
 querySelector(){return null}
 querySelectorAll(){return []}
 setSelectionRange(start,end,dir){this.selectionStart=start;this.selectionEnd=end;this.selectionDirection=dir}
 setAttribute(name,value){this[name]=value}
}
function bench(){
 const nodes=new Map(),events=[],errors=[],app={prefs:{mode:'dev'},thread:'',turns:[]};
 const $=key=>{if(!nodes.has(key))nodes.set(key,new Node());return nodes.get(key)};
 const env={document:{body:new Node(),createDocumentFragment:()=>new Node()},app,
   send:(kind,data)=>events.push({kind,...data}),$: $, $$:()=>[],glyphs:{},innerWidth:1350,
   el:(...args)=>new Node(...args),icon:()=>new Node(),button:(key,name,cb,cls)=>Object.assign(new Node('button',cls,name),{onclick:cb}),
   addEventListener(){},requestAnimationFrame:cb=>cb(),cancelAnimationFrame(){},getComputedStyle:()=>({lineHeight:'21',fontSize:'13'}),
   drawTags(){},resizeInput(){},particles(){},syncScene(){},input:new Node(),toast:msg=>errors.push(msg),
   choice:(_title,_detail,cb)=>cb(),dialog:()=>$('#modal'),modal:{addEventListener(_,cb){this.closed=cb},close(){this.closed?.()}},actionRow:(_box,rows)=>env.confirm=rows.at(-1)[1]};
 const code=source.replace('return {init,mode,layout','return {geometry,diagnostic,previewChange,get session(){return desk},init,mode,layout');
 const ide=vm.runInNewContext(code+'\nDevDesk',env);
 ide.init();
 const recv=(op,data={})=>ide.handle({type:'workspace',op,project:ide.project(),thread:app.thread,success:true,...data});
 const open=(project='p',extra={})=>{
   ide.request('open');
   recv('open',{project,name:'Mon projet',entries:[],level:'project',...extra})
 };
 const read=(path,content,revision='r1')=>{
   ide.openFile(path);recv('read',{path,content,revision})
 };
 const write=text=>{$('#devSource').value=text;$('#devSource').oninput()};
 return {ide,app,env,$,events,errors,recv,open,read,write}
}
test('l’essai est lié à une réponse et ne reçoit aucune commande du modèle',()=>{
 const {ide,app,open,events}=bench();open();
 const t={project:ide.project(),thread:app.thread,id:'preuve',extra:{verified:true,launch:'exe'}};
 ide.replay({...t,project:'autre'});
 ide.replay({...t,extra:{verified:false}});
 ide.replay(t);ide.replay(t);
 const runs=events.filter(e=>e.op==='run');
 assert.equal(runs.length,1);assert.equal(runs[0].turn,'preuve');
 assert.equal(runs[0].command,undefined)
});
test('une demande Rust ouvre le choix du projet sans déclencher le parcours Python',()=>{
 const {ide,app,env,events,open}=bench();
 assert.equal(ide.ready('Anime une vis en Python'),true);
 assert.equal(ide.ready('Crée une animation 3D de vis'),true);
 assert.equal(ide.ready('Crée une application Rust'),false);
 env.confirm();
 assert.equal(events.at(-1).op,'new');
 open();
 assert.equal(ide.ready('Compile avec cargo'),true);
 app.prefs.mode='work';
 assert.equal(ide.ready('Compare Rust et C++'),true);
 assert.ok(!events.some(e=>e.kind==='send'))
});
test('à 1008 px, le panneau partage exactement 480 + 8 + 520, sinon le fil reste accessible',()=>{
 const {ide,env,open,$}=bench();open();
 for(const width of [440,660,735,1007,1008,1150,1440,1920]){
   env.innerWidth=width;const g=ide.layout();
   assert.equal(g.single,width<1008);assert.equal($('#devSplit').hidden,g.single);
   if(!g.single){assert.ok(g.width>=520);assert.ok(g.available-g.width>=480)}
 }
 assert.equal(ide.geometry(1008,218,1).width,520);
 assert.equal(ide.geometry(1150,218,0).overlay,true);
 assert.equal(ide.geometry(1500,278,1).width,734)
});
test('les onglets gardent brouillon, curseur et sélection entre fils et projets',()=>{
 const {ide,app,open,read,write,$,recv,events}=bench();
 open();read('src/a.rs','original');write('Brouillon');
 const box=$('#devSource');box.scrollLeft=8;box.setSelectionRange(2,7,'backward');
 read('b.rs','module');ide.select('src/a.rs');
 assert.equal(box.selectionStart,2);assert.equal(box.selectionEnd,7);
 assert.equal(box.scrollLeft,8);
 app.thread='autre';ide.handle({type:'history'});
 recv('current',{project:'autreProjet',entries:[]});read('src/a.rs','Texte différent');
 app.thread='initial';ide.handle({type:'history'});
 recv('current',{project:'p',entries:[]});
 assert.equal(box.value,'Brouillon');assert.equal(box.selectionDirection,'backward');
 assert.equal(ide.ready(),false);
 app.prefs.mode='work';assert.equal(ide.project(),'');
 app.prefs.mode='dev';app.connection='atelier';assert.equal(ide.project(),'');
 assert.deepEqual(events.filter(e=>e.op==='dirty').map(e=>e.dirty),[true])
});
test('les réponses tardives ne remplacent ni un autre fichier sélectionné, ni une saisie récente',()=>{
 const {ide,open,read,write,recv,$}=bench();
 open();ide.openFile('a');read('b','B');
 recv('read',{path:'a',content:'A',revision:'a1'});
 assert.equal($('#devSource').value,'B');
 $('#devRefresh').onclick();
 write('modifié');
 recv('read',{path:'b',revision:'b2',content:'disque'});
 recv('read',{path:'b',project:'étranger',revision:'b3',content:'hors projet'});
 recv('read',{path:'b',thread:'étranger',revision:'b4',content:'autre fil'});
 assert.equal($('#devSource').value,'modifié');
 assert.equal(ide.session.tabs.get('b').revision,'r1')
});
test('enregistrement contrôlé avec BOM et CRLF, conflit, double clic et modification pendant la réponse',()=>{
 const {ide,open,read,write,events,errors,recv,$}=bench();
 const path='nom accentué.md';open();read(path,'\ufeffun\r\ndeux\r\n');
 assert.equal($('#devSource').value,'un\ndeux\n');
 write('un\ntrois\n');ide.save();ide.save();
 const saves=events.filter(e=>e.op==='save');assert.equal(saves.length,1);
 assert.equal(saves[0].revision,'r1');assert.equal(saves[0].content,'\ufeffun\r\ntrois\r\n');
 recv('save',{path,error:'Version périmée.',success:false});
 assert.equal(errors.at(-1),'Version périmée.');assert.equal($('#devSave').disabled,false);
 ide.save();write('plus récent');recv('save',{path,revision:'r2',patch:'+ trois'});
 assert.equal($('#devSource').value,'plus récent');assert.equal($('#devSave').disabled,false);
 ide.save();assert.equal(events.filter(e=>e.op==='save').at(-1).revision,'r2');
 recv('save',{path,revision:'r3'});
 assert.equal($('#devSave').disabled,true);
 assert.deepEqual(events.filter(e=>e.op==='dirty').map(e=>e.dirty),[true,false])
});
test('création sans écrasement et refus des fins de ligne mixtes en édition',()=>{
 const {ide,env,events,open,read,$}=bench();open();
 $('#devCreate').onclick();$('#modal').children.at(-1).value='tests\\calcul.rs';env.confirm();
 ide.save();const save=events.find(e=>e.op==='save');
 assert.equal(save.path,'tests/calcul.rs');assert.equal(save.revision,'');assert.equal(save.content,'');
 read('mixte.txt','a\r\nb\n');assert.equal($('#devSource').readOnly,true)
});
test('pagination, filtre et révocation d’un dossier supplémentaire',()=>{
 const {ide,open,events,recv,$}=bench();
 const entry=(i)=>({dir:false,path:'f'+i,name:'f'+i});
 open('p',{entries:Array.from({length:100},(_,i)=>entry(i)),more:true});
 const tree=$('#devTree');tree.children.at(-1).onclick();
 assert.equal(events.at(-1).offset,100);
 recv('list',{path:'',offset:0,entries:[entry(1)]});
 assert.ok(ide.session.pages.get('').pending);
 recv('list',{path:'',offset:100,entries:[entry(99),entry(100)],more:false});
 assert.equal(ide.session.pages.get('').entries.length,101);
 $('#devFilter').oninput({target:{value:'f100'}});assert.equal(tree.children.length,1);
 $('#devFilter').oninput({target:{value:''}});
 recv('grant',{level:'extended',grants:[{id:'ext',name:'Dossier'}]});
 tree.children.at(-1).onclick();assert.equal(events.at(-1).path,'@ext');
 recv('revoke',{level:'project',grants:[]});
 const count=events.length;ide.openFile('@ext/secret.txt');assert.equal(events.length,count)
});
test('la restauration relit le disque, conserve l’ordre et saute les fichiers absents ou interdits',()=>{
 const {ide,open,recv,events,$}=bench();
 open('p',{tabs:['src/outil.rs','lib.rs','absent.rs','@invalide/fichier','../hors-projet','lib.rs'],focus:'lib.rs'});
 assert.deepEqual(events.filter(e=>e.op==='read').map(e=>e.path),['src/outil.rs','lib.rs','absent.rs']);
 recv('read',{path:'lib.rs',content:'Version actuelle',revision:'nouveau'});
 recv('read',{path:'absent.rs',error:'Fichier absent.',success:false});
 recv('read',{path:'src/outil.rs',content:'Autre fichier',revision:'abc'});
 assert.equal($('#devSource').value,'Version actuelle');
 assert.equal(ide.session.focus,'lib.rs');
 assert.deepEqual([...ide.session.tabs.keys()],['src/outil.rs','lib.rs']);
 const persisted=events.filter(e=>e.op==='tabs').at(-1);
 assert.deepEqual([...persisted.tabs],['src/outil.rs','lib.rs']);
 assert.equal(persisted.focus,'lib.rs');
 assert.doesNotMatch(JSON.stringify(persisted),/Version actuelle|Autre fichier|nouveau|abc/)
});
test('seuls 12 chemins déjà enregistrés persistent, dont le dernier onglet actif',()=>{
 const {ide,open,events,read,write,$,env}=bench();
 open();
 for(let i=0;i<15;i++)read('chemin'+i,'privé');
 ide.select('chemin0');write('Brouillon privé');
 const last=events.filter(e=>e.op==='tabs').at(-1);
 assert.equal(last.tabs.length,12);assert.ok(last.tabs.includes('chemin0'));
 assert.equal(last.focus,'chemin0');assert.doesNotMatch(JSON.stringify(last),/privé/i);
 $('#devCreate').onclick();$('#modal').children.at(-1).value='nouveau.rs';env.confirm();
 assert.ok(!events.filter(e=>e.op==='tabs').at(-1).tabs.includes('nouveau.rs'))
});
test('la relecture du fichier concerné retire immédiatement sa propre alerte de conflit',()=>{
 const {ide,open,read,write,recv,$}=bench();
 open();read('a','initial');write('brouillon');ide.save();
 recv('save',{path:'a',error:'Conflit',success:false});
 const alert=$('#toast');alert.textContent='Conflit';alert.hidden=false;
 read('b','autre');assert.equal(alert.hidden,false);
 ide.select('a');$('#devRevert').onclick();
 recv('read',{path:'a',revision:'r2',content:'version disque'});
 assert.equal(alert.hidden,true);assert.equal($('#devSource').value,'version disque')
});
test('import d’une édition Python sélectionnée, annulation et ouverture de main.py en mode compact',()=>{
 const {ide,app,env,events,recv,$}=bench();
 env.innerWidth=660;app.thread='fil';
 const item={mode:'dev',thread:'fil',files:[{kind:'zip',name:'Projet.zip'},{kind:'code',name:'main.py'}]};
 app.turns=[{...item,id:'premier'},{...item,id:'dernier'},{...item,id:'autre',thread:'ancien'},
   {...item,id:'projet',project:'p'},{...item,id:'sanszip',files:[item.files[1]]}];
 ide.handle({type:'history'});recv('current',{project:''});
 const action=$('#devWelcome').children.at(-1);
 assert.equal(action.hidden,false);action.onclick();
 const select=$('#modal').children.at(-1);
 assert.equal(select.children.length,2);assert.equal(select.value,'dernier');
 select.value='premier';env.confirm();
 assert.equal(events.at(-1).turn,'premier');assert.equal(events.at(-1).op,'import');
 recv('import',{cancelled:true});assert.equal(ide.project(),'');
 action.onclick();env.confirm();
 recv('import',{project:'nouveau',name:'Issou-Python',level:'project',entries:[],tabs:['main.py'],focus:'main.py'});
 assert.equal(ide.project(),'nouveau');assert.equal($('#workspace').hidden,false);
 assert.equal(events.at(-1).op,'read');assert.equal(events.at(-1).path,'main.py');
 recv('read',{path:'main.py',content:'print(1)',revision:'r'});
 assert.equal($('#devSource').value,'print(1)')
});
test('un changement de fil pendant la sélection ne lance pas un import périmé',()=>{
 const {ide,app,env,events,$}=bench();
 app.thread='fil';app.turns=[{mode:'dev',thread:'fil',id:'exemple',files:[{kind:'zip',name:'Projet.zip'},{kind:'code',name:'main.py'}]}];
 ide.handle({type:'finished',turn:app.turns[0]});
 const action=$('#devWelcome').children.at(-1);
 assert.equal(action.hidden,false);action.onclick();
 app.thread='autre';env.confirm();
 assert.equal(events.some(e=>e.op==='import'),false);
 ide.layout();assert.equal(action.hidden,true)
});
test('la recherche de projet est explicite et ne remplace jamais le brouillon ouvert',()=>{
 const {ide,open,read,write,recv,events,errors,$}=bench();open();
 read('outil.rs','code\nfn somme()');write('ma version\nfn somme()');
 const filter=$('#devFilter');
 filter.value='somme';filter.oninput({target:filter});
 assert.equal(events.some(e=>e.op==='search'),false);
 filter.onkeydown({key:'Enter',target:filter,preventDefault(){}});
 const {ticket,op,query}=events.at(-1);assert.equal(op,'search');assert.equal(query,'somme');
 const hits=$('#modal').children.at(-1),summary=$('#modal').children.at(-2);
 const results={hits:[{path:'outil.rs',line:2,excerpt:'fn somme()'},{path:'../privé',line:12,excerpt:'refusé'},{path:'@xyz/lib.rs',line:1,excerpt:'non autorisé'}],truncated:true};
 recv('search',{ticket:ticket+1,results});assert.equal(hits.children.length,0);
 recv('search',{ticket,project:'autre',results});assert.equal(hits.children.length,0);
 recv('search',{ticket,results});assert.equal(hits.children.length,1);assert.match(summary.textContent,/60 premières/);
 hits.children[0].onclick();
 assert.equal($('#devSource').value,'ma version\nfn somme()');
 assert.equal($('#devSource').selectionStart,11);assert.match(errors.at(-1),/Brouillon conservé/);
 assert.equal(events.filter(e=>e.op==='read').length,1)
});
test('Ctrl Maj F, validation du texte, navigation hors arborescence et annulation',()=>{
 const {ide,env,open,events,recv,$}=bench();open();
 const ask=()=>ide.shortcut({key:'F',ctrlKey:true,shiftKey:true,preventDefault(){}});
 assert.ok(ask());
 const field=$('#modal').children.at(-3),hits=$('#modal').children.at(-1);
 for(const value of ['','   ','s'.repeat(81)]){field.value=value;env.confirm()}
 assert.equal(events.some(e=>e.op==='search'),false);
 field.value='m.[0]';env.confirm();
 const {ticket}=events.at(-1);
 recv('search',{ticket,results:{hits:[{path:'lib/deep.py',line:2,excerpt:'m.[0]'}]}});
 hits.children[0].onclick();assert.equal(events.at(-1).path,'lib/deep.py');
 recv('read',{path:'lib/deep.py',content:'foo\nm.[0]',revision:'ok'});
 assert.equal($('#devSource').selectionStart,4);
 ask();$('#modal').children.at(-3).value='annuler';env.confirm();env.modal.close();
 assert.equal(events.at(-1).op,'cancelSearch');assert.equal(events.at(-1).ticket,ticket+1)
});
test('terminal, envoi d’entrée, arrêt et séparation des projets',()=>{
 const {ide,open,events,recv,$}=bench();open();
 const command=$('#devCommand');
 command.value='echo A';$('#devRun').onclick();assert.equal(events.at(-1).op,'run');
 recv('run',{output:'A\n',done:false});
 command.value='réponse';$('#devRun').onclick();assert.equal(events.at(-1).content,'réponse');
 $('#devStop').onclick();assert.equal(events.at(-1).op,'stop');
 recv('run',{project:'autre',output:'B',done:true});assert.equal(ide.session.running,true);
 recv('run',{output:'Fin',done:true});assert.equal(ide.session.running,false);
 assert.match($('#devConsole').textContent,/A\nFin/);
 assert.equal($('#devStop').disabled,true)
});
test('les preuves du projet et le terminal agent restent liés à la bonne mission',()=>{
 const {ide,app,open,recv,$}=bench();open();
 app.active={id:'tour',project:'p',thread:'',label:'Contrôles'};
 recv('run',{id:'ancien',output:'périmé'});
 recv('run',{id:'tour',thread:'fil',output:'rejeté'});
 recv('run',{id:'tour',output:'Sortie réelle',done:true,success:false});
 assert.equal($('#devConsole').textContent,'Sortie réelle\nCommande en échec.\n');
 assert.equal(ide.session.running,false);
 const turn={mode:'dev',id:'tour',project:'p',extra:{workspace:true,tests:3,revision:'0123456789ab',verified:true}};
 app.turns.push(turn);app.active=null;
 ide.handle({type:'finished',turn});
 const proof=$('#devChecks').children[0];
 assert.equal(proof.dataset.result,'passed');
 assert.equal(proof.children[2].textContent,'3 tests · révision 0123456789')
});
test('recherche, Échap prioritaire, comparaison et navigation dans les diagnostics',()=>{
 const {ide,open,read,$}=bench();open();read('src/f.rs','abc\nxyz abc\n');
 $('#devSearch').onclick();$('#devFind').value='abc';$('#devFind').oninput();$('#devNext').onclick();
 assert.equal($('#devSource').selectionStart,8);
 assert.equal(ide.shortcut({key:'Escape',preventDefault(){}}),true);
 assert.equal($('#devSearchBar').hidden,true);
 assert.match(ide.previewChange('a\nb\nc','a\nd\nc'),/- b\n\+ d/);
 for(const line of [' --> src/f.rs:2:4','src/f.rs(2,4): error',' File "src/f.rs", line 2']){
   const loc=ide.diagnostic(line);
   assert.equal(loc.path,'src/f.rs');assert.equal(loc.line,2);
   ide.openFile(loc.path,loc.line);
   assert.equal($('#devSource').selectionStart,4)
 }
 for(const line of ['../favoris:1:0','/privé/a:2','C:\\dossier\\a:1:0','src/f.rs:0:1'])assert.equal(ide.diagnostic(line),undefined)
});
