#![windows_subsystem = "windows"]
//! Petit convertisseur Win32 autonome. Toute la logique métier est dans calcul.rs.
mod calcul;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};

type Handle = *mut c_void;
const ENTREE: usize = 1001;
const SENS: usize = 1002;
const CONVERTIR: usize = 1003;
const RESULTAT: usize = 1004;
const WM_COMMAND: u32 = 0x111;
const WM_DESTROY: u32 = 2;
const CB_GETCURSEL: u32 = 0x147;
const CB_ADDSTRING: u32 = 0x143;
const CB_SETCURSEL: u32 = 0x14e;

#[repr(C)]
struct Classe {
    style: u32,
    callback: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    extra_classe: i32,
    extra_fenetre: i32,
    instance: Handle,
    icone: Handle,
    curseur: Handle,
    fond: Handle,
    menu: *const u16,
    nom: *const u16,
}
#[repr(C)]
struct Message {
    fenetre: Handle,
    code: u32,
    w: usize,
    l: isize,
    heure: u32,
    x: i32,
    y: i32,
    reserve: u32,
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(nom: *const u16) -> Handle;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(classe: *const Classe) -> u16;
    fn LoadCursorW(instance: Handle, id: *const u16) -> Handle;
    fn CreateWindowExW(
        ex: u32,
        classe: *const u16,
        texte: *const u16,
        style: u32,
        x: i32,
        y: i32,
        largeur: i32,
        hauteur: i32,
        parent: Handle,
        id: Handle,
        instance: Handle,
        data: Handle,
    ) -> Handle;
    fn GetMessageW(msg: *mut Message, h: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn DefWindowProcW(h: Handle, m: u32, w: usize, l: isize) -> isize;
    fn GetDlgItem(h: Handle, id: i32) -> Handle;
    fn GetWindowTextW(h: Handle, buf: *mut u16, n: i32) -> i32;
    fn SetWindowTextW(h: Handle, texte: *const u16) -> i32;
    fn SendMessageW(h: Handle, m: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(h: Handle, mode: i32) -> i32;
    fn PostQuitMessage(code: i32);
}
fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe extern "system" fn fenetre(h: Handle, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_COMMAND if w & 0xffff == CONVERTIR => {
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(
                GetDlgItem(h, ENTREE as i32),
                buf.as_mut_ptr(),
                buf.len() as i32,
            );
            let texte = String::from_utf16_lossy(&buf[..n as usize]);
            let inverse = SendMessageW(GetDlgItem(h, SENS as i32), CB_GETCURSEL, 0, 0) == 1;
            let unite = if inverse { "°C" } else { "°F" };
            let resultat = match calcul::convertir(&texte, inverse) {
                Ok(x) => format!("{x:.2} {unite}"),
                Err(e) => e.to_string(),
            };
            SetWindowTextW(GetDlgItem(h, RESULTAT as i32), utf16(&resultat).as_ptr());
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
fn main() {
    // Les chaînes UTF-16 vivent jusqu'au retour de chaque appel natif.
    unsafe {
        let instance = GetModuleHandleW(null());
        let nom = utf16("AtelierConversion");
        let classe = Classe {
            style: 0,
            callback: fenetre,
            extra_classe: 0,
            extra_fenetre: 0,
            instance,
            icone: null_mut(),
            curseur: LoadCursorW(null_mut(), 32512usize as *const u16),
            fond: 6usize as Handle,
            menu: null(),
            nom: nom.as_ptr(),
        };
        assert_ne!(RegisterClassW(&classe), 0);
        let h = CreateWindowExW(
            0,
            nom.as_ptr(),
            utf16("Atelier · Températures").as_ptr(),
            0x00ca0000,
            190,
            170,
            490,
            260,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        assert!(!h.is_null());
        let champ = |classe: &str, texte: &str, id: usize, style: u32, x, y, largeur, hauteur| {
            let child = CreateWindowExW(
                0,
                utf16(classe).as_ptr(),
                utf16(texte).as_ptr(),
                0x50000000 | style,
                x,
                y,
                largeur,
                hauteur,
                h,
                id as Handle,
                instance,
                null_mut(),
            );
            assert!(!child.is_null());
            child
        };
        champ("STATIC", "Température à convertir", 0, 0, 24, 20, 415, 22);
        champ("EDIT", "", ENTREE, 0x810080, 24, 52, 144, 31);
        let sens = champ("COMBOBOX", "", SENS, 0x210003, 183, 52, 265, 132);
        for texte in ["Celsius vers Fahrenheit", "Fahrenheit vers Celsius"] {
            SendMessageW(sens, CB_ADDSTRING, 0, utf16(texte).as_ptr() as isize);
        }
        SendMessageW(sens, CB_SETCURSEL, 0, 0);
        champ("BUTTON", "Convertir", CONVERTIR, 0x10001, 24, 99, 424, 38);
        champ("STATIC", "En attente", RESULTAT, 1, 24, 163, 424, 27);
        ShowWindow(h, 4);
        let mut msg: Message = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
