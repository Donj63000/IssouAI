'use strict';
// Je garde les brouillons dans la fenêtre. La navigation du chat n'écrit
// jamais dans le profil IA, et l'accusé de Rust confirme la sauvegarde.
const ProfilePanel = (()=>{
 // Rust envoie des flottants 32 bits. J'affiche la valeur décimale du
 // réglage sans les chiffres parasites de la conversion JavaScript.
 const decimal=value=>Number.isFinite(value)?Number(value.toPrecision(7)):value;
 const snapshot=value=>JSON.stringify(value,(_,v)=>typeof v==='number'?decimal(v):v);
 const deepCopy=value=>JSON.parse(JSON.stringify(value));
 const section=(draft,defaults,key)=>({...draft,[key]:deepCopy(defaults[key])});
 const preview=(profile,mode)=>[profile.general,profile[mode]].map(s=>s.trim()).filter(Boolean).join('\n\n');
 // Le zéro reste dans le profil. Le moteur choisit un palier réel au chargement.
 const contexts=Object.freeze([0,4096,8192,16384,32768,65536,131072,262144]);
 const contextLabel=n=>n===0?'Automatique':n.toLocaleString('fr-FR')+' jetons';
 let draft, base, revision, pending, feedback, saveButton;
 function resetDraft(){
   draft=deepCopy(app.profiles);base=snapshot(app.profiles);revision=app.revision
 }
 // Je protège le brouillon des paramètres si un profil GM vient de changer.
 // Seul un brouillon intact suit automatiquement la nouvelle révision.
 function external(){
   if(!draft||pending)return;
   if(snapshot(draft)===base){resetDraft();return}
   if(base===snapshot(app.profiles)){revision=app.revision;return}
   notify('Profil modifié dans le mode GM. Annule tes modifications pour relire les réglages.')
 }
 function notify(message){
   if(feedback)feedback.textContent=message;
   if(saveButton)saveButton.disabled=Boolean(pending);
 }
 function saved(){
   if(!pending)return;
   const changed=snapshot(draft)!==snapshot(pending);
   pending=null;base=snapshot(app.profiles);revision=app.revision;
   notify(changed?'Dernières modifications à enregistrer':'Préférences enregistrées');
 }
 function error(message){if(pending){pending=null;notify(message)}}
 function open(root){
   if(!draft)resetDraft();
   const layout=el('div','prefs-layout'),nav=el('nav','prefs-nav');
   nav.setAttribute('aria-label','Rubriques des paramètres');
   const body=el('div','prefs-body'),general=el('div','prefs-general');
   const tabs=[['general','gear','Général'],['instructions','edit','Instructions'],['tuning','brain','Performances'],['memory','case','Mémoire et accès'],['admin','sliders','Administration']];
   const pages={general,instructions:el('div'),tuning:el('div'),memory:el('div'),admin:el('div')};
   const bar=el('div','prefs-foot'),message=el('small');
   let mode='general',model=app.prefs.model;
   feedback=message;message.setAttribute('role','status');
   const dirty=()=>snapshot(draft)!==snapshot(app.profiles);
   const sync=()=>notify(dirty()?'Modifications à enregistrer':'Paramètres locaux');
   const change=()=>{sync();if(dirty())message.dataset.modified='true';else delete message.dataset.modified};
   const show=key=>{
      for(const [id] of tabs){
        pages[id].hidden=id!==key;
        nav.querySelector('[data-id="'+id+'"]').setAttribute('aria-pressed',String(key===id));
      }
      body.scrollTop=0;bar.hidden=key!=='instructions'&&key!=='tuning';
      if(key==='admin')GmPanel.administration(pages.admin);
      if(key==='instructions')instructions();
      if(key==='tuning')performancePanel();
      change();
   };
   for(const [id,glyph,label] of tabs){
     const tab=button(glyph,label,()=>show(id),'prefs-tab',true);
     tab.dataset.id=id;nav.append(tab);body.append(pages[id])
   }
   function picker(names,selected,onchange){
     const group=el('div','prefs-pick');
     for(const [id,name] of Object.entries(names)){
       const item=button(null,name,()=>onchange(id),'',true);
       item.setAttribute('aria-pressed',String(selected===id));group.append(item)
     }
     return group
   }
   function reset(key,render){
     return button('retry','Restaurer cette section',()=>{draft=section(draft,app.defaults,key);render();change()},'prefs-reset',true)
   }
   function instructions(){
      const page=pages.instructions;
      const names={general:'Communes',chat:'Chat',work:'Working',dev:'Dev'};
      page.replaceChildren(el('h3','','Personnalité et consignes'),
        el('p','','Les consignes communes suivent le modèle. Chaque mode ajoute son propre style.'),
        picker(names,mode,id=>{mode=id;instructions()}));
      const editor=el('textarea','prefs-editor'),count=el('small'),line=el('div','prefs-line');
      editor.maxLength=1800;editor.value=draft[mode];editor.spellcheck=true;
      editor.setAttribute('aria-label','Instructions · '+names[mode]);
      const active=mode==='general'?app.prefs.mode:mode;
      const detail=el('details','prefs-preview'),content=el('p');
      detail.append(el('summary','','Aperçu des consignes · '+names[active]),content);
      const refresh=()=>{
        count.textContent=editor.value.length.toLocaleString('fr-FR')+' / 1 800';
        content.textContent=preview(draft,active)||'Aucune consigne personnalisée.'
      };
      editor.oninput=()=>{draft[mode]=editor.value;refresh();change()};
      line.append(reset(mode,instructions),count);
      page.append(editor,line,detail);refresh()
   }
   function performancePanel(){
      const page=pages.tuning,settings=draft[model];
      page.replaceChildren(el('h3','','Profil de génération'),
        el('p','','Issou ajuste sa réflexion à la demande et garde de la place pour la réponse. Le menu + permet de forcer l’effort maximal une fois.'),
        picker(Object.fromEntries(app.models.map(m=>[m.key,m.name])),model,id=>{model=id;performancePanel()}));
      function row(parent,text,hint,control){
        const label=el('label','setting'),name=el('span','',text);
        if(hint)name.append(el('small','',hint));label.append(name,control);parent.append(label)
      }
      const context=el('select');
      for(const n of contexts){
        const opt=el('option','',contextLabel(n));opt.value=n;context.append(opt)
      }
      context.value=settings.context;context.onchange=()=>{settings.context=Number(context.value);change()};
      row(page,'Contexte','En automatique, Issou adapte la taille à la demande. Si le modèle ou la mémoire impose une réduction, le fil indique la taille obtenue. Ton choix reste enregistré.',context);
      const cpu=el('input');cpu.type='checkbox';cpu.checked=settings.cpu;
      cpu.onchange=()=>{settings.cpu=cpu.checked;if(cpu.checked)settings.device='';change()};
      row(page,'Processeur uniquement','Désactive l’accélération Vulkan pour ce modèle.',cpu);
      const fine=el('details','prefs-preview');
      fine.append(el('summary','','Réglages avancés de la rédaction'));
      for(const [id,title,lo,hi,step] of [['temperature','Température',0.05,1.2,0.05],['topP','Top P',0.1,1,0.01],['topK','Top K',1,100,1],['repeatPenalty','Pénalité de répétition',1,1.3,0.01]]){
         const value=el('input','prefs-value');
         Object.assign(value,{type:'number',min:lo,max:hi,step,value:decimal(settings[id])});
         value.oninput=()=>{settings[id]=value.valueAsNumber;change()};
         row(fine,title,'',value)
      }
      page.append(fine,reset(model,performancePanel))
   }
   const memory=pages.memory;
   const manage=button('notebook','Gérer la mémoire permanente',()=>MemoryPanel.open(),'secondary compact',true);
   manage.id='manageMemory';
   memory.append(el('h3','','Mémoire permanente'),el('p','','Classe tes fiches TXT et Markdown dans des dossiers sur ce PC. Choisis ce qu’Issou peut lire, utiliser pour une recherche ou modifier.'),manage,
     el('h3','','Historique des conversations'),el('p','','Chaque conversation garde ses décisions et ses corrections. Les échanges longs sont condensés à la demande sans effacer les messages.'),
     el('h3','','Projets Dev'),el('p','','Un nouveau fil sur le même projet retrouve les décisions et les derniers contrôles. Une modification des fichiers demande une nouvelle vérification. Les accès restent gérés dans le panneau du projet.'),
     el('h3','','Confidentialité'),el('p','','Les réglages et l’historique sont enregistrés sur ce PC. Quand le Web est activé, Exa reçoit la requête de recherche. Les changements de consignes ne modifient pas les autorisations.'));
   saveButton=button('check','Enregistrer',()=>{
      if(pending)return;
      if(revision!==app.revision){
        notify('Le profil a changé. Annule les modifications pour le relire avant de recommencer.');return
      }
      if(app.models.some(({key})=>Object.values(draft[key]).some(v=>typeof v==='number'&&!Number.isFinite(v)))){
        notify('Vérifie les champs numériques des profils.');return
      }
      pending=deepCopy(draft);notify('Enregistrement…');send('profiles',{profiles:pending,revision})
   },'primary',true);
   bar.append(message,button(null,'Annuler',()=>{resetDraft();instructions();performancePanel();change()},'secondary',true),saveButton);
   nav.append(el('small','prefs-brand',app.version));
   layout.append(nav,body,bar);root.append(layout);
   show('general');return general
 }
 return {open,saved,external,error,section,preview,decimal,snapshot,contexts,contextLabel}
})();
if(typeof module!=='undefined')module.exports=ProfilePanel;
