//! Petits services natifs communs. Les handles ont un propriétaire unique.
use anyhow::{Context, Result, ensure};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::System::JobObjects::*;

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn job(memory: Option<usize>, count: Option<u32>) -> Result<OwnedHandle> {
    // Le groupe est privé. Si l'application s'arrête brutalement, Windows ferme les processus associés.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let owner = OwnedHandle::from_raw_handle(raw);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(max) = memory {
            info.JobMemoryLimit = max;
            info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        }
        if let Some(count) = count {
            info.BasicLimitInformation.ActiveProcessLimit = count;
            info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        }
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&info) as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error()).context("Configuration du groupe de processus");
        }
        Ok(owner)
    }
}
pub fn attach(job: &OwnedHandle, process: BorrowedHandle<'_>) -> Result<()> {
    // Les deux handles sont valides pendant l'appel et ne sont pas transférés.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error()).context("Rattachement au groupe de processus");
    }
    Ok(())
}

pub fn free_space(path: &std::path::Path) -> Result<u64> {
    let mut bytes = 0;
    let buf = wide(path);
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            buf.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    ensure!(ok != 0, "Impossible de lire l’espace libre du disque.");
    Ok(bytes)
}
pub fn available_memory() -> Result<u64> {
    use windows_sys::Win32::System::SystemInformation::*;
    let mut data = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    ensure!(
        unsafe { GlobalMemoryStatusEx(&mut data) } != 0,
        "Mémoire disponible inconnue."
    );
    Ok(data.ullAvailPhys)
}

pub fn engine_running() -> bool {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let _owned = OwnedHandle::from_raw_handle(handle);
        let mut proc = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(handle, &mut proc);
        while ok != 0 {
            let end = proc
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(proc.szExeFile.len());
            if String::from_utf16_lossy(&proc.szExeFile[..end])
                .eq_ignore_ascii_case("llama-server.exe")
            {
                return true;
            }
            ok = Process32NextW(handle, &mut proc);
        }
    }
    false
}
pub fn system_memory() -> u64 {
    use windows_sys::Win32::System::SystemInformation::*;
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        0
    } else {
        m.ullTotalPhys
    }
}
pub fn max_threads() -> u32 {
    std::thread::available_parallelism().map_or(6, |n| n.get().min(64) as u32)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ProcessSample {
    pub created: u64,
    pub ticks: u64,
    pub resident: Option<usize>,
    pub peak: Option<usize>,
}

pub(crate) fn process_sample(pid: u32) -> Option<ProcessSample> {
    use windows_sys::Win32::{
        Foundation::{FILETIME, STILL_ACTIVE},
        System::{ProcessStatus::*, Threading::*},
    };
    fn ticks(t: FILETIME) -> u64 {
        u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
    }
    // Un PID peut être recyclé. Je vérifie aussi la date de création entre
    // deux mesures et je ne demande jamais le droit de terminer un processus.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if handle.is_null() {
            return None;
        }
        let _owned = OwnedHandle::from_raw_handle(handle);
        let (mut birth, mut end, mut kernel, mut user) = Default::default();
        let mut code = 0;
        if GetProcessTimes(handle, &mut birth, &mut end, &mut kernel, &mut user) == 0
            || GetExitCodeProcess(handle, &mut code) == 0
            || code != STILL_ACTIVE as u32
        {
            return None;
        }
        let mut data = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of_val(&data) as u32;
        data.cb = size;
        let memory = K32GetProcessMemoryInfo(handle, &mut data, size) != 0;
        Some(ProcessSample {
            created: ticks(birth),
            ticks: ticks(kernel).saturating_add(ticks(user)),
            resident: memory.then_some(data.WorkingSetSize),
            peak: memory.then_some(data.PeakWorkingSetSize),
        })
    }
}

// Je ne rattache un nom Vulkan à une carte DXGI que s’il désigne une seule
// carte. Le numéro de l’adaptateur DXGI n’est pas le numéro Vulkan.
fn gpu_instance(pid: u32, name: &str) -> Option<String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
    let mut matched = None;
    for i in 0..32 {
        let Ok(device) = (unsafe { factory.EnumAdapters1(i) }) else {
            break;
        };
        let adapter = unsafe { device.GetDesc1().ok()? };
        let n = adapter.Description.iter().position(|&n| n == 0)?;
        let description = String::from_utf16_lossy(&adapter.Description[..n]);
        if description.trim().eq_ignore_ascii_case(name.trim()) {
            if matched.is_some() {
                return None;
            }
            let luid = adapter.AdapterLuid;
            matched = Some(format!(
                "pid_{pid}_luid_0x{:08x}_0x{:08x}_phys_",
                luid.HighPart as u32, luid.LowPart
            ));
        }
    }
    matched
}

