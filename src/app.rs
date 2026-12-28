//! Commandes du chat. Les actions de projet passent par le contrôle de portée natif.
mod gm;
mod memory;
mod planning;
mod projects;
#[cfg(test)]
mod qualification;
use crate::{
    agent::{Agent, AnswerNow},
    bridge::Bridge,
    connectors::{Choice, Hub},
    desktop::{self, ContextWindow, Controller},
    dev,
    model::{self, Model, ModelPath},
    platform, policy,
    preferences::Profiles,
    reports::{self, Format},
    runtime::Engine,
    storage::{Mode, Settings, Storage, Turn, shorten, valid_id},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

struct Task {
    id: String,
    thread: String,
    token: CancellationToken,
    answer_now: AnswerNow,
}
struct Attachment {
    thread: String,
    name: String,
    data: String,
}
struct State {
    root: PathBuf,
    default: ModelPath,
    db: Storage,
    bridge: Bridge,
    engine: tokio::sync::Mutex<Engine>,
    active: Mutex<Option<Task>>,
    last_use: Mutex<std::time::Instant>,
    attachments: Mutex<HashMap<String, Attachment>>,
    diagnostic: bool,
    hub: Hub,
    workbench: projects::Workbench,
    library: crate::knowledge::Library,
    transfers: Mutex<HashMap<String, memory::Transfer>>,
    indexing: Mutex<memory::Indexing>,
    gm: gm::Session,
}
struct App(Arc<State>);
#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    selection: Option<crate::knowledge::Selection>,
    #[serde(default)]
    project: String,
    #[serde(default)]
    thread: String,
    text: String,
    mode: Mode,
    model: Model,
    web: bool,
    thinking: bool,
    #[serde(default)]
    maximum: bool,
    #[serde(default)]
    formats: Vec<Format>,
    #[serde(default)]
    attachments: Vec<String>,
    #[serde(flatten)]
    choice: Choice,
}
fn field<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    v[name]
        .as_str()
        .with_context(|| format!("Paramètre manquant · {name}"))
}
fn attachment_id(file: &Attachment) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(file.name.as_bytes());
    hash.update([0]);
    hash.update(file.data.as_bytes());
    format!("{:x}", hash.finalize())
}
fn restore(root: &std::path::Path, t: &mut Turn, old: Turn) -> Result<()> {
    ensure!(
        old.can_resume() && old.thread == t.thread && old.mode == t.mode,
        "Reprise impossible dans un autre fil ou mode."
    );
    let export_only = old.mode == Mode::Work && old.checkpoint.composed;
    if !export_only {
        ensure!(
            t.checkpoint.attachment_ids == old.checkpoint.attachment_ids
                && old.attachments.len() == t.attachments.len(),
            "Rattache les mêmes pièces jointes dans leur ordre d’origine, puis clique sur Reprendre."
        );
    }
    t.checkpoint = old.checkpoint;
    // L’identité reste stable même si l’arrêt précède la préparation du modèle.
    if t.checkpoint.origin.is_empty() {
        t.checkpoint.origin = if t.checkpoint.parent.is_empty() {
            old.id.clone()
        } else {
            t.checkpoint.parent.clone()
        };
    }
    t.checkpoint.parent = old.id;
    t.sources = old.sources;
    t.memory = old.memory;
    t.local_only = old.local_only;
    t.extra = old.extra;
    t.context_loaded = old.context_loaded;
    if export_only {
        t.answer = old.answer;
        t.files = old.files;
        for notice in crate::agent::working::reconcile(root, t) {
            t.steps.push(notice)
        }
    }
    Ok(())
}
fn pack(t: &Turn) -> Value {
    let mut v = serde_json::to_value(t).unwrap();
    if let Some(o) = v.as_object_mut() {
        o.remove("checkpoint");
    }
    v["project"] = json!(t.checkpoint.project);
    v["resumable"] = json!(t.can_resume());
    if t.checkpoint.version == 1 && matches!(t.mode, Mode::Dev | Mode::Work) {
        v["multi_agent"] = json!(t.multi_agent());
    }
    v["parent"] = json!(t.checkpoint.parent);
    if let Some(o) = v["extra"].as_object_mut() {
        o.remove("wheels");
    }
    v["html"] = Value::String(reports::render(&t.answer));
    for f in v["files"].as_array_mut().into_iter().flatten() {
        if let Some(obj) = f.as_object_mut() {
            obj.remove("path");
            obj.remove("sha");
        }
    }
    v
}
pub fn create(ctx: ContextWindow) -> Result<Box<dyn Controller>> {
    let db = Storage::open(&ctx.root)?;
    let app = Arc::new(State {
        gm: Default::default(),
        library: crate::knowledge::Library::new(&ctx.root, db.clone()),
        transfers: Default::default(),
        indexing: Default::default(),
        root: ctx.root,
        db,
        bridge: ctx.bridge,
        diagnostic: ctx.diagnostic,
        hub: Hub::default(),
        workbench: Default::default(),
        default: model::discover()?,
        active: Mutex::new(None),
        last_use: Mutex::new(std::time::Instant::now()),
        engine: Default::default(),
        attachments: Default::default(),
    });
    // Je libère la VRAM quand le moteur reste inactif, notamment avant une session 3D.
    let weak = Arc::downgrade(&app);
    planning::start(weak.clone());
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let Some(state) = weak.upgrade() else { break };
            if state.active.lock().unwrap().is_some() {
                continue;
            }
            let Some((path, tuning, _)) = state.engine.try_lock().ok().and_then(|mut e| e.active())
            else {
                continue;
            };
            let minutes = state
                .db
                .profiles(None)
                .map_or(tuning.idle_minutes, |p| p.tuning(path.model).idle_minutes);
            let active = state.active.lock().unwrap();
            if active.is_none()
                && state.idle_expired(minutes, std::time::Instant::now())
                && let Ok(mut engine) = state.engine.try_lock()
                && engine.active().is_some_and(|(active, _, _)| active == path)
            {
                engine.unload();
                state.bridge.send(json!({"type":"unloaded"}));
            }
        }
    });
    Ok(Box::new(App(app)))
}
impl State {
    fn model(&self, model: Model) -> ModelPath {
        self.default.for_model(model)
    }
    fn prefs(&self) -> Result<Settings> {
        let mut settings = self.db.settings()?;
        if settings.model.is_none_or(|m| !self.model(m).present()) {
            settings.model = Some(
                self.calibration()
                    .map(|x| x.0)
                    .filter(|m| self.model(*m).present())
                    .unwrap_or(self.default.model),
            );
        }
        Ok(settings)
    }
    fn calibration(&self) -> Option<(Model, u32, bool)> {
        let exe = model::exe_dir().ok()?;
        model::installed(&exe)?;
        crate::install::calibrated(&exe)
    }

