//! Fenêtre Windows, protocole de ressources embarquées et file d'impression privée.
use crate::{
    bridge::Bridge,
    model,
    platform::{self, wide},
    reports::PdfResult,
};
use anyhow::{Context, Result, ensure};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    fs,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::IconExtWindows,
    window::{Icon, ResizeDirection, Window, WindowBuilder},
};
use webview2_com::{
    CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::*, PrintToPdfCompletedHandler,
};
use windows::{
    Win32::{
        System::Com::{STGM_CREATE, STGM_SHARE_EXCLUSIVE, STGM_WRITE},
        UI::Shell::SHCreateStreamOnFileEx,
    },
    core::{Interface, PCWSTR},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
};
use wry::{
    NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows, http::Response,
};

const HOST: &str = "https://issou.localhost/";
const BROWSER: &str = "--disable-background-networking --disable-extensions --disable-sync --no-first-run --disk-cache-size=12582912 --media-cache-size=1048576 --disable-features=msEdgeSidebarV2,msEdgeShoppingAssistant";
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; object-src 'none'; frame-src 'none'; connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub type Resource = (&'static str, &'static [u8]);
pub type Assets = fn(&str) -> Option<Resource>;
pub trait Controller {
    fn receive(&self, request: Value) -> Result<()>;
    fn shutdown(&self);
    fn allow_close(&self) -> bool {
        true
    }
}
#[derive(Copy, Clone, PartialEq)]
pub enum Kind {
    App,
    Installer,
}
pub struct ContextWindow {
    pub root: PathBuf,
    pub bridge: Bridge,
    pub diagnostic: bool,
}
type Proxy = EventLoopProxy<Action>;
enum Action {
    Input(String),
    Send(Value),
    Print(String, PathBuf, PdfResult),
    Page(String),
    Printed(String, Result<()>),
    Captured(String, Result<()>),
}
struct Printing {
    id: String,
    view: WebView,
    _window: Window,
    path: PathBuf,
    tx: PdfResult,
    started: Instant,
    submitted: bool,
}
impl Printing {
    fn create(
        target: &EventLoopWindowTarget<Action>,
        proxy: Proxy,
        context: &mut WebContext,
        html: String,
        path: PathBuf,
        tx: PdfResult,
    ) -> Result<Self> {
        let id = platform::id();
        let key = id.clone();
        let hidden = WindowBuilder::new()
            .with_title("Issou.AI • Impression")
            .with_visible(false)
            .with_inner_size(LogicalSize::new(900.0, 1100.0))
            .build(target)?;
        let view = WebViewBuilder::new_with_web_context(context)
            .with_additional_browser_args(BROWSER)
            .with_html(html)
            .with_javascript_disabled()
            .with_devtools(false)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html"))
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = proxy.send_event(Action::Page(key.clone()));
                }
            })
            .build(&hidden)?;
        Ok(Self {
            id,
            view,
            _window: hidden,
            path,
            tx,
            started: Instant::now(),
            submitted: false,
        })
    }
    fn start(&mut self, proxy: Proxy) -> Result<()> {
        if self.submitted {
            return Ok(());
        }
        self.submitted = true;
        let key = self.id.clone();
        let control: ICoreWebView2_7 = self.view.webview().cast()?;
        let done = PrintToPdfCompletedHandler::create(Box::new(move |result, success| {
            let outcome = if success && result.is_ok() {
                Ok(())
            } else {
                Err(anyhow::anyhow!("WebView2 n’a pas pu imprimer le document."))
            };
            let _ = proxy.send_event(Action::Printed(key, outcome));
            Ok(())
        }));
        let path = wide(&self.path);
        let env: ICoreWebView2Environment6 = self.view.environment().cast()?;
        // WebView2 utilise des pouces et choisit le format Letter si je laisse ses options par défaut.
        unsafe {
            let settings = env.CreatePrintSettings()?;
            settings.SetPageWidth(210. / 25.4)?;
            settings.SetPageHeight(297. / 25.4)?;
            settings.SetShouldPrintHeaderAndFooter(false)?;
            settings.SetShouldPrintBackgrounds(true)?;
            control.PrintToPdf(PCWSTR(path.as_ptr()), &settings, &done)?;
        }
        Ok(())
    }
}
fn capture(view: &WebView, root: &Path, name: &str, proxy: Proxy) -> Result<()> {
    ensure!(
        name.len() < 64 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Nom de capture invalide."
    );
    let path = wide(root.join(format!("{name}.png")));
    let label = name.to_owned();
    unsafe {
        let stream = SHCreateStreamOnFileEx(
            PCWSTR(path.as_ptr()),
            (STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE).0,
            0,
            true,
            None,
        )?;
        let owner = stream.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            drop(owner);
            let _ = proxy.send_event(Action::Captured(label, result.map_err(Into::into)));
            Ok(())
        }));
        view.webview().CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &done,
        )?;
    }
    Ok(())
}
pub fn ask_native(title: &str, body: &str) -> bool {
    MessageDialog::new()
        .set_title(title)
        .set_description(body)
        .set_level(MessageLevel::Info)
        .set_buttons(MessageButtons::YesNo)
        .show()
        == MessageDialogResult::Yes
}
pub fn alert(body: &str) {
    MessageDialog::new()
        .set_title("Issou.AI")
        .set_description(body)
        .set_level(MessageLevel::Error)
        .show();
}
pub(crate) fn single_instance(diagnostic: bool) -> Result<OwnedHandle> {
    let name = if diagnostic {
        format!("Local\\IssouAI-test-{}", platform::id())
    } else {
        "Local\\DonjDev-IssouAI-session".into()
    };
    let raw = unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) };
    let status = unsafe { GetLastError() };
    ensure!(!raw.is_null(), "Verrou de session indisponible.");
    let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
    ensure!(
        status != ERROR_ALREADY_EXISTS,
        "Issou.AI ou son installateur est déjà ouvert. Fermez l’autre fenêtre avant de continuer."
    );
    Ok(owned)
}
pub fn directory(root: &Path) -> Result<()> {
    ensure!(root.is_dir(), "Le dossier n’existe plus.");
    open_target(root.as_os_str())
}
pub fn open_target(target: &std::ffi::OsStr) -> Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(target).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        (result as isize) > 32,
        "Windows n’a pas trouvé d’application associée."
    );
    Ok(())
}
fn post(view: &WebView, value: Value) {
    let _ = view.evaluate_script(&format!("window.issouEvent?.({value})"));
}

