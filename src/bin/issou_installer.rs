#![windows_subsystem = "windows"]
use issou_ai::{
    desktop::{self, Kind, Resource},
    install::{self, Package},
};
fn assets(path: &str) -> Option<Resource> {
    Some(match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../../ui/installer/index.html"),
        ),
        "/installer.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../../ui/installer/installer.css"),
        ),
        "/installer.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../ui/installer/installer.js"),
        ),
        "/diagnostic.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../ui/shared/diagnostic.js"),
        ),
        "/scene1.jpg" => ("image/jpeg", include_bytes!("../../resources/scene1.jpg")),
        "/scene2.jpg" => ("image/jpeg", include_bytes!("../../resources/scene2.jpg")),
        "/scene3.jpg" => ("image/jpeg", include_bytes!("../../resources/scene3.jpg")),
        "/scene4.jpg" => ("image/jpeg", include_bytes!("../../resources/scene4.jpg")),
        "/scene5.jpg" => ("image/jpeg", include_bytes!("../../resources/scene5.jpg")),
        "/scene6.jpg" => ("image/jpeg", include_bytes!("../../resources/scene6.jpg")),
        "/scene7.jpg" => ("image/jpeg", include_bytes!("../../resources/scene7.jpg")),
        "/scene8.jpg" => ("image/jpeg", include_bytes!("../../resources/scene8.jpg")),
        "/scene9.jpg" => ("image/jpeg", include_bytes!("../../resources/scene9.jpg")),
        "/scene10.jpg" => ("image/jpeg", include_bytes!("../../resources/scene10.jpg")),
        _ => return None,
    })
}
fn main() {
    #[cfg(feature = "bundle")]
    const PACKAGE: Package = Package {
        bytes: include_bytes!(env!("ISSOU_PACKAGE")),
        sha: env!("ISSOU_PACKAGE_SHA256"),
    };
    #[cfg(not(feature = "bundle"))]
    const PACKAGE: Package = Package {
        bytes: b"",
        sha: "",
    };
    desktop::run(Kind::Installer, assets, |ctx| install::create(ctx, PACKAGE))
}