    // Le signal part après affichage du fil ET disponibilité du moteur.
    // Aucun message de test n’est ajouté aux conversations de l’utilisateur.
    fn confirm_opening(self: &Arc<Self>) {
        if !crate::install::opening() {
            return;
        }
        let state = self.clone();
        tokio::spawn(async move {
            let result:Result<()>=async {
                let (selected,context,cpu)=state.calibration().context("Profil d’installation manquant.")?;
                let mut engine=state.engine.lock().await;
                let server=engine.ready(&state.model(selected),context,cpu,
                    &CancellationToken::new(),Arc::new(|_|{})).await?;
                ensure!(server.context_confirmed, "La capacité du moteur n’a pas été confirmée au démarrage.");
                let hardware=server.hardware.clone();
                *state.last_use.lock().unwrap() = std::time::Instant::now();
                ensure!(cpu || hardware!="Processeur","Le démarrage sur Vulkan n’a pas été confirmé.");
                let mut prefs=state.prefs()?;
                prefs.model=Some(selected);
                prefs.context=context;
                prefs.cpu=cpu;
                state.db.save_settings(&prefs)?;
                state.bridge.send(json!({"type":"toast","message":format!("{} prêt · {hardware}",selected.title())}));
                Ok(())
            }.await;
            let success = result.is_ok();
            crate::install::signal_opening(result);
            state
                .bridge
                .send(json!({"type":"openingComplete","success":success}));
        });
    }
    fn models(&self) -> Vec<Value> {
        Model::ALL.into_iter().map(|m|{
            json!({"key":m,"name":m.title(),"available":self.model(m).present(),"bytes":m.asset().size})
        }).collect()
    }
    fn load(&self, id: &str) -> Result<()> {
        self.load_window(id, "", "around")
    }
    fn load_window(&self, id: &str, anchor: &str, direction: &str) -> Result<()> {
        ensure!(id.is_empty() || valid_id(id), "Conversation inconnue.");
        let mut page = self.db.window(id, anchor, direction)?;
        for t in &mut page.turns {
            self.library.pending(t);
        }
        let key = if page.turns.is_empty() { "" } else { id };
        self.bridge.send(json!({"type":"history","thread":key,
            "turns":page.turns.iter().map(pack).collect::<Vec<_>>(),"draft":self.db.draft(key)?,
            "previous":page.previous,"next":page.next,"latestMode":page.latest_mode,
            "direction":direction, "focus":if direction=="around" {anchor} else {""}}));
        Ok(())
    }
    fn list(&self, query: &str) -> Result<()> {
        self.bridge
            .send(json!({"type":"list","query":query,"items":self.db.list(query)?}));
        Ok(())
    }
    fn idle(&self) -> Result<()> {
        ensure!(
            self.active.lock().unwrap().is_none(),
            "Une mission est déjà en cours."
        );
        Ok(())
    }
    fn reserve(&self, id: &str, thread: &str) -> Result<CancellationToken> {
        let mut active = self.active.lock().unwrap();
        ensure!(active.is_none(), "Une mission est déjà en cours.");
        let token = CancellationToken::new();
        *active = Some(Task {
            id: id.into(),
            thread: thread.into(),
            token: token.clone(),
            answer_now: AnswerNow::default(),
        });
        Ok(token)
    }
    fn idle_expired(&self, minutes: u32, now: std::time::Instant) -> bool {
        minutes > 0
            && now.saturating_duration_since(*self.last_use.lock().unwrap())
                >= Duration::from_secs(u64::from(minutes) * 60)
    }
    fn release(&self, id: &str) {
        let mut slot = self.active.lock().unwrap();
        if slot.as_ref().is_some_and(|t| t.id == id) {
            *self.last_use.lock().unwrap() = std::time::Instant::now();
            slot.take();
        }
    }
    fn answer_control(&self, id: &str, thread: &str) -> Option<AnswerNow> {
        self.active
            .lock()
            .unwrap()
            .as_ref()
            .filter(|t| t.id == id && t.thread == thread && !t.token.is_cancelled())
            .map(|t| t.answer_now.clone())
    }
    fn cancel(&self, key: Option<&str>) {
        if let Some(task) = self
            .active
            .lock()
            .unwrap()
            .as_ref()
            .filter(|t| key.is_none_or(|k| k == t.id))
        {
            task.token.cancel()
        }
    }
    fn add_file(&self, thread: &str) -> Result<()> {
        ensure!(
            thread.is_empty() || valid_id(thread),
            "Conversation inconnue."
        );
        let dialog = rfd::FileDialog::new()
            .set_title("Joindre un fichier texte local")
            .add_filter(
                "Texte et code",
                &[
                    "md", "txt", "csv", "json", "py", "rs", "js", "ts", "html", "css", "toml",
                    "xml", "log",
                ],
            );
        let Some(file) = dialog.pick_file() else {
            return Ok(());
        };
        let data = String::from_utf8(policy::bounded(&file, 2_000_000)?)
            .context("Fichier texte UTF-8 requis, 2 Mo maximum")?;
        ensure!(!data.contains('\0'), "Un fichier texte est requis.");
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let key = platform::id();
        let mut map = self.attachments.lock().unwrap();
        ensure!(
            map.len() < 12,
            "Retirez une pièce jointe avant d’en ajouter une autre."
        );
        self.bridge
            .send(json!({"type":"attachment","thread":thread,"id":key,"name":name,"length":data.chars().count()}));
        map.insert(
            key,
            Attachment {
                thread: thread.into(),
                name,
                data,
            },
        );
        Ok(())
    }
    fn submit(self: &Arc<Self>, message: Message) -> Result<()> {
        self.launch(message, None)
    }
    fn resume(self: &Arc<Self>, v: &Value) -> Result<()> {
        self.idle()?;
        let original = self.db.turn(field(v, "id")?)?;
        ensure!(
            original.can_resume(),
            "Cette mission ne possède pas de point de reprise compatible."
        );
        let export_only = original.mode == Mode::Work && original.checkpoint.composed;
        let attachments = if export_only || original.attachments.is_empty() {
            vec![]
        } else {
            serde_json::from_value(v.get("attachments").cloned().unwrap_or_else(|| json!([])))?
        };
        let request = Message {
            selection: None,
            thread: original.thread.clone(),
            project: original.checkpoint.project.clone(),
            text: original.input.clone(),
            mode: original.mode,
            model: original.model,
            web: original.web && self.prefs()?.web,
            thinking: original.thinking,
            maximum: false,
            formats: original.checkpoint.planned_exports.clone(),
            attachments,
            choice: Choice::default(),
        };
        self.launch(request, Some(original))
    }
    fn launch(self: &Arc<Self>, mut message: Message, prior: Option<Turn>) -> Result<()> {
        self.idle()?;
        let text = message.text.trim().to_owned();
        ensure!(
            !text.is_empty() && text.len() <= crate::storage::MAX_INPUT_BYTES,
            "Demande vide ou trop longue."
        );
        if !message.choice.connection.is_empty() {
            message.choice.project.clone_from(&message.project);
            ensure!(
                message.mode != Mode::Chat,
                "Passe en mode Working ou Dev pour connecter un éditeur."
            );
            self.hub.check(&self.root, &message.choice)?;
        } else {
            ensure!(
                message.choice.operation.is_empty(),
                "Sélectionne un éditeur."
            );
        }
        let export_only = prior
            .as_ref()
            .is_some_and(|o| o.mode == Mode::Work && o.checkpoint.composed);
        if message.choice.operation.is_empty() && !export_only {
            ensure!(
                self.model(message.model).present(),
                "Le modèle sélectionné n’est pas disponible."
            );
        }
        let mut prefs = self.prefs()?;
        self.db.profiles(self.calibration())?;
        let current = self.db.gm_snapshot()?;
        let profiles = &current.profiles;
        let tuning = profiles.tuning(message.model);
        prefs.context = tuning.context;
        prefs.cpu = tuning.cpu;
        ensure!(
            export_only
                || text.chars().count()
                    < crate::preferences::context_limit(prefs.context) as usize * 2,
            "La demande dépasse la fenêtre de contexte. Raccourcissez-la ou augmentez le contexte dans les paramètres."
        );
        ensure!(
            message.attachments.len() <= 6,
            "Six pièces jointes au maximum."
        );
        let mut turn = Turn::new(message.thread.clone(), text, message.mode, message.model);
        turn.thinking =
            (message.thinking || message.maximum) && message.choice.operation.is_empty();
        turn.web = message.web && message.choice.connection.is_empty();
        if message.choice.connection.is_empty()
            && message.choice.operation.is_empty()
            && turn.mode != Mode::Chat
        {
            turn.checkpoint.version = 1;
            turn.checkpoint.planned_exports = reports::requested(&turn.input, &message.formats);
        }
        if !message.project.is_empty()
            && turn.mode == Mode::Dev
            && message.choice.connection.is_empty()
        {
            self.check_selection(&message.thread, &message.project)?;
            turn.checkpoint.project.clone_from(&message.project);
        }
        let mut attachments = Vec::new();
        let mut map = self.attachments.lock().unwrap();
        for key in &message.attachments {
            let file = map
                .get(key)
                .context("Pièce jointe expirée. Sélectionnez-la à nouveau.")?;
            ensure!(
                file.thread == message.thread,
                "Cette pièce appartient à un autre fil."
            );
            turn.attachments.push(file.name.clone());
            turn.checkpoint.attachment_ids.push(attachment_id(file));
            attachments.push((file.name.clone(), file.data.clone()));
        }
        let resumed = prior.is_some();
        if let Some(old) = prior {
            restore(&self.root, &mut turn, old)?;
        } else {
            turn.checkpoint.gm_limits = current.limits(message.model);
            turn.checkpoint.gm_revision = Some(current.revision());
        }
        turn.checkpoint.gm_trace = prefs.gm.then(Default::default);
        turn.checkpoint
            .preferences
            .get_or_insert_with(|| profiles.snapshot(message.model, message.mode, message.maximum));
        let (phase, label) = if export_only {
            ("export", "Vérification des fichiers du rapport")
        } else if resumed {
            ("loading", "Reprise au dernier point sauvegardé")
        } else {
            ("loading", "Préparation de la mission")
        };
        turn.record("Coordinateur", phase, 1, label);
        if message.thread.is_empty()
            && let Some(s) = &message.selection
        {
            self.library.select_thread(&turn.thread, s)?;
        }
        let cancel = self.reserve(&turn.id, &turn.thread)?;
        if let Err(e) = self.db.begin(&turn, &message.thread) {
            self.release(&turn.id);
            return Err(e);
        }
        for id in &message.attachments {
            map.remove(id);
        }
        drop(map);
        self.bridge
            .send(json!({"type":"started","turn":pack(&turn),"resumed":resumed}));
        let _ = self.list("");
        let state = self.clone();
        tokio::spawn(async move {
            // Une expiration doit signaler l'arrêt aux tâches bloquantes, puis attendre
            // leur libération avant d'autoriser une autre mission.
            let (result, expired) = {
                let future = state.process(&mut turn, &message, &cancel, attachments);
                tokio::pin!(future);
                tokio::select! {
                    res=&mut future=>(res,false),
                    _=tokio::time::sleep(Duration::from_secs(30*60))=>{
                        cancel.cancel();
                        let result=future.await;
                        (result,true)
                    }
                }
            };
            if expired {
                turn.status = "partial".into();
                turn.info="Limite de 30 minutes atteinte. Les commandes ont été arrêtées, la mission peut être reprise.".into();
            } else if cancel.is_cancelled() && turn.extra["confirmed"] != true {
                turn.status = "cancelled".into();
                turn.info=if turn.steps.last().is_some_and(|s|s.starts_with("Opération approuvée")){"Arrêt demandé après accord. Vérifie le projet dans l’éditeur avant de recommencer."}else{"Interrompu à ta demande."}.into();
            } else if let Err(e) = result {
                turn.status = "error".into();
                turn.info = shorten(&format!("{e:#}"), 900);
            } else {
                turn.status = if turn.info.is_empty() {
                    "done"
                } else {
                    "partial"
                }
                .into();
            }
            crate::connectors::finish_editor(&mut turn);
            turn.finish_activity();
            state.finish(&turn);
        });
        Ok(())
    }
    async fn process(
        &self,
        t: &mut Turn,
        msg: &Message,
        cancel: &CancellationToken,
        attachments: Vec<(String, String)>,
    ) -> Result<()> {
        if t.mode == Mode::Work && t.checkpoint.composed {
            self.library.refresh_export(t);
            return crate::agent::working::exports(&self.root, t, &self.db, &self.bridge, cancel)
                .await;
        }
        if !msg.choice.operation.is_empty() {
            return self
                .hub
                .direct(&self.root, &self.bridge, &self.db, t, &msg.choice, cancel)
                .await;
        }
        if msg.choice.connection.is_empty() {
            let lib = self.library.clone();
            self.interrupt_index(false);
            let token = cancel.clone();
            let mut work = t.clone();
            let (prepared, finished) = tokio::task::spawn_blocking(move || -> Result<_> {
                let finished = lib.prepare(&mut work, &token)?;
                Ok((work, finished))
            })
            .await??;
            *t = prepared;
            if finished {
                return Ok(());
            }
        }
        let (emit, key, thread) = (self.bridge.emit.clone(), t.id.clone(), t.thread.clone());
        let status = Arc::new(move |label: String| {
            emit(json!({"type":"status","id":key,"thread":thread,"label":label}))
        });
        let tuning = t
            .checkpoint
            .preferences
            .as_ref()
            .context("Réglages de mission absents.")?
            .tuning
            .clone();
        let mut engine = self.engine.lock().await;
        let server = engine
            .ready_for_tuning(
                &self.model(t.model),
                &tuning,
                crate::preferences::context_demand(
                    t,
                    attachments.iter().map(|(_, text)| text.len()).sum(),
                ),
                cancel,
                status,
            )
            .await?;
        let loaded = json!({"type":"contextLoaded","id":t.id,"thread":t.thread,
            "requested":tuning.context,"effective":server.context,
            "confirmed":server.context_confirmed,"notice":server.context_notice});
        t.context_loaded = loaded.clone();
        self.bridge.send(loaded);
        let mut agent = Agent::new(
            server,
            t,
            cancel,
            &self.db,
            &self.bridge,
            &self.root,
            String::new(),
        )?;
        agent.answer_now = self
            .answer_control(&agent.turn.id, &agent.turn.thread)
            .context("Mission interrompue.")?;
        agent.prepare_documents(attachments).await?;
        if !msg.choice.connection.is_empty() {
            return self.hub.assist(&mut agent, &msg.choice, &msg.formats).await;
        }
        match msg.mode {
            Mode::Chat => agent.chat().await,
            Mode::Work => agent.work(&msg.formats).await,
            Mode::Dev if !agent.turn.checkpoint.project.is_empty() => {
                let p =
                    crate::workspace::Project::load(&self.root, &agent.turn.checkpoint.project)?;
                let full = self.workbench.is_full(&p.id);
                crate::studio::develop(&mut agent, &p, full).await
            }
            Mode::Dev => dev::develop(&mut agent).await,
        }
    }
    fn finish(&self, t: &Turn) {
        let mut visible = pack(t);
        if let Err(e) = self.db.update(t) {
            // J'affiche le résultat encore en mémoire sans promettre une reprise inexistante.
            visible["status"] = json!("partial");
            visible["resumable"] = json!(false);
            visible["info"] = json!(format!(
                "Dernière étape non sauvegardée. Copie la réponse avant de quitter ce fil. {} · {}",
                t.info,
                shorten(&e.to_string(), 240)
            ));
        }
        if !t.checkpoint.project.is_empty() {
            self.workbench.expire(&t.checkpoint.project);
        }
        self.release(&t.id);
        self.bridge.send(json!({"type":"finished","turn":visible}));
        let _ = self.list("");
    }
    fn export(self: &Arc<Self>, v: &Value) -> Result<()> {
        let mut t = self.db.turn(field(v, "id")?)?;
        let fmt: Format = serde_json::from_value(v["format"].clone())?;
        let token = self.reserve(&t.id, &t.thread)?;
        self.bridge
            .send(json!({"type":"busy","id":t.id,"thread":t.thread,"label":"Export du document…"}));
        let state = self.clone();
        tokio::spawn(async move {
            state.library.refresh_export(&mut t);
            match reports::export(&state.root, &t, fmt, &state.bridge.printer, &token).await {
                Ok(f) => t.files.push(f),
                Err(e) => state
                    .bridge
                    .send(json!({"type":"error","message":e.to_string()})),
            }
            state.finish(&t);
        });
        Ok(())
    }
    fn run_code(self: &Arc<Self>, v: &Value) -> Result<()> {
        let t = self.db.turn(field(v, "id")?)?;
        let mode = if v["tests"].as_bool().unwrap_or(false) {
            dev::sandbox::Entry::Tests
        } else {
            dev::sandbox::Entry::Main
        };
        let input: dev::RunInput =
            serde_json::from_value(v.get("input").cloned().unwrap_or_else(|| json!({})))?;
        let token = self.reserve(&t.id, &t.thread)?;
        self.bridge.send(json!({"type":"busy","id":t.id,"thread":t.thread,"label":"Python isolé en cours d’exécution…"}));
        let state = self.clone();
        tokio::spawn(async move {
            let output = dev::rerun(&state.root, &t, mode, input, &token)
                .await
                .unwrap_or_else(|e| format!("{e:#}"));
            state.release(&t.id);
            state
                .bridge
                .send(json!({"type":"console","id":t.id,"output":output}));
        });
        Ok(())
    }
    fn file(&self, v: &Value) -> Result<()> {
        let mut t = self.db.turn(field(v, "id")?)?;
        let idx = v["index"].as_u64().context("Index attendu")? as usize;
        let f = t.files.get(idx).context("Fichier inconnu")?;
        let path = policy::known_file(&self.root, f)?;
        match field(v, "op")? {
            "save" => {
                let Some(dest) = rfd::FileDialog::new().set_file_name(&f.name).save_file() else {
                    return Ok(());
                };
                let saved = policy::save_copy(&path, &dest, &f.name)?;
                self.bridge.send(json!({"type":"toast","message":format!("Copie enregistrée dans {}",saved.display())}));
            }
            "folder" => desktop::directory(path.parent().unwrap())?,
            "open"
                if matches!(f.kind.as_str(), "pdf" | "md" | "html" | "png")
                    && path.extension().is_some_and(|x| x == f.kind.as_str()) =>
            {
                desktop::open_target(path.as_os_str())?;
            }
            "preview" if matches!(f.kind.as_str(), "code" | "md" | "html" | "pdf" | "png") => {
                let mut value = json!({"type":"preview","title":f.name,"kind":f.kind});
                if f.kind == "code" || f.kind == "md" {
                    value["text"] = json!(String::from_utf8(policy::bounded(&path, 1_000_000)?)?);
                } else if f.kind == "png" {
                    use base64::Engine as _;
                    let bytes = policy::bounded(&path, 6_000_000)?;
                    ensure!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "Image non valide.");
                    value["image"] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
                } else {
                    self.library.refresh_export(&mut t);
                    value["html"] = json!(reports::render(&reports::markdown(&t)));
                }
                self.bridge.send(value);
            }
            _ => bail!("Action non autorisée sur ce fichier."),
        }
        Ok(())
    }
    fn download(self: &Arc<Self>, model: Model) -> Result<()> {
        use crate::download::{self, Phase};
        let exe = model::exe_dir()?;
        let root = model::installed(&exe)
            .context("Téléchargements disponibles dans la version installée.")?;
        crate::owned::owner(&root)?;
        ensure!(
            !self.diagnostic && !exe.join("modele-local.txt").exists(),
            "Téléchargement désactivé sur le poste de développement."
        );
        let folder = policy::checked_dir(&root, "modeles")?;
        ensure!(!self.model(model).present(), "Ce modèle est déjà présent.");
        let key = platform::id();
        let token = self.reserve(&key, "")?;
        self.bridge
            .send(json!({"type":"busy","id":key,"thread":"","label":"Connexion à Hugging Face…"}));
        let state = self.clone();
        tokio::spawn(async move {
            let (send, k) = (state.bridge.emit.clone(), key.clone());
            let progress: download::Progress = Arc::new(move |phase, n, total, _| {
                let step = if phase == Phase::Check {
                    "Vérification"
                } else {
                    "Téléchargement"
                };
                send(
                    json!({"type":"status","id":k,"label":format!("{step} · {} · {} %",model.title(),100*n/total)}),
                )
            });
            let result = download::acquire(&folder, model.asset(), &token, progress).await;
            state.release(&key);
            let note = if token.is_cancelled() {
                "Transfert en pause. Reprends-le dans les paramètres.".to_owned()
            } else {
                match result {
                    Ok(_) => "Modèle vérifié et disponible dans les paramètres.".into(),
                    Err(e) => format!("{e:#}"),
                }
            };
            state
                .bridge
                .send(json!({"type":"models","models":state.models(),"message":note}));
        });
        Ok(())
    }
    fn pdf_sample(&self) -> Result<()> {
        let mut t = Turn::new(
            "".into(),
            "Étude des températures en montagne".into(),
            Mode::Work,
            Model::Small,
        );
        t.answer=(1..=12).map(|i|format!("## Chapitre {i} · Mesure et précision\n\nLes mesures du jour confirment les écarts. Une température de **0 °C** correspond à **32 °F**. Voici les exemples du laboratoire.\n\n| Étape | Celsius | Fahrenheit |\n|---|---|---|\n| Gel | 0 °C | 32 °F |\n| Hiver | −40 °C | −40 °F |\n\n```python\ndef convertir(c):\n    return c * 9 / 5 + 32\n```\n\n")).collect();
        t.status = "done".into();
        self.db.begin(&t, "")?;
        self.load(&t.thread)?;
        Ok(())
    }
}
impl Controller for App {
    fn receive(&self, v: Value) -> Result<()> {
        let s = &self.0;
        match field(&v, "action")? {
            "planning" => s.planning(v),
            "gm" => s.gm_receive(v),
            "memory" => s.memory(v)?,
            "ready" => {
                let recovered = s.db.recover_settings()?;
                let mut prefs = s.prefs()?;
                if crate::install::opening()
                    && let Some((model, _, _)) = s.calibration()
                {
                    prefs.model = Some(model);
                }
                let exe = model::exe_dir()?;
                let local =
                    model::installed(&exe).is_some() && !exe.join("modele-local.txt").exists();
                let (profiles, revision, problem) = match s
                    .db
                    .profiles(s.calibration())
                    .and_then(|_| s.db.gm_snapshot())
                {
                    Ok(snapshot) => (snapshot.profiles.clone(), snapshot.revision(), None),
                    Err(e) => (
                        Profiles::initial(&prefs, s.calibration()),
                        0,
                        Some(e.to_string()),
                    ),
                };
                s.bridge.send(
                    json!({"type":"init","prefs":prefs,"models":s.models(),"installed":local,
                    "profiles":profiles,"revision":revision,"defaults":Profiles::default(),"problem":problem,
                    "opening":crate::install::opening(),"version":crate::owned::PUBLIC_VERSION}),
                );
                s.list("")?;
                s.load(&prefs.last)?;
                planning::ready();
                if recovered {
                    s.bridge.send(json!({"type":"toast","message":"Réglages généraux illisibles conservés à part. Web et GM désactivés. Vérifie les paramètres."}));
                }
            }
            "interfaceReady" => s.confirm_opening(),
            "profiles" => {
                let p: Profiles = serde_json::from_value(v["profiles"].clone())?;
                let rev = v["revision"]
                    .as_u64()
                    .context("Révision des préférences absente.")?;
                let saved = s.db.gm_preferences(rev, p)?;
                s.bridge.send(json!({"type":"profilesSaved","profiles":saved.profiles,"revision":saved.revision()}));
            }
            "prefs" => {
                let mut prefs: Settings = serde_json::from_value(v["prefs"].clone())?;
                prefs.clean();
                s.save_gm_settings(&prefs, v["gmToggle"] == true)?;
            }
            "list" => s.list(v["query"].as_str().unwrap_or(""))?,
            "load" => s.load_window(
                field(&v, "thread")?,
                v["anchor"].as_str().unwrap_or(""),
                v["direction"].as_str().unwrap_or("around"),
            )?,
            "draft" => s.db.save_draft(field(&v, "thread")?, field(&v, "text")?)?,
            "manage" => {
                let thread = field(&v, "thread")?;
                let op = field(&v, "op")?;
                if op == "delete" {
                    ensure!(
                        s.active
                            .lock()
                            .unwrap()
                            .as_ref()
                            .is_none_or(|t| t.thread != thread),
                        "Ce fil est en cours d’utilisation."
                    );
                }
                s.db.manage(thread, op, v["title"].as_str().unwrap_or(""))?;
                if op == "delete" {
                    s.attachments
                        .lock()
                        .unwrap()
                        .retain(|_, f| f.thread != thread);
                    s.bridge.send(json!({"type":"deleted","thread":thread}));
                }
                s.list("")?;
            }
            "workspace" => s.project_action(&v),
            "attach" => s.add_file(v["thread"].as_str().unwrap_or(""))?,
            "detach" => {
                s.attachments.lock().unwrap().remove(field(&v, "id")?);
            }
            "send" => s.submit(serde_json::from_value(v)?)?,
            "resume" => s.resume(&v)?,
            "answerNow" => {
                let id = field(&v, "id")?;
                let thread = field(&v, "thread")?;
                let seq = v["seq"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .context("Étape de réflexion absente.")?;
                let result = s
                    .answer_control(id, thread)
                    .ok_or("")
                    .and_then(|control| control.request(seq));
                s.bridge
                    .send(json!({"type":"answerNow","id":id,"thread":thread,"seq":seq,
                    "accepted":result.is_ok(),"message":result.err().unwrap_or_default()}));
            }
            "stop" => s.cancel(Some(field(&v, "id")?)),
            "consent" => s
                .bridge
                .resolve(field(&v, "key")?, v["value"].as_str().map(str::to_owned))?,
            "file" => s.file(&v)?,
            "export" => s.export(&v)?,
            "python" => s.run_code(&v)?,
            "source" => {
                let t = s.db.turn(field(&v, "id")?)?;
                let i = v["index"].as_u64().context("Numéro de source absent")?;
                let src = t.sources.get(i as usize).context("Source inconnue")?;
                let url = crate::search::public_url(&src.url)?;
                desktop::open_target(std::ffi::OsStr::new(url.as_str()))?;
            }
            "connections" => s.hub.list(&s.root, &s.bridge),
            "editor" => {
                s.idle()?;
                s.hub
                    .editor(&s.root, &s.bridge, field(&v, "op")?, field(&v, "editor")?)?;
            }
            "disconnect" => {
                s.idle()?;
                s.hub.close(&s.root, s.bridge.clone(), field(&v, "id")?)?;
            }
            "modelDownload" => s.download(serde_json::from_value(v["model"].clone())?)?,
            "unload" => {
                s.idle()?;
                s.engine.try_lock().context("Moteur occupé")?.unload();
                s.bridge.send(json!({"type":"unloaded","manual":true}))
            }
            "data" => desktop::directory(&s.root)?,
            "sample" if s.diagnostic => s.pdf_sample()?,
            _ => bail!("Commande inconnue."),
        }
        Ok(())
    }
    fn allow_close(&self) -> bool {
        self.0.workbench.close()
    }
    fn shutdown(&self) {
        crate::planning::voice::stop();
        self.0.cancel(None);
        if let Ok(mut engine) = self.0.engine.try_lock() {
            engine.unload()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repondre_maintenant_est_limite_au_tour_actif() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut state = etat_test(dir.path())?;
        let events = Arc::new(Mutex::new(Vec::new()));
        let received = events.clone();
        Arc::get_mut(&mut state).unwrap().bridge.emit =
            Arc::new(move |evt| received.lock().unwrap().push(evt));
        let app = App(state);
        let token = app.0.reserve("tour", "fil")?;
        assert!(app.0.answer_control("tour", "autre").is_none());
        assert!(app.0.answer_control("ancien", "fil").is_none());
        let request = json!({"action":"answerNow","id":"tour","thread":"fil","seq":5});
        assert!(
            app.receive(json!({"action":"answerNow","id":"tour","thread":"fil"}))
                .is_err()
        );
        app.receive(request.clone())?;
        assert!(!token.is_cancelled());
        app.receive(json!({"action":"stop","id":"tour"}))?;
        assert!(app.0.answer_control("tour", "fil").is_none());
        app.receive(request.clone())?;
        app.0.release("tour");
        let next = app.0.reserve("suite", "fil")?;
        app.receive(request)?;
        assert!(!next.is_cancelled() && !app.0.answer_control("suite", "fil").unwrap().accepted());
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 3);
        assert!(events.iter().all(|e| e
            == &json!({"type":"answerNow","id":"tour",
            "thread":"fil","seq":5,"accepted":false,"message":""})));
        Ok(())
    }

    #[test]
    fn sauvegarde_impossible_ne_simule_pas_une_reussite() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut state = etat_test(dir.path())?;
        let events = Arc::new(Mutex::new(Vec::new()));
        let received = events.clone();
        Arc::get_mut(&mut state).unwrap().bridge.emit =
            Arc::new(move |evt| received.lock().unwrap().push(evt));
        let mut t = Turn::new("".into(), "Essai".into(), Mode::Work, Model::Small);
        t.status = "done".into();
        t.answer = "Encore lisible".into();
        // La ligne n'existe plus. Une erreur de mise à jour ne doit pas afficher un succès.
        state.finish(&t);
        let all = events.lock().unwrap();
        let card = &all.iter().find(|e| e["type"] == "finished").unwrap()["turn"];
        assert_eq!(card["status"], "partial");
        assert_eq!(card["answer"], t.answer);
        assert_eq!(card["resumable"], false);
        assert!(card["info"].as_str().unwrap().contains("non sauvegardée"));
        Ok(())
    }

