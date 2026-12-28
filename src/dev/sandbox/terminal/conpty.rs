//! Je ne charge les points d'entrée ConPTY que pour une session interactive.
//! Une version de Windows sans ces fonctions peut toujours utiliser les tubes.
use super::*;
use windows_sys::Win32::System::Console::{COORD, HPCON};

#[link(name = "user32")]
unsafe extern "system" {
    fn OemToCharBuffW(bytes: *const u8, output: *mut u16, count: u32) -> i32;
}

// Les applications récentes écrivent de l'UTF-8. Certaines commandes de cmd
// écrivent encore leurs diagnostics en page OEM quand le tube est redirigé.
pub(super) struct Decoder<R> {
    inner: R,
    partial: Vec<u8>,
    output: io::Cursor<Vec<u8>>,
}
impl<R> Decoder<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner,
            partial: Vec::new(),
            output: io::Cursor::new(Vec::new()),
        }
    }
}
impl<R: Read> Read for Decoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let n = self.output.read(buf)?;
            if n > 0 {
                return Ok(n);
            }
            let mut chunk = [0u8; 4096];
            let n = self.inner.read(&mut chunk)?;
            self.partial.extend_from_slice(&chunk[..n]);
            if self.partial.is_empty() {
                return Ok(0);
            }
            let mut input = self.partial.as_slice();
            let mut text = String::new();
            while !input.is_empty() {
                match std::str::from_utf8(input) {
                    Ok(valid) => {
                        text.push_str(valid);
                        input = &[];
                    }
                    Err(error) => {
                        let (valid, tail) = input.split_at(error.valid_up_to());
                        text.push_str(std::str::from_utf8(valid).unwrap());
                        input = tail;
                        if error.error_len().is_none() && n != 0 {
                            break;
                        }
                        let count = error.error_len().unwrap_or(tail.len());
                        let mut wide = vec![0u16; count];
                        // Le nombre d'octets est borné par le tampon. L'API lit la
                        // longueur indiquée et écrit au plus autant d'unités UTF-16.
                        if unsafe { OemToCharBuffW(tail.as_ptr(), wide.as_mut_ptr(), count as u32) }
                            != 0
                        {
                            text.push_str(&String::from_utf16_lossy(&wide))
                        } else {
                            text.push('\u{fffd}')
                        }
                        input = &tail[count..];
                    }
                }
            }
            let consumed = self.partial.len() - input.len();
            self.partial.drain(..consumed);
            self.output = io::Cursor::new(text.into_bytes());
        }
    }
}

#[test]
fn accents_sur_plusieurs_lectures() {
    let first = std::iter::repeat_n(b'x', 4095).collect::<Vec<_>>();
    let mut raw = first.clone();
    raw.extend_from_slice("éclair ✨\n".as_bytes());
    raw.extend_from_slice(b"OLE \x82.\n");
    let mut result = String::new();
    Decoder::new(raw.as_slice())
        .read_to_string(&mut result)
        .unwrap();
    assert!(result[4095..].starts_with("éclair ✨\nOLE "));
    assert!(!result.contains('\u{fffd}'));
}

type Create = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut HPCON) -> i32;
type Close = unsafe extern "system" fn(HPCON);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HMODULE;
    fn GetProcAddress(module: HMODULE, name: *const u8) -> FARPROC;
}

pub(super) struct Console {
    handle: HPCON,
    close: Close,
}

impl Console {
    pub(super) fn open(input: &File, output: &OwnedHandle) -> Result<Self> {
        // kernel32 est déjà dans le processus. Aucun chemin externe ni DLL
        // du projet n'entre en jeu. Les signatures correspondent à ConsoleApi.h.
        unsafe {
            let dll = GetModuleHandleW(wide("kernel32.dll").as_ptr());
            ensure!(!dll.is_null(), "API Windows indisponible.");
            let make = GetProcAddress(dll, c"CreatePseudoConsole".as_ptr().cast())
                .context("ConPTY indisponible sur ce Windows.")?;
            let release = GetProcAddress(dll, c"ClosePseudoConsole".as_ptr().cast())
                .context("Fermeture de ConPTY indisponible.")?;
            let create: Create = std::mem::transmute(make);
            let close: Close = std::mem::transmute(release);
            let mut handle = 0;
            let hr = create(
                COORD { X: 110, Y: 32 },
                input.as_raw_handle(),
                output.as_raw_handle(),
                0,
                &mut handle,
            );
            ensure!(
                hr >= 0 && handle != 0,
                "Création de ConPTY impossible ({hr:#x})."
            );
            Ok(Self { handle, close })
        }
    }

    pub(super) fn attach(&self, attributes: &mut Attributes) -> Result<()> {
        // Contrairement à la liste de handles, Windows attend la valeur HPCON
        // elle-même comme quatrième argument, et non son adresse.
        ok(unsafe {
            UpdateProcThreadAttribute(
                attributes.mem.as_mut_ptr().cast(),
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                self.handle as *const _,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            )
        })
        .context("Association de la pseudo-console impossible")
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        // L'autre thread doit encore vider la sortie au moment de la fermeture.
        unsafe {
            (self.close)(self.handle);
        }
    }
}

#[derive(Default, Clone, Copy)]
enum Sequence {
    #[default]
    Text,
    Esc,
    Control,
    Payload,
    PayloadEnd,
    Charset,
}

// Le panneau est un journal texte. Je ne reproduis ni les titres OSC ni les
// commandes d'écran. L'état survit aux séquences coupées entre deux lectures.
pub(super) struct Text<R> {
    source: R,
    state: Sequence,
}
impl<R> Text<R> {
    pub(super) fn new(source: R) -> Self {
        Self {
            source,
            state: Sequence::Text,
        }
    }
}
impl<R: Read> Read for Text<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use Sequence::*;
        loop {
            let n = self.source.read(buf)?;
            if n == 0 {
                return Ok(0);
            }
            let mut written = 0;
            for i in 0..n {
                let b = buf[i];
                self.state = match (self.state, b) {
                    (Text, 0x1b) => Esc,
                    (Text, b'\r' | b'\n' | b'\t' | 0x20..=0x7e | 0x80..=0xff) => {
                        buf[written] = b;
                        written += 1;
                        Text
                    }
                    (Text, _) => Text,
                    (Esc, b'[') => Control,
                    (Esc, b']' | b'P' | b'X' | b'^' | b'_') => Payload,
                    (Esc, b'(' | b')' | b'*' | b'+') => Charset,
                    (Esc, _) | (Charset, _) | (Control, 0x40..=0x7e) => Text,
                    (Control, _) => Control,
                    (Payload, 0x07) | (PayloadEnd, b'\\') => Text,
                    (Payload, 0x1b) => PayloadEnd,
                    (Payload, _) | (PayloadEnd, _) => Payload,
                };
            }
            if written != 0 {
                return Ok(written);
            }
        }
    }
}

#[test]
fn controle_vt_et_titre_fractionnes() {
    let data =
        "\x1b[?25l\x1b[2J\x1b]0;Titre extérieur\x07Été\x1b[31m 42\x1b[0m\r\n\x1b]8;;url\x1b\\fin";
    let mut filtered = Text::new(data.as_bytes());
    let mut bytes = Vec::new();
    let mut one = [0u8; 1];
    while filtered.read(&mut one).unwrap() != 0 {
        bytes.push(one[0]);
    }
    assert_eq!(String::from_utf8(bytes).unwrap(), "Été 42\r\nfin");
}
