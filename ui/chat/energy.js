'use strict';

// La grille garde la sphère au centre. J'anime uniquement sa matière,
// à partir de l'activité du tour affiché et des frappes dans le compositeur.
const energy=(()=>{
 const canvas=document.getElementById('energy'),ctx=canvas.getContext('2d');
 const tau=2*Math.PI,{sin,cos}=Math;
 let cloud=null,frame=null,previous=null,chat,thread;
 let time=0,flow=0,typingUntil=0,finishedAt=-Infinity;
 let focus=0,thinking=0,waves=0,typing=0;

 function phase(){
   if(chat.opening)return 'loading';
   const active=chat.active;
   if(!active||active.thread!==chat.thread||active.other||active.stopping)return 'idle';
   const last=active.activity?.at(-1);
   if(!last)return active.text?'model':'loading';
   return last.state==='running'?last.phase:'idle'
 }

 function onInput(){
   if(frame!==null)typingUntil=time+.85
 }

 function finish(turn){
   if(frame===null||turn.thread!==chat.thread||turn.status!=='done')return;
   const active=chat.active;
   if(active&&active.id===turn.id&&!active.other&&!active.stopping)finishedAt=time
 }

 function advance(dt){
   const current=phase(),ease=1-Math.exp(-dt*3);
   time+=dt;
   focus+=(Number(current==='loading')-focus)*ease;
   thinking+=(Number(current==='thinking')-thinking)*ease;
   waves+=(Number(current==='model')-waves)*ease;
   typing+=(Number(time<typingUntil)-typing)*(1-Math.exp(-dt*6));
   // J'intègre la vitesse pour que les filaments ne sautent pas de position
   // quand le moteur passe de la réflexion à la rédaction.
   flow+=dt*(.72+1.35*thinking+.38*waves)
 }

 // Je fabrique une fois la brume à partir d'un bruit de valeur. Les deux
 // déformations du champ donnent des volutes sans contours circulaires nets.
 function mist(){
   const tile=document.createElement('canvas'),size=160;
   tile.width=tile.height=size;
   const brush=tile.getContext('2d'),image=brush.createImageData(size,size);
   const grid=Float32Array.from({length:128*128},()=>Math.random()-.5);
   function noise(u,v){
     const i=Math.floor(u),j=Math.floor(v),a=u-i,b=v-j;
     const s=a*a*(3-2*a),t=b*b*(3-2*b);
     const left=i&127,right=(i+1)&127,top=(j&127)*128,bottom=((j+1)&127)*128;
     return (1-t)*((1-s)*grid[top+left]+s*grid[top+right])
       +t*((1-s)*grid[bottom+left]+s*grid[bottom+right])
   }
   function detail(u,v){
     return noise(u,v)+.5*noise(2.1*u,2.1*v)+.25*noise(4.3*u,4.3*v)+.125*noise(8.7*u,8.7*v)
   }
   for(let j=0;j<size;j++)for(let i=0;i<size;i++){
     const u=i/size*2-1,v=j/size*2-1,falloff=1-u*u-v*v;
     if(falloff<=0)continue;
     const a=4*u+1.5*detail(3*u,3*v),b=4*v+1.5*detail(3*u+12,3*v);
     const density=.62+detail(a+detail(a,b),b+detail(a+23,b));
     const k=4*(i+j*size);
     image.data[k]=image.data[k+1]=image.data[k+2]=255;
     image.data[k+3]=155*density*density*falloff*falloff*falloff
   }
   brush.putImageData(image,0,0);
   return tile
 }

 // Chaque faisceau décrit une boucle inclinée dans l'espace. Je fais varier
 // sa latitude et l'écart de ses fibres, puis je projette les points sur le fond.
 const samples=112,latitude=new Float32Array(samples),longitude=new Float32Array(samples);
 const twist=new Float32Array(samples);
 function plasma(t){
   for(let i=0;i<7;i++){
     const phase=i*2.4,drift=t*(.07+.013*i);
     // Je partage la ligne centrale entre les fibres d'un même faisceau.
     for(let k=0;k<samples;k++){
       const a=k*tau/samples,wave=sin(2*a+phase-drift);
       twist[k]=sin(3*a+phase+drift);
       latitude[k]=.45*wave+.24*twist[k]+.1*sin(5*a+drift);
       longitude[k]=a+.4*wave
     }
     ctx.save();
     ctx.rotate(phase+.19*sin(drift+phase));
     for(let j=-6;j<=6;j++){
       const strand=(j+.33*sin(j*4+phase))/6;
       ctx.beginPath();
       for(let k=0;k<samples;k++){
         const b=latitude[k]+strand*(.11+.13*twist[k]);
         const radius=.92+.07*twist[k]+.05*strand;
         const a=longitude[k]+.11*strand,ring=radius*cos(b);
         const u=ring*cos(a),v=radius*sin(b),z=ring*sin(a);
         ctx.lineTo(u+.08*sin(v*6+drift+phase),v*.8+z*.6+.082*sin(6*u-drift+.16*strand))
       }
       ctx.closePath();
       ctx.globalAlpha=.16-.10*Math.abs(strand);
       ctx.lineWidth=j===0?.014:.007;
       ctx.stroke()
     }
     ctx.restore()
   }
 }

 // Je diffuse une onde sans bord franc. Elle disparaît avant de toucher
 // la limite du canevas, même au maximum de la respiration.
 function ripple(progress,opacity){
   const r=.26+progress*1.48;
   const light=ctx.createRadialGradient(0,0,r-.24,0,0,r+.24);
   light.addColorStop(0,'transparent');
   light.addColorStop(.52,'white');
   light.addColorStop(1,'transparent');
   ctx.fillStyle=light;
   ctx.globalAlpha=opacity*sin(progress*Math.PI)**2;
   ctx.fillRect(-2,-2,4,4)
 }

 function paint(){
   const size=canvas.width,scale=size*.206;
   const breath=sin(time*.77);
   const end=Math.min(1,(time-finishedAt)/1.65);
   const pulse=sin(end*Math.PI)**2;
   const radius=scale*(1+.029*breath-.14*focus+.035*pulse);
   cloud??=mist();
   ctx.clearRect(0,0,size,size);
   ctx.save();
   ctx.translate(size/2,size/2);
   ctx.scale(radius,radius);
   const core=1.6-.66*focus;
   ctx.globalAlpha=.52+.44*focus;
   ctx.drawImage(cloud,-core,-core,2*core,2*core);
   ctx.save();
   ctx.globalAlpha=.58+.16*typing;
   ctx.rotate(-flow*.042);
   ctx.drawImage(cloud,-2.14,-2.14,4.28,4.28);
   ctx.rotate(flow*.1+2);
   ctx.globalAlpha=.45;
   ctx.drawImage(cloud,-1.7,-1.7,3.4,3.4);
   ctx.restore();
   ctx.strokeStyle='#fff';
   plasma(flow);
   if(waves>.01){
     ripple((time/3.6)%1,.3*waves);
     ripple((time/3.6+.5)%1,.3*waves)
   }
   if(end<1)ripple(end,.54);
   ctx.fillStyle='#fff';
   for(let i=0;i<54;i++){
     const life=(i*.413+time*(.045+.006*(i%7)))%1;
     const a=i*2.4+flow*.06,r=.63+1.14*life+.19*sin(i*3.1);
     ctx.globalAlpha=.86*sin(life*Math.PI)**2;
     ctx.beginPath();
     ctx.arc(r*cos(a),r*sin(a),.004+.002*(i%4),0,tau);
     ctx.fill()
   }
   ctx.restore();
   // Le masque prend la couleur intermédiaire de la transition CSS du mode.
   ctx.save();
   ctx.globalCompositeOperation='source-in';
   ctx.globalAlpha=Math.min(1,.82+.055*breath+.16*typing+.1*thinking+.08*waves+.2*pulse);
   ctx.fillStyle=getComputedStyle(canvas).color;
   ctx.fillRect(0,0,size,size);
   ctx.restore()
 }

 function tick(now){
   previous??=now;
   if(now-previous>=40){
     advance(Math.min(.1,(now-previous)/1000));
     previous=now;
     paint()
   }
   frame=requestAnimationFrame(tick)
 }
 function sync(animate,state){
   if(!ctx)return;
   chat=state;
   if(!animate||document.hidden||thread!==chat.thread){
     thread=chat.thread;
     typingUntil=0;finishedAt=-Infinity;
     focus=thinking=waves=typing=0
   }
   if(!animate||document.hidden){
     if(frame!==null)cancelAnimationFrame(frame);
     frame=null;previous=null;
     if(!document.hidden)paint()
   }else if(frame===null){
     paint();frame=requestAnimationFrame(tick)
   }
 }
 return {sync,onInput,finish,get running(){return frame!==null}}
})();
