'use strict';

const PlanningForms=(()=>{
 const field=(type,value='',options={})=>{
  const control=el('input');
  Object.assign(control,{type,value},options);
  return control;
 };
 function choice(rows,value){
  const select=el('select');
  for(const [key,title] of rows){
   const option=el('option','',title);
   option.value=String(key);
   select.append(option);
  }
  select.value=String(value);
  return select;
 }
 function labelled(title,control){
  const label=el('label','pf-field');
  label.append(el('span','',title),control);
  return label;
 }
 function tick(title,checked){
  const control=field('checkbox','',{checked});
  const label=el('label','pf-tick');
  label.append(control,el('span','',title));
  return {control,label};
 }
 const hint=text=>el('small','pf-hint',text);
 const action=(title,fn,cls='secondary')=>button('',title,fn,cls,true);
 function group(...controls){
  const row=el('div','pf-grid');
  row.append(...controls);
  return row;
 }
 function section(parent,title,...nodes){
  const box=el('fieldset','pf-box');
  box.append(el('legend','',title),...nodes);
  parent.append(box);
  return box;
 }
 function notes(value){
  const control=el('textarea');
  control.value=value||'';
  control.rows=2;
  return control;
 }
 function title(value){
  return field('text',value,{required:true,maxLength:240,autofocus:true});
 }
 function clean(control){
  if(!control.value.trim()){
   control.focus();
   throw Error('Donne un titre à cet élément.');
  }
  return control.value.trim();
 }
 function editor(ctx,name){
  ctx.stopVoice?.();
  // Je rattache la fiche à la version qui a servi à la remplir. Une réponse
  // en cours peut encore changer l'agenda pendant la saisie.
  const revision=ctx.revision;
  const dialog=el('dialog','planning-form');
  dialog.setAttribute('aria-label',name);
  const form=el('form'), head=el('div','pf-head'), body=el('div','pf-body');
  const foot=el('div','pf-foot'), error=el('div','pf-error'), ask=el('div','pf-ask');
  const close=()=>{if(!busy)dialog.close()};
  const save=el('button','primary','Enregistrer');
  save.type='submit';
  let busy=false;
  head.append(el('h2','',name),button('close','Fermer',close));
  foot.append(action('Annuler',close),save);
  error.setAttribute('role','alert');
  ask.hidden=true;
  form.append(head,body,error,ask,foot);
  dialog.append(form);
  dialog.onclose=()=>dialog.remove();
  dialog.onkeydown=e=>e.stopPropagation();
  dialog.oncancel=e=>{
   if(busy||!ask.hidden)e.preventDefault();
   if(!busy&&!ask.hidden)cancelDelete();
  };
  function fail(e){error.textContent=e?.message||String(e)}
  function cancelDelete(){
   ask.hidden=true;
   error.textContent='';
   foot.hidden=false;
   body.inert=false;
   foot.firstChild.focus();
  }
  async function commit(change){
   if(busy)return;
   error.textContent='';
   busy=true;
   try{
    const request=change();
    form.inert=true;
    await ctx.save([request],revision);
    dialog.close();
   }catch(e){fail(e)}
   finally{busy=form.inert=false}
  }
  function open(read,remove){
   if(remove){
    const prompt=el('p'), cancel=action('Conserver',cancelDelete);
    ask.append(prompt,cancel,action('Confirmer la suppression',()=>commit(remove.change),'secondary pf-delete'));
    foot.prepend(action('Supprimer',()=>{
     error.textContent='';
     prompt.textContent=remove.prompt();
     foot.hidden=body.inert=true;
     ask.hidden=false;
     cancel.focus();
    },'secondary pf-delete'));
   }
   form.onsubmit=e=>{
    e.preventDefault();
    if(ask.hidden)return commit(read);
   };
   document.body.append(dialog);
   dialog.showModal();
   return dialog;
  }
  return {body,fail,open};
 }

 // Je conserve l’heure affichée quand on change la date d’un rendez-vous.
 function shift(stamp,minutes){
  const ms=Date.parse(stamp+'Z')+minutes*60000;
  return Number.isFinite(ms)?new Date(ms).toISOString().slice(0,16):'';
 }
 function localStamp(date=new Date()){
  return new Date(+date-date.getTimezoneOffset()*60000).toISOString().slice(0,16);
 }
 function nextHour(day){
  const now=localStamp();
  return day===now.slice(0,10)?shift(now,60-Number(now.slice(14))):day+'T09:00';
 }
 function trigger(start,minutes,time){
  if(!start||!Number.isInteger(minutes)||minutes<0||minutes>43200)return '';
  // Comme dans reminders.rs, « 24 h avant » compte le temps réellement écoulé.
  // L’heure fixe de la veille saute à la première minute valide au passage à l’été.
  const base=time?shift(start.slice(0,10)+'T'+time,-1440):start;
  for(let offset=0;offset<=180;offset++){
   const stamp=offset?shift(base,offset):base;
   const date=new Date(stamp);
   if(!Number.isFinite(+date))return '';
   if(localStamp(date)===stamp)return localStamp(new Date(+date-(time?0:minutes*60000)));
  }
  return '';
 }
 function format(at){
  return at.slice(8,10)+'/'+at.slice(5,7)+'/'+at.slice(0,4)+' à '+at.slice(11);
 }
 const channels=[['bubble','Bulle IA + son'],['alarm','Alarme dans Issou'],['windows','Notification Windows']];
 const delays=[[0,'À l’heure'],[5,'5 min avant'],[10,'10 min avant'],[15,'15 min avant'],[30,'30 min avant'],
  [45,'45 min avant'],[60,'1 h avant'],[120,'2 h avant'],[1440,'24 h avant'],['eve','La veille à…'],['custom','Autre délai…']];
 function silentAt(s,clock){
  if(!clock||!s.quiet)return false;
  const start=s.quietStart,end=s.quietEnd;
  return start<=end?clock>=start&&clock<end:clock>=start||clock<end;
 }
 function reminderWarning(s,rule,at){
  if(at&&silentAt(s,at.slice(11)))return 'Heures silencieuses · consultable dans les rappels, sans alerte.';
  if(rule.type==='windows'&&s.windows===false)return 'Notifications Windows désactivées · rappel dans Issou uniquement.';
  if(rule.type!=='windows'&&(s.sound===false||s.volume===0))return 'Son des rappels coupé dans Issou.';
  return '';
 }
 function reminders(parent,name,initial,anchor,description,warning){
  const list=el('div','pf-list'), entries=[];
  const add=button('plus','Ajouter un rappel',()=>{
   const used=new Set(entries.map(e=>e.read()).filter(r=>r.type==='bubble'&&!r.time).map(r=>r.minutes));
   // Plusieurs clics doivent produire des rappels distincts, tous modifiables.
   let minutes=[15,30,60,5,10,45,120,0,1440].find(n=>!used.has(n));
   if(minutes===undefined){
    minutes=20;
    while(used.has(minutes))minutes+=5;
   }
   insert({type:'bubble',minutes},true);
  },'secondary',true);
  const box=section(parent,name,hint(description),list,add);
  function insert(item,focus=false){
   const row=el('div','pf-reminder');
   const type=choice(channels,item.type);
   const mode=item.time?'eve':delays.some(([n])=>n===item.minutes)?item.minutes:'custom';
   const delay=choice(delays,mode);
   const amount=field('number',item.minutes||1,{min:0,max:43200,required:true});
   const unit=choice([[1,'minutes'],[60,'heures'],[1440,'jours']],1);
   const clock=field('time',item.time||'18:00',{required:true});
   const custom=group(labelled('Délai avant',amount),labelled('Unité',unit));
   const eve=labelled('Heure la veille',clock);
   const example=hint('');
   const notice=hint('');
   notice.className='pf-hint pf-past';
   notice.setAttribute('role','status');
   const drop=button('close','Retirer ce rappel',()=>{
    entries.splice(entries.indexOf(entry),1);
    row.remove();
    add.disabled=false;
    add.focus();
   });
   row.append(group(labelled('Mode',type),labelled('Quand',delay)),drop,custom,eve,example,notice);
   list.append(row);
   function read(){
    if(delay.value==='eve')return {type:type.value,minutes:1440,time:clock.value};
    const minutes=delay.value==='custom'?Number(amount.value)*Number(unit.value):Number(delay.value);
    return {type:type.value,minutes};
   }
   function refresh(){
    custom.hidden=amount.disabled=unit.disabled=delay.value!=='custom';
    eve.hidden=clock.disabled=delay.value!=='eve';
    amount.max=String(43200/Number(unit.value));
    const rule=read();
    const at=trigger(anchor(),rule.minutes,rule.time);
    const past=!!(at&&at<localStamp());
    example.hidden=!at;
    example.className=past?'pf-hint pf-past':'pf-hint';
    example.textContent=at?(past?'Horaire passé · ':'Rappel le ')+format(at):'';
    notice.textContent=warning(rule,at);
    notice.hidden=!notice.textContent;
   }
   const entry={read,refresh,type};
   entries.push(entry);
   row.oninput=refresh;
   row.onchange=refresh;
   add.disabled=entries.length>=24;
   refresh();
   if(focus)type.focus();
  }
  for(const item of initial||[])insert(item);
  function read(){
   const seen=new Set();
   return entries.map(entry=>{
    const rule=entry.read();
    const key=rule.type+'@'+(rule.time||rule.minutes);
    if(seen.has(key)){
     entry.type.focus();
     throw Error('Deux rappels identiques. Modifie le mode ou le délai.');
    }
    seen.add(key);
    return rule;
   });
  }
  return {box,read,refresh:()=>entries.forEach(e=>e.refresh())};
 }
 const patterns=[['none','Jamais'],['daily','Tous les jours'],['weekdays','Du lundi au vendredi'],
  ['weekly','Chaque semaine'],['monthly','Chaque mois']];
 const kinds=[['fixed','Rendez-vous'],['work','Travail'],['rest','Repos'],['flex','Flexible'],['habit','Habitude'],['task','Bloc de tâche']];
 const scopes=[['one','Cette occurrence'],['following','Cette occurrence et les suivantes'],['all','Toute la série']];
 function event(ctx,data={}){
  const edit=editor(ctx,data.id?'Modifier un événement':'Nouvel événement');
  const name=title(data.title);
  const start=field('datetime-local',data.start||nextHour(ctx.day),{required:true});
  const end=field('datetime-local',data.end||shift(start.value,60),{required:true});
  const kind=choice(kinds,data.kind||'fixed'), place=field('text',data.location,{maxLength:1024});
  const locked=tick('Protéger ce créneau de la réorganisation automatique',!!data.locked);
  const detail=notes(data.notes);
  const series=data.id&&data.repeat&&data.repeat!=='none';
  const scope=choice(scopes,series&&data.occurrence?'one':'all');
  const pattern=choice(patterns,data.repeat||'none'), until=field('date',data.until);
  const untilLabel=labelled('Dernier jour (facultatif)',until);
  const details=el('div','pf-grid');
  if(series&&data.occurrence)edit.body.append(labelled('Appliquer les changements à',scope));
  edit.body.append(labelled('Titre',name),group(labelled('Début',start),labelled('Fin',end)),
   group(labelled('Type',kind),labelled('Lieu',place)),locked.label);
  details.append(labelled('Répéter',pattern),untilLabel);
  edit.body.append(details);
  kind.disabled=!!data.taskId;
  function recurrence(){
   details.hidden=pattern.disabled=!!data.taskId||scope.value==='one';
   untilLabel.hidden=until.disabled=details.hidden||pattern.value==='none';
  }
  scope.onchange=pattern.onchange=recurrence;
  recurrence();
  const rules=reminders(edit.body,'Rappels',data.reminders??ctx.settings.defaultReminders,()=>start.value,
   'Combine plusieurs modes et délais avant le début.'+(ctx.settings.windows?'':' Pour les notifications après fermeture, autorise Windows dans les préférences du planning.'),
   (rule,at)=>reminderWarning(ctx.settings,rule,at));
  edit.body.append(labelled('Notes',detail));
  let previous=start.value;
  start.oninput=rules.refresh;
  start.onchange=()=>{
   if(!start.value)return;
   const span=(Date.parse(end.value+'Z')-Date.parse(previous+'Z'))/60000;
   if(span>0)end.value=shift(start.value,span);
   previous=start.value;
   rules.refresh();
  };
  function read(){
   if(end.value<=start.value){
    end.focus();
    throw Error('La fin doit suivre le début. Pour une nuit, choisis le lendemain.');
   }
   const single=scope.value==='one';
   const repeat=single?data.repeat:pattern.value;
   const event={id:data.id||'',title:clean(name),start:start.value,end:end.value,kind:kind.value,
    location:place.value.trim(),locked:locked.control.checked,notes:detail.value,repeat,
    until:single?data.until||'':repeat==='none'?'':until.value,reminders:rules.read()};
   if(data.occurrence)event.occurrence=data.occurrence;
   if(data.taskId)event.taskId=data.taskId;
   return {action:'save',event,scope:scope.value};
  }
  return edit.open(read,data.id&&{
   prompt:()=>{
    if(!series)return 'Supprimer « '+data.title+' » du planning ?';
    const target={one:'cette occurrence de',following:'cette occurrence et les suivantes de',all:'toute la série'};
    return 'Supprimer '+target[scope.value]+' « '+data.title+' » ?';
   },
   change:()=>({action:'delete',id:data.id,occurrence:data.occurrence||'',scope:scope.value})
  });
 }
 function task(ctx,data={}){
  const edit=editor(ctx,data.id?'Modifier une tâche':'Nouvelle tâche');
  const name=title(data.title), project=field('text',data.project,{maxLength:1024});
  const due=field('date',data.due), priority=choice([[1,'Basse'],[2,'Normale'],[3,'Haute']],data.priority||2);
  const duration=(n,min=0)=>field('number',n,{required:true,min,max:525600});
  const minutes=duration(data.minutes||60,1), progress=duration(data.completedMinutes||0);
  const block=duration(data.minBlock||0), done=tick('Tâche terminée',!!data.done);
  const detail=notes(data.notes);
  edit.body.append(labelled('Titre',name),labelled('Projet',project),
   group(labelled('Échéance (facultative)',due),labelled('Priorité',priority)));
  section(edit.body,'Temps de travail',group(labelled('Durée (min)',minutes),labelled('Déjà fait (min)',progress),
   labelled('Bloc minimum (min)',block)),hint('Laisse 0 pour travailler en une fois. Indique une durée de bloc pour fractionner la tâche.'),done.label);
  const reserved=data.reservedMinutes>0;
  const rules=reminders(edit.body,'Rappels',data.reminders??ctx.settings.defaultReminders,
   ()=>due.value&&!reserved&&!done.control.checked?due.value+'T'+ctx.settings.dayEnd:'',
   reserved?'Les créneaux déjà réservés ont leurs propres rappels.':
    'Les rappels suivent les créneaux planifiés. Sans créneau, ils se basent sur l’échéance à '+ctx.settings.dayEnd+'.',
   (rule,at)=>{
    if(done.control.checked)return 'Les rappels sont suspendus pour une tâche terminée.';
    if(!reserved&&!due.value)return 'Rappel en attente · choisis une échéance ou planifie un créneau.';
    return reminderWarning(ctx.settings,rule,at);
   });
  due.oninput=done.control.onchange=rules.refresh;
  edit.body.append(labelled('Notes',detail));
  function read(){
   if(+progress.value>+minutes.value||+block.value>+minutes.value)
    throw Error('Le temps déjà fait et le bloc minimum doivent respecter la durée totale.');
   const task={id:data.id||'',title:clean(name),project:project.value.trim(),due:due.value,priority:+priority.value,
    minutes:+minutes.value,completedMinutes:+progress.value,minBlock:+block.value,done:done.control.checked,
    notes:detail.value,reminders:rules.read()};
   return {action:'task',task};
  }
  return edit.open(read,data.id&&{
   prompt:()=>'Supprimer « '+data.title+' » et tous ses créneaux du planning ?',
   change:()=>({action:'deleteTask',id:data.id})
  });
 }
 function settings(ctx){
  const edit=editor(ctx,'Réglages du planning');
  const s=ctx.settings, body=edit.body;
  const time=value=>field('time',value,{required:true});
  const dayStart=time(s.dayStart), dayEnd=time(s.dayEnd), days=el('div','pf-days');
  const week=['Lun','Mar','Mer','Jeu','Ven','Sam','Dim'].map((day,i)=>{
   const opt=tick(day,s.days.includes(i+1));
   days.append(opt.label);
   return opt.control;
  });
  section(body,'Mes disponibilités',days,group(labelled('Début',dayStart),labelled('Fin',dayEnd)),
   hint('Pour un horaire de nuit, indique la fin du lendemain. Deux heures identiques couvrent 24 h.'));
  const morning=field('time',s.morning), evening=field('time',s.evening);
  const mutedSummary=hint('');
  mutedSummary.className='pf-hint pf-past';
  mutedSummary.setAttribute('role','status');
  section(body,'Assistance quotidienne',group(labelled('Résumé du matin',morning),labelled('Bilan du soir',evening)),
   hint('Efface une heure pour désactiver le bilan correspondant.'),mutedSummary);
  const defaults=el('div');
  body.append(defaults);
  const windows=tick('Autoriser les notifications Windows',s.windows);
  const privacy=tick('Masquer les détails dans les notifications Windows',s.private);
  const fallback=tick('Relayer les alarmes et les bulles via Windows quand Issou est fermé',s.fallback);
  section(body,'Notifications et confidentialité',windows.label,privacy.label,fallback.label);
  const quiet=tick('Activer les heures silencieuses',s.quiet);
  const quietStart=time(s.quietStart), quietEnd=time(s.quietEnd);
  const sound=tick('Faire sonner les rappels dans Issou',s.sound);
  const volume=field('range',s.volume,{min:0,max:100});
  const loudness=labelled('Volume des rappels et de la voix',volume);
  const rules=reminders(defaults,'Rappels par défaut',s.defaultReminders,()=>'', 'Pour les nouveaux événements et les nouvelles tâches.',
   rule=>reminderWarning({windows:windows.control.checked,sound:sound.control.checked,volume:+volume.value},rule,''));
  function refresh(){
   privacy.control.disabled=fallback.control.disabled=!windows.control.checked;
   quietStart.disabled=quietEnd.disabled=!quiet.control.checked;
   loudness.firstChild.textContent='Volume des rappels et de la voix · '+volume.value+' %';
   const settings={quiet:quiet.control.checked,quietStart:quietStart.value,quietEnd:quietEnd.value};
   const muted=[['Résumé du matin',morning],['Bilan du soir',evening]].filter(([,t])=>silentAt(settings,t.value));
   mutedSummary.hidden=muted.length===0;
   mutedSummary.textContent=muted.map(([label])=>label+' pendant les heures silencieuses, sans alerte.').join(' ');
   rules.refresh();
  }
  windows.control.onchange=quiet.control.onchange=sound.control.onchange=refresh;
  volume.oninput=morning.oninput=evening.oninput=quietStart.oninput=quietEnd.oninput=refresh;
  refresh();
  const preview=action('Essayer le son',async()=>{
   preview.disabled=true;
   try{await ctx.rpc('previewSound',{volume:+volume.value})}
   catch(e){edit.fail(e)}
   finally{preview.disabled=false}
  });
  section(body,'Son et tranquillité',sound.label,group(loudness,preview),
   quiet.label,group(labelled('Silence à partir de',quietStart),labelled('Jusqu’à',quietEnd)));
  const aloud=tick('Lire les réponses aux demandes vocales',s.readAloud!==false);
  const rate=field('range',s.speechRate??0,{min:-5,max:5});
  const speed=labelled('Débit',rate);
  rate.oninput=()=>{speed.firstChild.textContent='Débit de la voix · '+(+rate.value===0?'normal':+rate.value>0?'+'+rate.value:rate.value)};
  rate.oninput();
  const status=hint('Le micro s’active à ta demande. Reconnaissance et lecture s’effectuent sur ce PC.');
  status.setAttribute('role','status');
  const test=action('Vérifier la voix locale',async()=>{
   test.disabled=true;
   try{
    const result=await ctx.rpc('voiceStatus');
    status.textContent=['Dictée · '+(result.inputName||(result.input?'disponible':'indisponible')),
     'Lecture · '+(result.outputName||(result.output?'disponible':'indisponible')),result.help].join(' — ');
   }catch(e){edit.fail(e)}
   finally{test.disabled=false}
  });
  section(body,'Conversation vocale',aloud.label,group(speed,test),status);
  return edit.open(()=>({action:'settings',settings:{
   dayStart:dayStart.value,dayEnd:dayEnd.value,days:week.flatMap((day,i)=>day.checked?[i+1]:[]),
   morning:morning.value,evening:evening.value,defaultReminders:rules.read(),
   windows:windows.control.checked,private:privacy.control.checked,fallback:fallback.control.checked,
   quiet:quiet.control.checked,quietStart:quietStart.value||s.quietStart,quietEnd:quietEnd.value||s.quietEnd,
   sound:sound.control.checked,volume:+volume.value,readAloud:aloud.control.checked,speechRate:+rate.value
  }}));
 }
 return {event,task,settings};
})();