    pub(super) fn etat_test(root: &std::path::Path) -> Result<Arc<State>> {
        let db = Storage::open(root)?;
        Ok(Arc::new(State {
            gm: Default::default(),
            library: crate::knowledge::Library::new(root, db.clone()),
            transfers: Default::default(),
            indexing: Default::default(),
            root: root.into(),
            default: ModelPath::at(root, Model::Small),
            db,
            bridge: crate::bridge::mock(),
            engine: Default::default(),
            active: Mutex::new(None),
            last_use: Mutex::new(std::time::Instant::now()),
            attachments: Default::default(),
            diagnostic: true,
            hub: Hub::default(),
            workbench: Default::default(),
        }))
    }

    #[tokio::test]
    async fn reprise_par_la_commande_une_seule_fois_sans_modele() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let s = etat_test(dir.path())?;
        let mut old = Turn::new(
            "".into(),
            "Rapport volumineux ".repeat(1000),
            Mode::Work,
            Model::Small,
        );
        old.status = "partial".into();
        old.answer = "# Rapport\n\nUne synthèse de travail.".into();
        old.checkpoint.version = 1;
        old.checkpoint.composed = true;
        old.checkpoint.planned_exports = vec![Format::Md];
        s.db.begin(&old, "")?;
        s.db.save_draft(&old.thread, "Question suivante")?;
        let request = json!({"id":old.id});
        s.resume(&request)?;
        assert!(s.resume(&request).is_err());
        tokio::time::timeout(Duration::from_secs(5), async {
            while s.idle().is_err() {
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert!(s.resume(&request).is_err());
        let turns = s.db.history(&old.thread, 10)?;
        assert_eq!(turns.len(), 2);
        let new = &turns[1];
        assert_eq!(new.status, "done", "{}", new.info);
        assert_eq!(new.checkpoint.parent, old.id);
        assert_eq!(new.files.len(), 1);
        assert_eq!(new.files[0].kind, "md");
        reports::verify(dir.path(), &new.files[0])?;
        assert_eq!(s.db.draft(&old.thread)?, "Question suivante");
        Ok(())
    }

    #[test]
    fn editeur_ancien_ou_incertain_aucun_rejeu() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (pending, confirmed) in [(false, false), (true, false), (false, true)] {
            let mut t = Turn::new(
                "".into(),
                "Changer la lumière".into(),
                Mode::Dev,
                Model::Small,
            );
            t.checkpoint.editor_pending = pending;
            t.extra = json!({"confirmed":confirmed});
            Storage::open(dir.path())?.begin(&t, "")?;
            let s = etat_test(dir.path())?;
            let recovered = s.db.turn(&t.id)?;
            assert_eq!(recovered.status, "interrupted");
            assert_eq!(recovered.info.contains("Vérifie la scène"), pending);
            assert!(s.resume(&json!({"id":t.id})).is_err());
            assert!(s.idle().is_ok());
            assert_eq!(s.db.history(&t.thread, 10)?.len(), 1);
        }
        Ok(())
    }

    #[test]
    fn reprise_volontaire_garde_brouillon_et_version() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Storage::open(dir.path())?;
        let mut a = Turn::new(
            "".into(),
            "Crée une animation".into(),
            Mode::Dev,
            Model::Small,
        );
        a.checkpoint.version = 1;
        a.checkpoint.dev = json!({"version":"Privée","code":"exemple"});
        a.record("Développeur", "model", 1, "Code");
        db.begin(&a, "")?;
        db.save_draft(&a.thread, "Brouillon de la question suivante")?;
        let db = Storage::open(dir.path())?;
        let old = db.turn(&a.id)?;
        assert!(old.can_resume());
        let shown = pack(&old);
        assert!(shown.get("checkpoint").is_none() && !shown.to_string().contains("Privée"));
        assert_eq!(shown["resumable"], true);
        let mut t = Turn::new(old.thread.clone(), old.input.clone(), old.mode, old.model);
        restore(dir.path(), &mut t, old)?;
        assert_eq!(t.checkpoint.parent, a.id);
        assert_ne!(t.id, a.id);
        assert_eq!(t.checkpoint.dev["code"], "exemple");
        db.begin(&t, &a.thread)?;
        assert!(db.begin(&t, &a.thread).is_err());
        assert_eq!(db.draft(&a.thread)?, "Brouillon de la question suivante");
        let mut legacy: Turn = serde_json::from_value(
            json!({"mode":"dev","status":"interrupted","input":"demande ancienne"}),
        )?;
        assert!(!legacy.can_resume());
        legacy.checkpoint.version = 1;
        legacy.checkpoint.editor_pending = true;
        assert!(!legacy.can_resume());
        Ok(())
    }