// Seul le clic explicite sur une notification rend le focus à Issou.
// Un rappel ordinaire ne doit pas interrompre la saisie.
fn planning_focus(app: bool, diagnostic: bool, event: &Value) -> bool {
    app && !diagnostic
        && event["type"] == "planningTick"
        && event["openId"].as_str().is_some_and(|id| !id.is_empty())
}

#[test]
fn planning_focus_uniquement_au_clic_hors_diagnostic() {
    let click = json!({"type":"planningTick","openId":"notification"});
    assert!(planning_focus(true, false, &click));
    assert!(!planning_focus(true, true, &click));
    assert!(!planning_focus(false, false, &click));
    for event in [
        json!({"type":"planningTick","alerts":[{"id":"notification"}]}),
        json!({"type":"planningTick","openId":""}),
        json!({"type":"planningTick","openId":true}),
        json!({"type":"planning","openId":"notification"}),
    ] {
        assert!(!planning_focus(true, false, &event));
    }
}

fn drag(window: &Window, direction: &str) {
    let dir = match direction {
        "n" => ResizeDirection::North,
        "e" => ResizeDirection::East,
        "s" => ResizeDirection::South,
        "w" => ResizeDirection::West,
        "ne" => ResizeDirection::NorthEast,
        "se" => ResizeDirection::SouthEast,
        "sw" => ResizeDirection::SouthWest,
        "nw" => ResizeDirection::NorthWest,
        _ => return,
    };
    if !window.is_maximized() {
        let _ = window.drag_resize_window(dir);
    }
}
fn resource(path: &str, assets: Assets) -> Response<Cow<'static, [u8]>> {
    let res = match path {
        "/panda.png" => Some((
            "image/png",
            include_bytes!("../resources/panda.png").as_slice(),
        )),
        "/common.css" => Some((
            "text/css; charset=utf-8",
            include_bytes!("../ui/shared/common.css").as_slice(),
        )),
        "/common.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/shared/common.js").as_slice(),
        )),
        _ => assets(path),
    };
    let (status, mime, bytes) = res
        .map(|(m, b)| (200, m, b))
        .unwrap_or((404, "text/plain", &[]));
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", CSP)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(Cow::Borrowed(bytes))
        .unwrap()
}
fn trusted(url: &str) -> bool {
    url == HOST || url == "issou://localhost/" || url == "issou://localhost"
}
pub fn run(
    kind: Kind,
    assets: Assets,
    create: impl FnOnce(ContextWindow) -> Result<Box<dyn Controller>>,
) {
    if let Err(e) = launch(kind, assets, create) {
        alert(&format!("{e:#}"));
        if kind == Kind::App
            && !std::env::args().any(|a| a == "--diagnostic-ui")
            && !crate::install::opening()
        {
            crate::gm::offer_rescue();
        }
        std::process::exit(1)
    }
}
fn launch(
    kind: Kind,
    assets: Assets,
    create: impl FnOnce(ContextWindow) -> Result<Box<dyn Controller>>,
) -> Result<()> {
    let app = kind == Kind::App;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let diagnostic = args.iter().any(|a| a == "--diagnostic-ui");
    let guard = if app && crate::install::opening() {
        use windows_sys::Win32::System::Threading::{MUTEX_MODIFY_STATE, OpenMutexW};
        // Le même objet noyau reste vivant quand le programme d'installation
        // se ferme. Le nom aléatoire du signal exclut les lancements ordinaires.
        let raw = unsafe {
            OpenMutexW(
                MUTEX_MODIFY_STATE,
                0,
                wide("Local\\DonjDev-IssouAI-session").as_ptr(),
            )
        };
        ensure!(
            !raw.is_null(),
            "Le programme d’installation n’est plus ouvert."
        );
        unsafe { OwnedHandle::from_raw_handle(raw) }
    } else if args.iter().any(|a| a == "--depuis-installateur") {
        let start = Instant::now();
        loop {
            match single_instance(false) {
                Ok(g) => break g,
                Err(_) if start.elapsed() < Duration::from_secs(8) => {
                    std::thread::sleep(Duration::from_millis(120))
                }
                Err(e) => return Err(e),
            }
        }
    } else {
        single_instance(diagnostic)?
    };
    let root = if diagnostic {
        let dir = std::env::current_dir()?.join("target").join("diagnostics");
        fs::create_dir_all(&dir)?;
        let dir = dir.join(format!(
            "{}-{}",
            if app { "app" } else { "installer" },
            platform::id()
        ));
        fs::create_dir(&dir)?;
        dir
    } else {
        model::local_data()?
    };
    fs::create_dir_all(&root)?;
    crate::prerequisites::ensure_webview(&root)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let _context = rt.enter();
    let events = EventLoopBuilder::<Action>::with_user_event().build();
    let proxy = events.create_proxy();
    let page = proxy.clone();
    let printer = proxy.clone();
    let ipc = proxy.clone();
    let bridge = Bridge::new(
        Arc::new(move |v| {
            let _ = page.send_event(Action::Send(v));
        }),
        Arc::new(move |html, path, tx| {
            let _ = printer.send_event(Action::Print(html, path, tx));
        }),
    );
    let controller = create(ContextWindow {
        root: root.clone(),
        bridge,
        diagnostic,
    })?;
    let (width, height) = if app { (1290., 820.) } else { (1070., 646.) };
    let mut size: LogicalSize<f64> = LogicalSize::new(width, height);
    if let Some(screen) = events.primary_monitor() {
        let monitor = screen.size().to_logical::<f64>(screen.scale_factor());
        size.width = size.width.min((monitor.width - 54.).max(720.));
        size.height = size.height.min((monitor.height - 78.).max(495.));
    }
    if diagnostic {
        size = LogicalSize::new(width, height)
    }
    let window = WindowBuilder::new()
        .with_title(
            if diagnostic && app && args.iter().any(|a| a == "--mesure-scene") {
                "Issou.AI • Test de performances (profil isolé)"
            } else if app {
                "Issou.AI"
            } else {
                "Installer Issou.AI"
            },
        )
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(if app { 660. } else { 740. }, 490.))
        .with_visible(false)
        .with_decorations(false)
        .build(&events)?;
    let diagnostic_path = root.clone();
    let mut context = WebContext::new(Some(root.join(if app { "Vue" } else { "VueInstallation" })));
    let mode = if diagnostic {
        if app && args.iter().any(|a| a == "--scene-visible") {
            "scene"
        } else if app && args.iter().any(|a| a == "--mesure-scene") {
            "benchmark"
        } else if app && args.iter().any(|a| a == "--essai-repondre") {
            "answer-now"
        } else if app && args.iter().any(|a| a == "--essai-debit-gm") {
            "gm-speed"
        } else if app && args.iter().any(|a| a == "--essai-gm") {
            "gm"
        } else if app && args.iter().any(|a| a == "--essai-ide") {
            "ide"
        } else if app && args.iter().any(|a| a == "--essai-planning") {
            "planning"
        } else if app && args.iter().any(|a| a == "--essai-vis") {
            "screw"
        } else if app && args.iter().any(|a| a == "--essai-rapport-memoire") {
            "memory-report"
        } else if app && args.iter().any(|a| a == "--essai-memoire") {
            "memory"
        } else if app && args.iter().any(|a| a == "--essai-fonctions") {
            "complete"
        } else if args.iter().any(|a| a == "--conversation") {
            "chat"
        } else if args.iter().any(|a| a == "--essai-pilote") {
            "pilot"
        } else {
            "layout"
        }
    } else {
        ""
    };
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_devtools(false)
        .with_browser_accelerator_keys(false)
        .with_autoplay(false)
        .with_additional_browser_args(BROWSER)
        .with_background_color((16, 15, 18, 255))
        .with_https_scheme(true)
        .with_custom_protocol("issou".into(), move |_, req| {
            resource(req.uri().path(), assets)
        })
        .with_ipc_handler(move |req| {
            if diagnostic && !diagnostic_path.join("ouverture.txt").exists() {
                let _ = fs::write(diagnostic_path.join("ouverture.txt"), req.uri().to_string());
            }
            if req.body().len() < 550_000 && trusted(&req.uri().to_string()) {
                let _ = ipc.send_event(Action::Input(req.into_body()));
            }
        })
        .with_navigation_handler(|url| trusted(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_initialization_script(format!("window.diagnostic={mode:?};"))
        .with_url("issou://localhost/")
        .build(&window)
        .context("Ouverture de WebView2")?;
    // La cadence d'une scène WebGL se mesure dans une fenêtre au premier plan.
    if !diagnostic || matches!(mode, "scene" | "benchmark") {
        window.set_visible(true);
    }
    let mut printing: Option<Printing> = None;
    let mut exiting = false;
    let mut saving: Option<Instant> = None;
    let started = Instant::now();
    if diagnostic {
        fs::write(root.join("demarrage.txt"), mode)?;
    }
    events.run(move |event, target, flow| {
        let _keep = (&guard, &rt);
        *flow = if let Some(at) = saving {
            ControlFlow::WaitUntil(at + Duration::from_millis(700))
        } else if diagnostic || printing.is_some() {
            ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(1))
        } else {
            ControlFlow::Wait
        };
        let quit = |flow: &mut ControlFlow| {
            controller.shutdown();
            *flow = ControlFlow::Exit;
        };
        let failure = |s: String| {
            if diagnostic {
                let _ = fs::write(root.join("erreur.txt"), &s);
            }
            post(&web, json!({"type":"error","message":s}));
        };
        let timeout = if mode == "benchmark" { 1200 } else { 490 };
        if diagnostic && started.elapsed() > Duration::from_secs(timeout) {
            let _ = fs::write(
                root.join("expiration.txt"),
                "Le parcours n’a pas été terminé.",
            );
            quit(flow);
            return;
        }
        if printing
            .as_ref()
            .is_some_and(|p| p.started.elapsed() > Duration::from_secs(55))
        {
            let p = printing.take().unwrap();
            let _ =
                p.tx.send(Err(anyhow::anyhow!("Délai d’impression dépassé.")));
        }
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } if window_id == window.id() => exiting = controller.allow_close(),
            Event::UserEvent(Action::Input(raw)) => {
                let Ok(v) = serde_json::from_str::<Value>(&raw) else {
                    return;
                };
                match v["action"].as_str().unwrap_or_default() {
                    "close" => exiting = controller.allow_close(),
                    "max" => window.set_maximized(!window.is_maximized()),
                    "min" => window.set_minimized(true),
                    "drag" => {
                        let _ = window.drag_window();
                    }
                    "resize" => drag(&window, v["side"].as_str().unwrap_or("")),
                    "consent" => {
                        if let Err(e) = controller.receive(v) {
                            failure(e.to_string())
                        }
                    }
                    "capture" if diagnostic => {
                        if let Err(e) =
                            capture(&web, &root, v["name"].as_str().unwrap_or(""), proxy.clone())
                        {
                            failure(e.to_string())
                        }
                    }
                    "viewport" if diagnostic => {
                        let w = v["width"].as_u64().unwrap_or(960).clamp(660, 2000);
                        let h = v["height"].as_u64().unwrap_or(620).clamp(490, 1200);
                        window.set_inner_size(LogicalSize::new(w as f64, h as f64));
                        let _ = web.zoom(v["zoom"].as_f64().unwrap_or(1.).clamp(0.75, 2.0));
                    }
                    "diagnostic" if diagnostic => {
                        let _ = fs::write(
                            root.join("resultat.json"),
                            serde_json::to_string_pretty(&v).unwrap(),
                        );
                        exiting = true;
                    }
                    _ => {
                        if let Err(e) = controller.receive(v) {
                            failure(format!("{e:#}"))
                        }
                    }
                }
            }
            Event::UserEvent(Action::Send(v)) => {
                if planning_focus(app, diagnostic, &v) {
                    if window.is_minimized() {
                        window.set_minimized(false);
                    }
                    window.set_focus();
                    let _ = web.focus();
                }
                post(&web, v)
            }
            Event::UserEvent(Action::Print(html, path, tx)) => {
                if printing.is_some() {
                    let _ = tx.send(Err(anyhow::anyhow!(
                        "Imprimante occupée. Réessayez dans quelques secondes."
                    )));
                } else {
                    match Printing::create(target, proxy.clone(), &mut context, html, path, tx) {
                        Ok(p) => printing = Some(p),
                        Err(e) => failure(e.to_string()),
                    }
                }
            }
            Event::UserEvent(Action::Page(key)) => {
                if let Some(p) = printing.as_mut().filter(|p| p.id == key) {
                    if let Err(e) = p.start(proxy.clone()) {
                        let _ = proxy.send_event(Action::Printed(key, Err(e)));
                    }
                }
            }
            Event::UserEvent(Action::Printed(key, outcome)) => {
                if printing.as_ref().is_some_and(|p| p.id == key) {
                    let _ = printing.take().unwrap().tx.send(outcome);
                }
            }
            Event::UserEvent(Action::Captured(key, res)) => {
                if let Err(e) = res {
                    failure(e.to_string())
                } else {
                    post(&web, json!({"type":"captured","name":key}));
                }
            }
            _ => {}
        }
        if exiting && app && !diagnostic && saving.is_none() {
            // Je laisse le temps à la fenêtre d’envoyer le dernier brouillon, même après Alt+F4.
            exiting = false;
            saving = Some(Instant::now());
            post(&web, json!({"type":"finalizing"}));
            *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(700));
        }
        if exiting || saving.is_some_and(|at| at.elapsed() >= Duration::from_millis(700)) {
            quit(flow);
        }
    })
}
