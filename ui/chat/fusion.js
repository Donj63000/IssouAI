'use strict';
// Une scène locale, sans texture ni requête réseau. L’écharpe et les orbites
// utilisent le même maillage. Seuls leurs paramètres changent entre deux poses.
const Fusion=(()=>{
 const tau=2*Math.PI;
 const pigment={porcelaine:[1,.875,.675],encre:[.09,.062,.088],œil:[1,.93,.8],museau:[.127,.074,.08]};
 const teintes={chat:[1,.59,.13],work:[.65,.38,1],dev:[1,.265,.12]};
 const clamp=x=>Math.min(1,Math.max(0,x));
 function fade(x){const t=clamp(x);return t*t*(3-2*t)}

 function panda(){
   // Surface de tête en poire. Je projette les traits du visage directement
   // sur les joues pour qu’ils suivent leur courbure sous tous les angles.
   const mesh=[],indices=[];
   function patch(rings,sides,tint,point){
     const first=mesh.length/9;
     for(let v=0;v<=rings;v++){
       for(let u=0;u<=sides;u++){
         const k=first+v*(sides+1)+u;
         mesh.push(...point(tau*u/sides,v/rings),...tint);
         if(u&&v)indices.push(k-sides-2,k-1,k,k-sides-2,k,k-sides-1)
       }
     }
   }
   function ball(x,y,z,w,h,d,c,head=false){
     patch(head?26:14,head?44:24,c,(a,b)=>{
       const v=b*Math.PI,ny=Math.cos(v),nx=Math.cos(a)*Math.sin(v),nz=Math.sin(a)*Math.sin(v);
       return [x+nx*w*(head?1-.145*ny:1),y+ny*h,z+nz*d,nx/w,ny/h,nz/d]
     })
   }
   function paint(x,y,w,h,angle,c,depth){
     const cos=Math.cos(angle),sin=Math.sin(angle);
     patch(6,28,c,(a,b)=>{
       const u=b*w*Math.cos(a),v=b*h*Math.sin(a),X=x+u*cos-v*sin,Y=y+u*sin+v*cos;
       const ny=(Y-.064)/.585,nx=X/(.74*(1-.145*ny)),nz=Math.sqrt(Math.max(.01,1-ny*ny-nx*nx));
       return [X,Y,.565*nz+depth,nx,ny,nz]
     })
   }
   const {porcelaine:ivory,encre:ink,œil:eye,museau:nose}=pigment;
   ball(0,.064,0,.74,.585,.565,ivory,true);
   for(const s of [-1,1]){
     ball(.511*s,.489,-.112,.222,.237,.151,ivory);
     ball(.516*s,.505,-.049,.175,.183,.131,ink);
     // Le regard volontaire du panda du logo.
     paint(.303*s,.113,.202,.139,-.44*s,ink,.006);
     paint(.249*s,.144,.078,.073,-.33*s,eye,.013);
     paint(.216*s,.165,.037,.039,0,ink,.018);
     paint(.193*s,.177,.012,.012,0,eye,.023);
     paint(.269*s,.223,.201,.039,.434*s,ink,.027);
     paint(.065*s,-.141,.088,.016,-.488*s,nose,.018);
   }
   ball(0,-.021,.561,.103,.057,.058,nose);
   paint(0,-.073,.012,.045,0,nose,.017);
   return {mesh,indices}
 }

 function ribbons(){
   const mesh=[],indices=[];
   for(let band=0;band<4;band++){
     // Une bande principale et ses deux pans, puis les anneaux du cœur.
     for(let i=0;i<=144;i++){
       for(let j=0;j<=4;j++){
         const k=mesh.length/3;
         mesh.push(i/144,j/2-1,band);
         if(i&&j)indices.push(k-6,k-1,k,k-6,k,k-5)
       }
     }
   }
   return {mesh,indices}
 }
 function stars(){
   // Répartition reproductible. Chaque préfixe reste équilibré si je baisse
   // le nombre de particules pendant que le modèle sollicite la carte.
   let seed=505;
   function sample(){seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296}
   const mesh=[],links=[];
   for(let i=0;i<4800;i++){
     const arm=i%4,t=sample(),u=sample(),v=sample();
     mesh.push(t,arm,u,v);
   }
   // Relier seulement les grandes étoiles d’un même bras, voisines dans l’espace.
   for(let arm=0;arm<4;arm++){
     const path=[];
     // Ne jamais relier une étoile du fond à celles des bras en rotation.
     for(let i=arm;i<220;i+=4)if(mesh[i*4+3]>.56&&mesh[i*4+2]<.84)path.push(i);
     path.sort((a,b)=>mesh[a*4]-mesh[b*4]);
     for(let n=1;n<path.length;n++){
       const a=path[n-1],b=path[n];
       if(mesh[b*4]-mesh[a*4]<.09)links.push(a,b)
     }
   }
   return {mesh,links}
 }

 const common=`#version 300 es
 precision highp float;
 uniform float t,core,galaxy,beat,alertness,aspect,px;
 uniform vec3 tint;
 const float tau=6.28318530718;
 mat2 spin(float a){float s=sin(a),c=cos(a);return mat2(c,s,-s,c);}
 vec4 project(vec3 p){
   return vec4(p.x/aspect,p.y,-p.z*.27,1.05-.14*p.z);
 }
 vec3 lightColor(){
   vec3 amber=mix(vec3(1.,.56,.105),vec3(1.,.22,.025),alertness);
   return mix(amber,vec3(.535,.225,1.),galaxy);
 }
 vec3 orbit(float theta,float ring,float r){
   vec3 p=vec3(r*cos(theta),0.,r*sin(theta));
   p.yz=spin(-.48+ring*.18+.14*sin(t*.71+ring))*p.yz;
   p.xy=spin(.35+ring*1.12+.32*sin(t*.53+ring))*p.xy;
   return p;
 }
 `;
 const portrait=common+`
 layout(location=0) in vec3 position;
 layout(location=1) in vec3 normal;
 layout(location=2) in vec3 color;
 out vec3 shade;
 void main(){
   vec3 p=position,n=normalize(normal);
   mat2 yaw=spin(-.185-.20*sin(t*1.22)-core*1.3);
   mat2 tilt=spin(.12+.057*sin(t*1.9));
   p.xz=yaw*p.xz; n.xz=yaw*n.xz;
   p.xy=tilt*p.xy; n.xy=tilt*n.xy;
   p.y+=.028*sin(t*1.9);
   p*=1.-smoothstep(.0,.83,core);
   float key=max(0.,dot(n,normalize(vec3(-.48,.67,.67))));
   float rim=pow(clamp(1.-n.z,0.,1.),2.);
   float gloss=pow(max(0.,dot(n,normalize(vec3(-.32,.42,.88)))),24.);
   vec3 bounce=vec3(1.,.055,.03)*smoothstep(.24,1.,-n.y);
   shade=color*(vec3(.69,.61,.68)+.44*key+.27*bounce)
       +.16*gloss + rim*(.45*lightColor()+.25*bounce)+core*core;
   gl_Position=project(p);
 }
 `;
 const opaque=`#version 300 es
 precision mediump float;
 in vec3 shade;
 out vec4 pixel;
 void main(){pixel=vec4(shade,1.);}
 `;
 const silk=common+`
 layout(location=0) in vec3 uv;
 out vec3 shade;
 void main(){
   float u=uv.x,v=uv.y,b=uv.z;
   float a=tau*u;
   float wind=sin(a*1.2-t*2.7);
   // Les deux pans s’enroulent sans coupe en orbites inclinées.
   vec3 cloth=vec3( .71*cos(a),-.418+.075*v+.126*cos(a),.592*sin(a) );
   cloth.xz*=1.08-.08*v*v;
   cloth.y+=.027*sin(a*2.+t*2.);
   if(b==1.||b==2.){
     float f=b-1.;
     cloth=vec3(-.38-u*(.85-.15*f),-.434-.118*f-.13*u+.067*wind,
                .265+.132*cos(u*3.1+t*1.77)-f*.132);
     cloth.y+=v*(.118-.071*u*f)-.084*pow(u,15.);
     cloth.x+=v*.055;
   }
   vec3 p=cloth;
   if(b==3.)p*=0.;
   float r=.95-.09*b;
   float h=core*(1.-galaxy);
   // Fermeture exacte des anneaux autour du noyau.
   float curve=b==1.||b==2.?a+2.32:a;
   vec3 loop=orbit(curve,b,r*(1.+.031*v)+.025*beat);
   float theta=.31*t+4.4*u+b*tau/4.;
   vec3 arm=vec3(cos(theta),0.,sin(theta))*(.15+1.23*u+.009*v);
   arm.yz=spin(-.455+.154*sin(t*.61))*arm.yz;
   arm.xy=spin(.28+.14*sin(t*.3))*arm.xy;
   p=mix(p,loop,core);
   p=mix(p,arm,galaxy);
   float stripe=sin(a*2.+t*1.3+v*1.9);
   vec3 red=vec3(.91,.03,.095)*(.92+.20*stripe+.12*wind)
         +vec3(.42,.14,.026)*pow(max(0.,.9-v*v),3.);
   float spark=pow(max(0.,cos(curve-t*(1.9+.3*b)-b*1.9)),24.);
   vec3 wire=mix(lightColor(),mix(tint,vec3(.25,.55,1.),.58),b/4.)*(.75+spark+.3*h);
   wire=mix(wire,vec3(.68,.34,1.)*(.59+spark),galaxy);
   wire+=pow(1.-abs(v),2.)*(.44+spark);
   shade=mix(red,wire,core);
   shade*=1.-galaxy*(.4+.55*u);
   gl_Position=project(p);
 }
 `;
 const dust=common+`
 layout(location=0) in vec4 seed;
 out vec4 star;
 void main(){
   float u=seed.x,b=seed.y,j=seed.z-.5,k=seed.w-.5;
   float a=.31*t+4.4*u+b*tau/4.;
   float bright=step(.97,seed.w);
   float r=.13+1.25*u;
   vec3 p=vec3(cos(a+j*.37),j*(.033+.19*u),sin(a+j*.37))*(r+k*.143);
   p.yz=spin(-.455+.154*sin(t*.61))*p.yz;
   p.xy=spin(.28+.14*sin(t*.3))*p.xy;
   vec3 coil=orbit(u*tau,b,.95-.09*b+j*.06);
   float along=pow(max(0.,cos(u*tau-t*(1.9+.3*b)-b*1.9)),4.);
   p=mix(coil,p,galaxy);
   vec3 cloud=vec3(sin(72.*u+k*12.+.11*t)*1.58,cos(71.*k+.18*t)*1.04,sin(j*77.));
   float stationary=step(.84,seed.z);
   p=mix(cloud,p,core*(1.-stationary));
   if(stationary<.5)p*=1.+.07*beat;
   vec4 clip=project(p);
   float scint=.77+.23*sin(t*2.7+u*871.);
   float power=mix(.14,.46*galaxy+.33*along+.08,core);
   power=mix(power,.36,bright)*scint;
   float warm=smoothstep(.04,.87,u);
   vec3 color=mix(vec3(1.,.85,.56),mix(lightColor(),tint,.5+.43*sin(b*2.)),warm);
   vec3 violet=mix(vec3(.34,.24,1.),vec3(.92,.44,1.),.46+.41*sin(11.*u+b*2.));
   color=mix(color,mix(vec3(.86,.64,1.),violet,warm),galaxy);
   star=vec4(color+bright*.29,power*(1.+beat*.5));
   if(stationary>.5)star.a*=.35;
   if(core<.7&&p.z>.36)star.a*=.12;
   gl_Position=clip;
   gl_PointSize=clamp((1.1+2.*u+bright*3.8)*px/clip.w,1.,13.);
 }
 `;
 const dustLight=`#version 300 es
 precision mediump float;
 in vec4 star;
 uniform float links;
 out vec4 pixel;
 void main(){
   if(links>0.){pixel=vec4(star.rgb,.095*links);return;}
   vec2 p=gl_PointCoord*2.-1.;
   float r=dot(p,p);
   pixel=vec4(star.rgb,star.a*(exp(-r*4.)+.7*exp(-r*21.)));
 }
 `;
 const aura=common+`
 out vec2 uv;
 void main(){
   vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);
   uv=p*vec2(aspect,1.);
   gl_Position=vec4(p,.98,1.);
 }
 `;
 const plasma=common+`
 in vec2 uv;
 out vec4 pixel;
 void main(){
   vec3 gold=vec3(1.,.69,.2);
   float pulse=sin(t*(3.+alertness*3.));
   float energy=core*(.91+.067*pulse+.24*beat);
   float radius=.243+.024*pulse+.016*beat-.154*galaxy;
   float r=length(uv);
   float edge=abs(r-radius);
   float haze=exp(-r*2.15);
   float glow=exp(-r*5.2);
   vec3 light=lightColor();
   vec3 col=(.31*haze+glow*1.75)*light;
   float a=atan(uv.y,uv.x);
   float filaments=sin(a*6.+t*1.3+23.*r)*sin(11.*a-t*3.-15.*r);
   col+=exp(-edge*(23.+10.*filaments))*(light+.38*gold);
   col+=(1.-smoothstep(0.,.13,edge))*gold*.19;
   col+=vec3(1.,.81,.69)*(1.-smoothstep(radius*.2,radius,r))*1.28;
   col+=exp(-abs(uv.y+.04*uv.x)*73.-abs(uv.x)*1.88)*light*.97;
   col+=exp(-abs(r-.78*beat)*58.)*beat*.68*gold;
   // Le disque de poussière épouse l’inclinaison des particules.
   vec2 disk=spin(-.28-.14*sin(t*.3))*uv;
   disk.y/=max(.25,sin(.455-.154*sin(t*.61)));
   float rho=length(disk);
   float swirl=atan(disk.y,disk.x)-.31*t-(rho-.15)*3.58;
   float nebula=pow(max(0.,.5+.5*cos(swirl*4.)),3.)*exp(-rho*1.55);
   col+=galaxy*(.4*nebula+.105*exp(-rho))*vec3(.36,.1,1.);
   col=energy*col+mix(tint,light,.4)*haze*.24;
   // J’accorde le fond du halo au fond du fil (#121114).
   pixel=vec4(col+vec3(18.,17.,20.)/255.,1.);
   gl_FragDepth=(r<radius&&core>.86)?.5:1.;
 }
 `;

 // Départ et passage d’un rôle à l’autre dans la même scène. Les deux
 // courbes décrivent les raccords panda → noyau et noyau → galaxie.
 function pose(phase,ms,age){
   if(phase==='done'||phase==='cancelled'||phase==='partial'||phase==='error')return [0,0,0];
   const correction=phase==='correction';
   const sec=ms*.001;
   const unfold=fade((sec-1.42)/2.12);
   const explore=phase==='search'||phase==='export';
   const intro=phase==='loading'?0:unfold;
   const relay=fade(1-age/930);
   const drift=.5+.5*Math.sin(.48*sec-3.85);
   // Les anneaux restent nets durant la réflexion explicite. La galaxie
   // se forme au relais et pendant l’exploration des sources.
   const galaxy=explore?1:correction||phase==='thinking'?0:Math.max(fade((drift-.39)*1.82),relay*.82);
   return [intro,galaxy*intro,correction?1:0];
 }

 function painter(canvas){
   const gl=canvas.getContext('webgl2',{
     alpha:false,antialias:true,depth:true,stencil:false,
     preserveDrawingBuffer:false,powerPreference:'low-power'
   });
   if(!gl)throw Error('WebGL 2 indisponible');
   const resources=[];
   function release(){
     while(resources.length)resources.pop()();
     if(!gl.isContextLost())gl.getExtension('WEBGL_lose_context')?.loseContext()
   }
   function resource(obj,drop){
     if(!obj)throw Error('Ressource graphique indisponible');
     resources.push(()=>drop.call(gl,obj));
     return obj
   }
   function compile(type,src){
     const shader=resource(gl.createShader(type),gl.deleteShader);
     gl.shaderSource(shader,src);gl.compileShader(shader);
     return shader
   }
   function pipeline(vertex,fragment,data,widths){
     const id=resource(gl.createProgram(),gl.deleteProgram);
     const vs=compile(gl.VERTEX_SHADER,vertex),fs=compile(gl.FRAGMENT_SHADER,fragment);
     gl.attachShader(id,vs);gl.attachShader(id,fs);gl.linkProgram(id);
     const vao=resource(gl.createVertexArray(),gl.deleteVertexArray);
     gl.bindVertexArray(vao);
     const locations={};
     function buffer(kind,array){
       gl.bindBuffer(kind,resource(gl.createBuffer(),gl.deleteBuffer));
       gl.bufferData(kind,array,gl.STATIC_DRAW)
     }
     if(data){
       buffer(gl.ARRAY_BUFFER,new Float32Array(data.mesh));
       const stride=widths.reduce((x,y)=>x+y,0);
       let offset=0;
       widths.forEach((size,i)=>{
         gl.enableVertexAttribArray(i);
         gl.vertexAttribPointer(i,size,gl.FLOAT,false,stride*4,offset*4);
         offset+=size
       });
       buffer(gl.ELEMENT_ARRAY_BUFFER,new Uint16Array(data.indices||data.links));
     }
     function check(){
       if(!gl.getProgramParameter(id,gl.LINK_STATUS)){
         throw Error(gl.getShaderInfoLog(vs)||gl.getShaderInfoLog(fs)||gl.getProgramInfoLog(id)||'Programme graphique indisponible')
       }
       for(const key of ['t','aspect','core','galaxy','beat','alertness','px','tint','links']){
         locations[key]=gl.getUniformLocation(id,key)
       }
     }
     function use(state){
       gl.useProgram(id);gl.bindVertexArray(vao);
       for(const key in state){
         const loc=locations[key];
         if(loc==null)continue;
         if(key==='tint')gl.uniform3fv(loc,state[key]);else gl.uniform1f(loc,state[key])
       }
     }
     const size=data?.indices?.length,linkCount=data?.links?.length;
     function draw(state){
       use(state);
       if(size)gl.drawElements(gl.TRIANGLES,size,gl.UNSIGNED_SHORT,0);
       else gl.drawArrays(gl.TRIANGLES,0,3)
     }
     function particles(state,limit){
       use(state);
       if(state.galaxy>.025){
         gl.uniform1f(locations.links,state.galaxy);
         gl.drawElements(gl.LINES,linkCount,gl.UNSIGNED_SHORT,0)
       }
       gl.uniform1f(locations.links,0);
       gl.drawArrays(gl.POINTS,0,limit)
     }
     return {check,draw,particles}
   }

   try{
     const halo=pipeline(aura,plasma);
     const face=pipeline(portrait,opaque,panda(),[3,3,3]);
     const scarf=pipeline(silk,opaque,ribbons(),[3]);
     const sky=pipeline(dust,dustLight,stars(),[4]);
     for(const shader of [halo,face,scarf,sky])shader.check();
     gl.enable(gl.DEPTH_TEST);gl.depthFunc(gl.LEQUAL);
     gl.blendFunc(gl.SRC_ALPHA,gl.ONE);
     const draw=(state,quality)=>{
       // La petite scène reste nette après réduction des anneaux et des étoiles.
       const scale=quality===2?Math.max(2,Math.min(devicePixelRatio||1,3)):quality===1?1.5:1;
       const w=Math.min(488,Math.round(canvas.clientWidth*scale)),h=Math.min(320,Math.round(canvas.clientHeight*scale));
       if(!w||!h||gl.isContextLost())return false;
       if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}
       gl.viewport(0,0,w,h);
       gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
       state.aspect=w/h;state.px=h/196;
       halo.draw(state);
       if(state.core<.83)face.draw(state);
       scarf.draw(state);
       gl.depthMask(false);gl.enable(gl.BLEND);
       sky.particles(state,quality===2?4800:quality===1?3000:1700);
       gl.disable(gl.BLEND);gl.depthMask(true);
       return true
     };
     return {draw,release}
   }catch(error){release();throw error}
 }

 function create(stage,mode,report){
   const canvas=stage.querySelector('canvas'),state={t:0,core:0,galaxy:0,beat:0,alertness:0,tint:teintes[mode]};
   const stats={frames:0,first:0,last:0,pauses:0,level:2};
   let gpu,frame=0,broken=false,visible=false,enabled=false,paused=false;
   let phase='loading',changed=0,spark=-1e4,origin=0,base=0;
   let prev=0,next=0,slow=0,frameCount=0,initialized=false;
   function stop(){
     cancelAnimationFrame(frame);frame=0;
     next=prev=0;
   }
   function disable(message){
     stop();broken=true;stage.classList.remove('rendered');gpu?.release();gpu=null;
     if(message&&report)report(message)
   }
   function lost(e){
     // Je garde l’illustration statique jusqu’à la fin de la mission.
     if(!broken)disable('Contexte WebGL perdu')
   }
   canvas.addEventListener('webglcontextlost',lost);
   function render(now,targets,dt,force=false){
     try{
       if(!gpu)gpu=painter(canvas);
       const k=force?1:1-Math.exp(-dt/310);
       for(const [index,name] of ['core','galaxy','alertness'].entries()){
         state[name]+=(targets[index]-state[name])*k;
         if(Math.abs(targets[index]-state[name])<.009)state[name]=targets[index]
       }
       state.t=now*.001;
       state.beat=force?0:Math.exp(-Math.max(0,performance.now()-spark)/380);
       if(!gpu.draw(state,stats.level))return false;
       stage.classList.add('rendered');return true
     }catch(error){disable(String(error));return false}
   }
   function tick(now){
     if(!enabled||broken||!visible||paused||!stage.isConnected){stop();return}
     frame=requestAnimationFrame(tick);
     if(now+.6<next)return;
     // L’échéance avance indépendamment du taux de rafraîchissement du moniteur.
     const period=1000/(stats.level===0?24:30);
     next=next>0&&now-next<period?next+period:now+period;
     const dt=prev?now-prev:0;
     const active=base+Math.max(0,now-origin);
     const targets=pose(phase,active,now-changed);
     if(!render(active,targets,dt,!initialized)){prev=0;return}
     initialized=true;prev=now;
     if(!stats.frames)stats.first=now;
     stats.last=now;stats.frames++;
     if(dt>100)stats.pauses++;
     if(dt>47)slow++;
     if(++frameCount>=48){
       if(slow>=10&&stats.level>0)stats.level--;
       slow=frameCount=0
     }
   }
   function sync(){
     if(!enabled||broken||paused||!visible)stop();
     else if(!frame)frame=requestAnimationFrame(tick)
   }
   const observer=new IntersectionObserver(entries=>{
     visible=entries.at(-1)?.isIntersecting||false;sync()
   });
   observer.observe(stage);
   let previousRole='';
   function update(event,ms,animate,freeze){
     const now=performance.now();
     base=ms;origin=now;
     if(event.role!==previousRole||phase!==event.phase)changed=now;
     if(previousRole&&event.role&&previousRole!==event.role)spark=now;
     phase=event.phase;previousRole=event.role;
     enabled=animate;paused=freeze;
     if(!enabled)stage.classList.remove('rendered');
     sync()
   }
   function release(){
     enabled=false;stop();observer.disconnect();
     canvas.removeEventListener('webglcontextlost',lost);
     gpu?.release();gpu=null;
   }
   return {update,release,stats,
     // Le parcours de diagnostic peut figer une pose sans le moteur local.
     sample(ms,values){return render(ms,values,0,true)}
   }
 }
 return {create,pose,panda,ribbons,stars}
})();