    #[test]
    fn pas_de_substitution_de_piece_jointe() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut old = Turn::new("".into(), "Analyse".into(), Mode::Work, Model::Small);
        old.status = "partial".into();
        old.checkpoint.version = 1;
        let mut file = Attachment {
            thread: String::new(),
            name: "notes.md".into(),
            data: "Original".into(),
        };
        old.attachments.push(file.name.clone());
        old.checkpoint.attachment_ids.push(attachment_id(&file));
        let mut t = Turn::new(old.thread.clone(), old.input.clone(), old.mode, old.model);
        assert!(restore(dir.path(), &mut t, old.clone()).is_err());
        file.data = "Modifié".into();
        t.attachments.push(file.name.clone());
        t.checkpoint.attachment_ids.push(attachment_id(&file));
        assert!(restore(dir.path(), &mut t, old.clone()).is_err());
        t.checkpoint.attachment_ids = old.checkpoint.attachment_ids.clone();
        restore(dir.path(), &mut t, old)?;
        Ok(())
    }

    #[tokio::test]
    async fn reprise_apres_publication_sans_dupliquer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let db = Storage::open(root)?;
        let bridge = crate::bridge::mock();
        let cancel = CancellationToken::new();
        let mut t = Turn::new("".into(), "Rapport".into(), Mode::Work, Model::Small);
        db.begin(&t, "")?;
        t.checkpoint.version = 1;
        t.checkpoint.planned_exports = vec![Format::Md, Format::Html, Format::Pdf];
        t.checkpoint.composed = true;
        t.answer = "# Exemple\n\nLe document est prêt à relire.".into();
        crate::agent::working::exports(root, &mut t, &db, &bridge, &cancel).await?;
        assert!(t.info.contains("pdf"));
        assert_eq!(t.files.len(), 2);
        let first = t.files[0].path.clone();
        let second = t.files[1].path.clone();
        // La publication a eu lieu, mais l'arrêt a empêché la dernière écriture en base.
        t.checkpoint.receipt = t.files.pop();
        t.status = "interrupted".into();
        db.update(&t)?;
        let mut next = Turn::new(t.thread.clone(), t.input.clone(), t.mode, t.model);
        restore(root, &mut next, db.turn(&t.id)?)?;
        assert_eq!(next.files.len(), 2);
        db.begin(&next, &next.thread)?;
        crate::agent::working::exports(root, &mut next, &db, &bridge, &cancel).await?;
        assert_eq!(next.files[0].path, first);
        assert_eq!(next.files[1].path, second);
        // Une seule nouvelle tentative d'export, suivie du récapitulatif des fichiers relus.
        assert_eq!(
            next.activity.iter().filter(|e| e.phase == "export").count(),
            1
        );
        assert!(
            next.activity
                .last()
                .unwrap()
                .label
                .starts_with("Documents vérifiés")
        );
        assert!(next.activity[0].label.contains("PDF"));
        std::fs::write(root.join(&second), "Note personnelle")?;
        assert_eq!(crate::agent::working::reconcile(root, &mut next).len(), 1);
        assert_eq!(next.files.len(), 1);
        crate::agent::working::exports(root, &mut next, &db, &bridge, &cancel).await?;
        assert_ne!(next.files[1].path, second);
        assert_eq!(
            std::fs::read_to_string(root.join(second))?,
            "Note personnelle"
        );
        Ok(())
    }
    #[test]
    fn indicateur_equipe_fixe_au_depart_de_la_mission() {
        for mode in [Mode::Chat, Mode::Work, Mode::Dev] {
            for active in [false, true] {
                let mut t = Turn::new("".into(), "Essai".into(), mode, Model::Small);
                t.thinking = active;
                assert!(pack(&t).get("multi_agent").is_none());
                t.checkpoint.version = 1;
                t.record("Architecte", "model", 1, "Découpage");
                let multi = mode != Mode::Chat && active;
                assert_eq!(t.multi_agent(), multi);
                assert_eq!(
                    t.activity[0].role,
                    if multi {
                        "Esclave 2 · Architecte"
                    } else {
                        "Issou.AI"
                    }
                );
                let data = pack(&t);
                if mode == Mode::Chat {
                    assert!(data.get("multi_agent").is_none())
                } else {
                    assert_eq!(data["multi_agent"], multi)
                }
            }
        }
    }

    #[test]
    fn reprise_memoire_ajout_unique() -> Result<()> {
        use crate::knowledge::{FOLDER, Library, command};
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let db = Storage::open(root)?;
        let lib = Library::new(root, db.clone());
        command(&lib, &json!({"op":"mkdir","path":"Jeux"}))?;
        command(
            &lib,
            &json!({"op":"save","path":"Jeux/Alice.md","text":"Début"}),
        )?;
        let list = command(&lib, &json!({"op":"list"}))?;
        let folder = list["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["path"] == "Jeux")
            .unwrap();
        command(
            &lib,
            &json!({"op":"rules","id":folder["id"],"rules":{"write":"auto"}}),
        )?;
        let mut t = Turn::new(
            "".into(),
            "Ajoute Jeux/Alice.md : Mon ajout".into(),
            Mode::Work,
            Model::Small,
        );
        t.checkpoint.version = 1;
        db.begin(&t, "")?;
        lib.prepare(&mut t, &CancellationToken::new())?;
        let path = root.join(FOLDER).join("Jeux/Alice.md");
        assert_eq!(std::fs::read_to_string(&path)?, "Début\nMon ajout");
        let origin = t.id.clone();
        drop(lib);
        drop(db);
        // Une coupure juste après l’écriture ne laisse pas le temps de finir le tour.
        for _ in 0..2 {
            let db = Storage::open(root)?;
            let old = db.turn(&t.id)?;
            let mut next = Turn::new(old.thread.clone(), old.input.clone(), old.mode, old.model);
            restore(root, &mut next, old)?;
            assert_eq!(next.checkpoint.origin, origin);
            db.begin(&next, &t.thread)?;
            let lib = Library::new(root, db);
            lib.prepare(&mut next, &CancellationToken::new())?;
            assert_eq!(std::fs::read_to_string(&path)?, "Début\nMon ajout");
            t = next;
        }
        Ok(())
    }

    #[test]
    fn inactivite_depuis_la_derniere_reponse() -> Result<()> {
        let d = tempfile::tempdir()?;
        let s = etat_test(d.path())?;
        let start = std::time::Instant::now();
        *s.last_use.lock().unwrap() = start - Duration::from_secs(51);
        s.reserve("court", "")?;
        s.release("court");
        let end = *s.last_use.lock().unwrap();
        assert!(end >= start);
        assert!(!s.idle_expired(1, end + Duration::from_secs(2)));
        assert!(s.idle_expired(1, end + Duration::from_secs(60)));
        assert!(!s.idle_expired(0, end + Duration::from_secs(5000)));
        Ok(())
    }

    #[test]
    fn suppression_reussie_libere_seulement_les_pieces_du_fil() -> Result<()> {
        let d = tempfile::tempdir()?;
        let s = etat_test(d.path())?;
        let app = App(s.clone());
        let fil = Turn::new("".into(), "Test".into(), Mode::Chat, Model::Small);
        s.db.begin(&fil, "")?;
        let cmd = json!({"action":"manage","op":"delete","thread":fil.thread});
        for owner in [&fil.thread, &platform::id()] {
            for _ in 0..6 {
                s.attachments.lock().unwrap().insert(
                    platform::id(),
                    Attachment {
                        thread: owner.clone(),
                        name: "nom".into(),
                        data: "test".into(),
                    },
                );
            }
        }
        s.reserve("actif", &fil.thread)?;
        assert!(app.receive(cmd.clone()).is_err());
        assert_eq!(s.attachments.lock().unwrap().len(), 12);
        s.release("actif");
        app.receive(cmd)?;
        let files = s.attachments.lock().unwrap();
        assert_eq!(files.len(), 6);
        assert!(files.values().all(|f| f.thread != fil.thread));
        Ok(())
    }

    #[test]
    fn demarrage_apres_reglages_endommages() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut s = etat_test(d.path())?;
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        Arc::get_mut(&mut s).unwrap().bridge.emit = Arc::new(move |e| sink.lock().unwrap().push(e));
        let app = App(s.clone());
        let fil = Turn::new(
            "".into(),
            "Conversation intacte".into(),
            Mode::Chat,
            Model::Small,
        );
        s.db.begin(&fil, "")?;
        let profiles = s.db.profiles(None)?;
        let note = crate::knowledge::command(
            &s.library,
            &json!({"op":"save","path":"Essai.md","text":"Fiche intacte"}),
        )?;
        let conn = s.db.connect()?;
        conn.execute("INSERT OR REPLACE INTO config VALUES ('settings','{')", [])?;
        assert!(s.db.settings().is_err());
        app.receive(json!({"action":"ready"}))?;
        let settings = s.db.settings()?;
        assert!(!settings.web && !settings.gm);
        assert_eq!(s.db.profiles(None)?, profiles);
        assert_eq!(s.db.turn(&fil.id)?.input, fil.input);
        let reopened = crate::knowledge::Library::new(d.path(), s.db.clone());
        let saved = crate::knowledge::command(
            &reopened,
            &json!({"op":"read","id":note["id"],"rev":note["rev"]}),
        )?;
        assert_eq!(saved["text"], "Fiche intacte");
        assert!(!s.db.recover_settings()?);
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM config WHERE key GLOB 'settings.damaged.*' AND value='{'",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            1
        );
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| e["type"] == "init" && e["prefs"]["web"] == false)
        );
        Ok(())
    }

    #[test]
    fn html_et_commandes_non_fiables() {
        let mut t = Turn::new("".into(), "Question".into(), Mode::Chat, Model::Small);
        t.answer="<iframe src='https://ailleurs.fr' />\n<script>window.ipc.postMessage('close')</script>".into();
        let data = pack(&t);
        assert!(!data["html"].as_str().unwrap().contains("<iframe"));
        assert!(!data["html"].as_str().unwrap().contains("<script>"));
        assert!(
            serde_json::from_value::<Message>(json!({"mode":"exec","text":"commande"})).is_err()
        );
    }
}
