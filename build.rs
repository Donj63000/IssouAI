fn main() {
    let version = env!("CARGO_PKG_VERSION");
    println!("cargo:rerun-if-changed=tools/edition.txt");
    for line in include_str!("tools/edition.txt").lines() {
        let (key, value) = line
            .split_once('=')
            .expect("Identité de livraison incorrecte");
        println!("cargo:rustc-env=ISSOU_{key}={value}");
    }
    println!("cargo:rerun-if-changed=resources/IssouAI.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("resources/IssouAI.ico")
            .set("ProductName", "Issou.AI")
            .set("FileDescription", "Issou.AI • Assistant local • bêta")
            .set("FileVersion", version)
            .set("ProductVersion", &format!("{version} bêta"))
            .set("CompanyName", "Donj Dev")
            .set("LegalCopyright", "© Donj Dev");
        res.compile()
            .expect("Je n’ai pas pu intégrer l’icône et la version Windows.");
    }
}
