#![windows_subsystem = "windows"]
use issou_ai::{
    app,
    desktop::{self, Kind, Resource},
};
fn assets(path: &str) -> Option<Resource> {
    Some(match path {
        "/planning.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/planning.css"),
        ),
        "/planning-forms.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/planning-forms.css"),
        ),
        "/planning.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/planning.js"),
        ),
        "/planning-forms.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/planning-forms.js"),
        ),
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../ui/chat/index.html"),
        ),
        "/dev.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/dev.css"),
        ),
        "/dev.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/dev.js"),
        ),
        "/chat.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/chat.css"),
        ),
        "/gm.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/gm.css"),
        ),
        "/gm.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/gm.js"),
        ),
        "/memory.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/memory.js"),
        ),
        "/memory.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../ui/chat/memory.css"),
        ),
        "/preferences.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/preferences.js"),
        ),
        "/chat.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/chat.js"),
        ),
        "/energy.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/energy.js"),
        ),
        "/fusion.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/fusion.js"),
        ),
        "/activity.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/chat/activity.js"),
        ),
        "/diagnostic.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/shared/diagnostic.js"),
        ),
        "/chat.jpg" => ("image/jpeg", include_bytes!("../resources/chat.jpg")),
        "/work.jpg" => ("image/jpeg", include_bytes!("../resources/work.jpg")),
        "/dev.jpg" => ("image/jpeg", include_bytes!("../resources/dev.jpg")),
        _ => return None,
    })
}
fn main() {
    match issou_ai::planning::reminders::background_entry() {
        Ok(true) => return,
        Err(e) => {
            desktop::alert(&format!("{e:#}"));
            return;
        }
        Ok(false) => {}
    }
    match issou_ai::owned::uninstall_entry() {
        Ok(true) => return,
        Err(e) => {
            desktop::alert(&format!("{e:#}"));
            return;
        }
        Ok(false) => {}
    }
    if std::env::args().any(|a| a == "--secours-gm") {
        if let Err(e) = issou_ai::gm::rescue() {
            desktop::alert(&format!("{e:#}"));
        }
        return;
    }
    desktop::run(Kind::App, assets, app::create)
}
