'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');

// Je pilote la vraie boucle avec une horloge manuelle. Le diagnostic WebView
// complète ces tests avec la cascade CSS, les préférences et la souris.
const script=readFileSync(join(__dirname,'energy.js'),'utf8');
function scene({hidden=false,canvasAvailable=true}={}){
 const queue=new Map(),chat={thread:'fil',active:null};
 let id=0,now=0;
 const draw={
   frames:0,clouds:0,save(){},restore(){},translate(x,y){this.center=[x,y]},
   scale(x){this.radius=x},rotate(a){this.rotations.push(a)},
   clearRect(){this.rotations=[];this.ripples=[]},
   beginPath(){},closePath(){},arc(){},fill(){},stroke(){},lineTo(){},
   drawImage(){},
   createRadialGradient(x,y,r){this.ripples.push(r);return {addColorStop(){}}},
   fillRect(){
     if(typeof this.fillStyle!=='string')return;
     this.frames++;this.tint=this.fillStyle;this.brightness=this.globalAlpha
   },
   createImageData:(w,h)=>({data:new Uint8ClampedArray(4*w*h)}),
   putImageData(image){this.clouds++;assert.ok(image.data.some((v,i)=>i%4===3&&v>0))}
 };
 const canvas={style:{color:'#ffb530'},width:640,getContext:()=>canvasAvailable?draw:null};
 const env={
   Math,document:{hidden,getElementById:()=>canvas,createElement:()=>({getContext:()=>draw})},
   getComputedStyle:()=>canvas.style,
   requestAnimationFrame:cb=>{queue.set(++id,cb);return id},
   cancelAnimationFrame:key=>queue.delete(key)
 };
 const energy=vm.runInNewContext(script+'\nenergy',env);
 function advance(ms=50){
   assert.equal(queue.size,1);
   const [cb]=queue.values();queue.clear();
   now+=ms;cb(now)
 }
 function run(steps){for(let i=0;i<steps;i++)advance()}
 const sync=(enabled=true)=>energy.sync(enabled,chat);
 sync();
 if(energy.running)advance(0);
 return {energy,env,chat,draw,canvas,advance,run,queue,sync}
}

test('la saisie éclaire brièvement le plasma, sans déplacer le centre ni recréer la brume',()=>{
 const {energy,draw,run,canvas}=scene();
 const before=draw.brightness;
 energy.onInput();run(10);
 assert.ok(draw.brightness>before+.1);
 run(30);
 assert.ok(draw.brightness<before+.08);
 assert.deepEqual(draw.center,[320,320]);
 assert.equal(canvas.style.transform,undefined);
 assert.equal(draw.clouds,1)
});

test('la matière se concentre au chargement, accélère en réflexion et ondule en génération',()=>{
 const {chat,draw,advance,run}=scene();
 const radius=draw.radius;
 advance();
 const idle=Math.abs(draw.rotations[0]);
 const step={phase:'loading',state:'running'};
 chat.active={id:'a',thread:'fil',activity:[step]};
 run(18);
 assert.ok(draw.radius<.91*radius);
 assert.equal(draw.ripples.length,0);
 step.phase='thinking';run(20);
 const angle=draw.rotations[0];advance();
 assert.ok(Math.abs(draw.rotations[0]-angle)>idle*2);
 assert.ok(draw.radius>.98*radius);
 assert.equal(draw.ripples.length,0);
 step.phase='model';run(5);
 const wave=draw.ripples[0];advance();
 assert.equal(draw.ripples.length,2);
 assert.ok(draw.ripples[0]>wave);
 step.state='waiting';run(35);
 assert.equal(draw.ripples.length,0);
 assert.deepEqual(draw.center,[320,320])
});

test('la diffusion sans journal anime le bon fil et les effets ne suivent pas un changement de conversation',()=>{
 const {chat,draw,run,sync}=scene();
 chat.active={id:'a',thread:'fil',text:'Premier mot'};
 run(4);assert.equal(draw.ripples.length,2);
 chat.thread='autre';sync();run(3);
 assert.equal(draw.ripples.length,0);
 chat.thread='fil';chat.active.stopping=true;sync();run(3);
 assert.equal(draw.ripples.length,0)
});

test('une seule impulsion pour le tour réussi, aucune pour un échec, un arrêt ou un autre fil',()=>{
 const {chat,energy,draw,advance,run}=scene();
 const turn={id:'a',thread:'fil',status:'done'};
 for(const change of [{status:'cancelled'},{status:'error'},{status:'partial'},{id:'ancien'},{thread:'ailleurs'}]){
   chat.active={id:'a',thread:'fil'};
   energy.finish({...turn,...change});chat.active=null;
   advance();assert.equal(draw.ripples.length,0)
 }
 chat.active={...turn,stopping:true};energy.finish(turn);
 chat.active=null;advance();assert.equal(draw.ripples.length,0);
 chat.active={...turn};energy.finish(turn);chat.active=null;
 run(12);assert.equal(draw.ripples.length,1);
 run(24);assert.equal(draw.ripples.length,0)
});

test('une seule boucle après réactivation, aucune en arrière-plan ou si les animations sont coupées',()=>{
 const {energy,env,queue,chat,draw,canvas,sync,advance}=scene({hidden:true});
 assert.equal(queue.size,0);assert.equal(draw.frames,0);
 env.document.hidden=false;
 sync();sync();advance(0);
 assert.equal(energy.running,true);
 env.document.hidden=true;sync();
 assert.equal(energy.running,false);assert.equal(queue.size,0);
 const turn={id:'a',thread:'fil',status:'done'};
 chat.active=turn;energy.finish(turn);chat.active=null;
 env.document.hidden=false;sync();advance(60000);advance();
 assert.equal(draw.ripples.length,0);
 canvas.style.color='#bc9aff';sync(false);
 assert.equal(draw.tint,'#bc9aff');
 const count=draw.frames;
 energy.onInput();assert.equal(draw.frames,count);
 assert.equal(queue.size,0);
 sync();sync();advance();assert.equal(draw.clouds,1)
});

test('si le dessin 2D est indisponible, le fond CSS reste en place sans boucle',()=>{
 const {energy,queue}=scene({canvasAvailable:false});
 assert.equal(energy.running,false);
 assert.equal(queue.size,0)
});