use windows_sys::Win32::System::Performance::*;

// La requête PDH est interrogée à la demande. Elle ne crée ni minuteur ni
// processus externe. Les compteurs enfants appartiennent à cette requête.
pub(crate) struct GpuCounters {
    query: PDH_HQUERY,
    memory: PDH_HCOUNTER,
    usage: PDH_HCOUNTER,
    instance: String,
    primed: bool,
}

// Les handles PDH ne sont pas liés au thread qui les ouvre. L’unique requête
// est déplacée sous mutex et chaque lecture requiert un emprunt exclusif.
unsafe impl Send for GpuCounters {}

impl Drop for GpuCounters {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

impl GpuCounters {
    pub fn open(pid: u32, name: &str) -> Option<Self> {
        let instance = gpu_instance(pid, name)?;
        let mut query = std::ptr::null_mut();
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let counter = |path: &str| {
            let mut handle = std::ptr::null_mut();
            if unsafe { PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut handle) } == 0 {
                handle
            } else {
                std::ptr::null_mut()
            }
        };
        Some(Self {
            query,
            memory: counter(r"\GPU Process Memory(*)\Dedicated Usage"),
            usage: counter(r"\GPU Engine(*)\Utilization Percentage"),
            instance,
            primed: false,
        })
    }

    fn read(&self, counter: PDH_HCOUNTER) -> Option<f64> {
        if counter.is_null() {
            return None;
        }
        let (mut bytes, mut count) = (0, 0);
        unsafe {
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                std::ptr::null_mut(),
            ) != PDH_MORE_DATA
                || !(1..=4_194_304).contains(&bytes)
            {
                return None;
            }
            // Les chaînes UTF-16 partagent le tampon aligné des résultats.
            type Item = PDH_FMT_COUNTERVALUE_ITEM_W;
            let mut data =
                vec![Item::default(); (bytes as usize).div_ceil(std::mem::size_of::<Item>())];
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                data.as_mut_ptr(),
            ) != 0
            {
                return None;
            }
            let start = data.as_ptr() as usize;
            let end = start + std::mem::size_of_val(&data[..]);
            let mut measured: Option<f64> = None;
            for item in data.get(..count as usize)? {
                let address = item.szName as usize;
                if !(start..end).contains(&address) || !item.szName.is_aligned() {
                    continue;
                }
                let chars = std::slice::from_raw_parts(item.szName, ((end - address) / 2).min(512));
                let Some(n) = chars.iter().position(|&ch| ch == 0) else {
                    continue;
                };
                let name = String::from_utf16_lossy(&chars[..n]).to_ascii_lowercase();
                if !name.starts_with(&self.instance) {
                    continue;
                }
                if !matches!(
                    item.FmtValue.CStatus,
                    PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                ) {
                    return None;
                }
                let value = item.FmtValue.Anonymous.doubleValue;
                if !value.is_finite() || value < 0.0 {
                    return None;
                }
                // J’affiche l’unité GPU la plus chargée sans cumuler les
                // moteurs 3D, copie et calcul qui peuvent travailler ensemble.
                measured = Some(measured.map_or(value, |previous| previous.max(value)));
            }
            measured
        }
    }

    pub fn collect(&mut self) -> (Option<f64>, Option<u64>) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            self.primed = false;
            return (None, None);
        }
        let load = self.primed.then(|| self.read(self.usage)).flatten();
        self.primed = true;
        (
            load.filter(|&n| n <= 100.0),
            self.read(self.memory).map(|n| n as u64),
        )
    }
}

pub fn graphics() -> Option<(String, u64)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
    (0..16)
        .map_while(|i| unsafe { factory.EnumAdapters1(i).ok() })
        .filter_map(|adapter| unsafe { adapter.GetDesc1().ok() })
        .filter(|a| a.Flags & 2 == 0)
        .max_by_key(|a| a.DedicatedVideoMemory)
        .map(|a| {
            let end = a
                .Description
                .iter()
                .position(|&n| n == 0)
                .unwrap_or(a.Description.len());
            (
                String::from_utf16_lossy(&a.Description[..end]),
                a.DedicatedVideoMemory as u64,
            )
        })
}
pub fn secret() -> String {
    use rand::RngCore;
    let mut key = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut key);
    key.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn id() -> String {
    secret()[..24].to_string()
}
