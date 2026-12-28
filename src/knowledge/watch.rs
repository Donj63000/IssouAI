//! Windows garde les notifications tant que le répertoire est ouvert. Je les
//! consomme au prochain accès sans thread de scrutation permanent.
use std::{
    cell::UnsafeCell,
    fs::{File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::{
    Foundation::ERROR_IO_INCOMPLETE,
    Storage::FileSystem::*,
    System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
};

const WORDS: usize = 16_384;
pub(super) struct Watch {
    dir: File,
    buf: Box<UnsafeCell<[u32; WORDS]>>,
    op: Box<UnsafeCell<OVERLAPPED>>,
    pending: bool,
}

// Les deux allocations confiées à Windows ont une adresse fixe. L'unique
// propriétaire passe sous mutex, aucun accès Rust pendant une lecture en cours.
unsafe impl Send for Watch {}

impl Watch {
    pub fn new(path: &Path) -> io::Result<Self> {
        let dir = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OVERLAPPED,
            )
            .open(path)?;
        let mut w = Self {
            dir,
            buf: Box::new(UnsafeCell::new([0; WORDS])),
            op: Box::default(),
            pending: false,
        };
        w.start()?;
        Ok(w)
    }

    fn start(&mut self) -> io::Result<()> {
        let flags = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SECURITY;
        let ok = unsafe {
            *self.op.get() = OVERLAPPED::default();
            ReadDirectoryChangesW(
                self.dir.as_raw_handle(),
                self.buf.get().cast(),
                (WORDS * 4) as u32,
                1,
                flags,
                std::ptr::null_mut(),
                self.op.get(),
                None,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        self.pending = true;
        Ok(())
    }

    pub fn changes(&mut self) -> io::Result<Vec<String>> {
        let mut len = 0;
        if unsafe { GetOverlappedResult(self.dir.as_raw_handle(), self.op.get(), &mut len, 0) } == 0
        {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_IO_INCOMPLETE as i32) {
                return Ok(vec![]);
            }
            return Err(error);
        }
        self.pending = false;
        let bytes = unsafe {
            std::slice::from_raw_parts(self.buf.get().cast::<u8>(), (len as usize).min(WORDS * 4))
        };
        let result = paths(bytes);
        self.start()?;
        Ok(result)
    }
}

fn paths(mut data: &[u8]) -> Vec<String> {
    // Un tampon saturé ou un nom ambigu impose une réconciliation complète.
    let mut paths = Vec::new();
    while data.len() >= 12 {
        let next = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
        let length = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
        if length % 2 != 0 || length > data.len() - 12 {
            break;
        }
        let chars = data[12..12 + length]
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect::<Vec<_>>();
        let Ok(name) = String::from_utf16(&chars) else {
            break;
        };
        paths.push(name.replace('\\', "/"));
        if next == 0 {
            return paths;
        }
        if next < length + 12 || next > data.len() {
            break;
        }
        data = &data[next..];
    }
    vec![String::new()]
}

impl Drop for Watch {
    fn drop(&mut self) {
        if self.pending {
            let mut n = 0;
            unsafe {
                CancelIoEx(self.dir.as_raw_handle(), self.op.get());
                // Même en cas de course avec la fin d'une opération, attendre
                // sa terminaison avant de libérer les allocations.
                GetOverlappedResult(self.dir.as_raw_handle(), self.op.get(), &mut n, 1);
            }
        }
    }
}
