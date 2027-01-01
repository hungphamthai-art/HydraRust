use super::*;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::*;
use ::windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use ::windows::Win32::Graphics::Gdi::*;
use ::windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use ::windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use ::windows::Win32::NetworkManagement::IpHelper::*;
use ::windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use ::windows::Win32::Security::Cryptography::*;
use ::windows::Win32::Security::*;
use ::windows::Win32::System::Com::*;
use ::windows::Win32::System::Power::SetSuspendState;
use ::windows::Win32::System::RemoteDesktop::*;
use ::windows::Win32::System::Shutdown::*;
use ::windows::Win32::System::SystemInformation::*;
use ::windows::Win32::System::Threading::*;
use ::windows::Win32::UI::Input::KeyboardAndMouse::*;
use ::windows::Win32::UI::Shell::*;
use ::windows::Win32::UI::WindowsAndMessaging::*;
use ::windows::core::{BOOL, GUID, PCWSTR, PWSTR, w};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
fn why(error: ::windows::core::Error) -> String {
    format!("windows {:08x}", error.code().0)
}

// ---- power

fn may_shut_down() -> Result<(), String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).map_err(why)?;
        let mut rights = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        let found = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut rights.Privileges[0].Luid);
        rights.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let done = found.and_then(|()| AdjustTokenPrivileges(token, false, Some(&rights), 0, None, None));
        let _ = CloseHandle(token);
        done.map_err(why)
    }
}

/// Never by force: a program that holds something unsaved keeps the PC on.
pub fn power(what: Power) -> Result<(), String> {
    unsafe {
        match what {
            Power::Lock => LockWorkStation().map_err(why),
            Power::Sleep => {
                may_shut_down()?;
                if SetSuspendState(false, false, false) { Ok(()) } else { Err("windows-refused".into()) }
            }
            Power::Restart | Power::Off => {
                may_shut_down()?;
                let words = wide("Game Hub: thiết bị đã ghép yêu cầu. Bấm Hủy trong Game Hub để dừng.");
                InitiateSystemShutdownExW(
                    PCWSTR::null(),
                    PCWSTR(words.as_ptr()),
                    15,
                    false,
                    what == Power::Restart,
                    SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
                )
                .map_err(why)
            }
        }
    }
}
pub fn cancel_power() -> Result<(), String> {
    may_shut_down()?;
    unsafe { AbortSystemShutdownW(PCWSTR::null()).map_err(why) }
}

/// The lock screen hides everything and takes no keys from us.
pub fn is_locked() -> bool {
    unsafe {
        let mut data = PWSTR::null();
        let mut size = 0;
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut data, &mut size).is_err() || data.is_null() {
            return false;
        }
        let info = &*(data.0 as *const WTSINFOEXW);
        // 0: locked, 1: not; on Windows 7 the other way round, which is not ours
        let locked = info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == 0;
        WTSFreeMemory(data.0 as *mut c_void);
        locked
    }
}

// ---- windows

fn program_of(pid: u32) -> String {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut name = [0u16; 1024];
        let mut size = name.len() as u32;
        let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        if done.is_ok() { text(&name) } else { String::new() }
    }
}

/// Of Windows itself: these are neither shown nor closed.
const SYSTEM: &[&str] = &["explorer.exe", "textinputhost.exe", "applicationframehost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "searchhost.exe", "lockapp.exe", "securityhealthsystray.exe", "consent.exe", "dwm.exe", "csrss.exe", "winlogon.exe"];

/// What the user would see in Alt+Tab.
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(list.0 as *mut Vec<HWND>);
            list.push(window);
        }
        TRUE
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        let front = GetForegroundWindow();
        all.into_iter()
            .filter_map(|one| {
                if !IsWindowVisible(one).as_bool() || GetWindow(one, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                    return None;
                }
                if GetWindowLongPtrW(one, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                    return None;
                }
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(one, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
                if cloaked != 0 {
                    return None;
                }
                let mut title = [0u16; 400];
                if GetWindowTextW(one, &mut title) == 0 {
                    return None;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(one, Some(&mut pid));
                let path = program_of(pid);
                let program = path.rsplit('\\').next().unwrap_or_default().to_string();
                let lower = program.to_lowercase();
                if program.is_empty() || SYSTEM.contains(&lower.as_str()) || pid == GetCurrentProcessId() {
                    return None;
                }
                Some(Window { id: one.0 as usize as u64, title: text(&title), program, front: one == front, pid })
            })
            .take(60)
            .collect()
    }
}
fn known(id: u64) -> Result<HWND, String> {
    // only what was shown: no number from afar reaches another window
    windows().iter().any(|w| w.id == id).then(|| HWND(id as usize as *mut c_void)).ok_or_else(|| "window-gone".into())
}
pub fn focus(id: u64) -> Result<(), String> {
    let window = known(id)?;
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        // Windows lets one in front only for who pressed the last key: one that
        // means nothing. Alt would open the program's menu
        tap(&[VIRTUAL_KEY(0xE8)]);
        if SetForegroundWindow(window).as_bool() { Ok(()) } else { Err("windows-refused".into()) }
    }
}
/// Asks it to close, as its own cross does: it may ask about unsaved work.
pub fn close(id: u64) -> Result<(), String> {
    let window = known(id)?;
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(why) }
}

// ---- sound

fn speaker() -> Result<IAudioEndpointVolume, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(why)?;
        let one = all.GetDefaultAudioEndpoint(eRender, eConsole).map_err(why)?;
        one.Activate(CLSCTX_ALL, None).map_err(why)
    }
}
pub fn volume() -> Result<(u32, bool), String> {
    let one = speaker()?;
    unsafe { Ok(((one.GetMasterVolumeLevelScalar().map_err(why)? * 100.0).round() as u32, one.GetMute().map_err(why)?.as_bool())) }
}
pub fn set_volume(level: Option<u32>, mute: Option<bool>) -> Result<(), String> {
    let one = speaker()?;
    unsafe {
        if let Some(level) = level {
            one.SetMasterVolumeLevelScalar(level.min(100) as f32 / 100.0, &GUID::zeroed()).map_err(why)?;
        }
        if let Some(mute) = mute {
            one.SetMute(mute, &GUID::zeroed()).map_err(why)?;
        }
    }
    Ok(())
}

// ---- screens

fn mode_of(name: &str, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let name = wide(name);
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), which, &mut mode).as_bool().then_some(mode) }
}
fn short(mode: &DEVMODEW) -> Mode {
    Mode { width: mode.dmPelsWidth, height: mode.dmPelsHeight, hz: mode.dmDisplayFrequency }
}
pub fn screens() -> Vec<Screen> {
    let mut out = Vec::new();
    for at in 0..16 {
        let mut one = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), at, &mut one, 0).as_bool() } {
            break;
        }
        if !one.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) {
            continue;
        }
        let name = text(&one.DeviceName);
        if let Some(mode) = mode_of(&name, ENUM_CURRENT_SETTINGS) {
            out.push(Screen { main: one.StateFlags.contains(DISPLAY_DEVICE_PRIMARY_DEVICE), mode: short(&mode), name });
        }
    }
    out
}
pub fn modes(name: &str) -> Vec<Mode> {
    let mut out: Vec<Mode> = (0..2000).map_while(|n| mode_of(name, ENUM_DISPLAY_SETTINGS_MODE(n))).map(|m| short(&m)).collect();
    out.sort_by_key(|m| (m.width, m.height, m.hz));
    out.dedup();
    out
}
/// Until the user signs out: nothing is written to what Windows keeps.
pub fn set_mode(name: &str, mode: Mode) -> Result<(), String> {
    let Some(mut now) = mode_of(name, ENUM_CURRENT_SETTINGS) else {
        return Err("no-screen".into());
    };
    now.dmPelsWidth = mode.width;
    now.dmPelsHeight = mode.height;
    now.dmDisplayFrequency = mode.hz;
    now.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    let name = wide(name);
    unsafe {
        // asked first: a mode the screen can't show is never set
        for flags in [CDS_TEST, CDS_TYPE(0)] {
            let done = ChangeDisplaySettingsExW(PCWSTR(name.as_ptr()), Some(&now), None, flags, None);
            if done != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("screen-refused {}", done.0));
            }
        }
    }
    Ok(())
}

// ---- what the PC does

type Nv = i32;
#[repr(C)]
#[derive(Default)]
struct NvMemory {
    total: u64,
    free: u64,
    used: u64,
}
/// NVIDIA's own library, which comes with its driver.
struct Nvidia {
    library: libloading::Library,
    card: usize,
    name: String,
}
fn nvidia() -> Option<&'static Nvidia> {
    static ONE: OnceLock<Option<Nvidia>> = OnceLock::new();
    ONE.get_or_init(|| unsafe {
        let system = std::env::var_os("SystemRoot")?;
        // from Windows' own folder alone: a file beside the app is not it
        let library = libloading::Library::new(Path::new(&system).join("System32").join("nvml.dll")).ok()?;
        let init: libloading::Symbol<unsafe extern "C" fn() -> Nv> = library.get(b"nvmlInit_v2").ok()?;
        if init() != 0 {
            return None;
        }
        let first: libloading::Symbol<unsafe extern "C" fn(u32, *mut usize) -> Nv> = library.get(b"nvmlDeviceGetHandleByIndex_v2").ok()?;
        let mut card = 0usize;
        if first(0, &mut card) != 0 {
            return None;
        }
        let called: libloading::Symbol<unsafe extern "C" fn(usize, *mut u8, u32) -> Nv> = library.get(b"nvmlDeviceGetName").ok()?;
        let mut name = [0u8; 96];
        called(card, name.as_mut_ptr(), 96);
        let end = name.iter().position(|b| *b == 0).unwrap_or(0);
        let name = String::from_utf8_lossy(&name[..end]).into_owned();
        Some(Nvidia { card, name, library })
    })
    .as_ref()
}
fn cpu() -> Option<u32> {
    static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);
    let now = || unsafe {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        let long = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        // what the kernel took has the idle time in it
        Some((long(idle), long(kernel) + long(user)))
    };
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let before = match *last {
        Some(one) => one,
        None => {
            let one = now()?;
            std::thread::sleep(Duration::from_millis(150));
            one
        }
    };
    let after = now()?;
    *last = Some(after);
    let whole = after.1.checked_sub(before.1).filter(|w| *w > 0)?;
    Some((100 - (after.0.saturating_sub(before.0) * 100 / whole).min(100)) as u32)
}
pub fn stats() -> Stats {
    static KEPT: Mutex<Option<(Instant, Stats)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, one)) = &*kept
        && at.elapsed() < Duration::from_millis(900)
    {
        return one.clone();
    }
    let mut out = Stats { cpu: cpu(), ..Default::default() };
    unsafe {
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut memory).is_ok() {
            out.ram_total = memory.ullTotalPhys;
            out.ram_used = memory.ullTotalPhys - memory.ullAvailPhys;
        }
        if let Some(nv) = nvidia() {
            out.gpu_name = Some(nv.name.clone());
            let number = |name: &[u8], turn: fn(u32) -> u32| -> Option<u32> {
                let ask: libloading::Symbol<unsafe extern "C" fn(usize, *mut u32) -> Nv> = nv.library.get(name).ok()?;
                let mut value = 0;
                (ask(nv.card, &mut value) == 0).then(|| turn(value))
            };
            out.gpu_watts = number(b"nvmlDeviceGetPowerUsage", |mw| mw / 1000);
            if let Ok(ask) = nv.library.get::<unsafe extern "C" fn(usize, *mut [u32; 2]) -> Nv>(b"nvmlDeviceGetUtilizationRates") {
                let mut two = [0u32; 2];
                if ask(nv.card, &mut two) == 0 {
                    out.gpu = Some(two[0]);
                }
            }
            if let Ok(ask) = nv.library.get::<unsafe extern "C" fn(usize, u32, *mut u32) -> Nv>(b"nvmlDeviceGetTemperature") {
                let mut warm = 0;
                if ask(nv.card, 0, &mut warm) == 0 {
                    out.gpu_c = Some(warm);
                }
            }
            if let Ok(ask) = nv.library.get::<unsafe extern "C" fn(usize, *mut NvMemory) -> Nv>(b"nvmlDeviceGetMemoryInfo") {
                let mut memory = NvMemory::default();
                if ask(nv.card, &mut memory) == 0 {
                    (out.vram_used, out.vram_total) = (Some(memory.used), Some(memory.total));
                }
            }
        }
    }
    *kept = Some((Instant::now(), out.clone()));
    out
}

/// The network cards that go out, with what Wake-on-LAN needs.
pub fn cards() -> Vec<Card> {
    let mut size = 32 * 1024u32;
    let mut room = vec![0u64; size as usize / 8];
    let first = room.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
    let mut out = Vec::new();
    unsafe {
        if GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut size) != 0 {
            return out;
        }
        let mut at = first as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(one) = at.as_ref() {
            at = one.Next;
            // 6: a cable, 71: Wi-Fi; both with a way out
            if !matches!(one.IfType, 6 | 71) || one.PhysicalAddressLength != 6 || one.FirstGatewayAddress.is_null() {
                continue;
            }
            let mut addresses = Vec::new();
            let mut place = one.FirstUnicastAddress;
            while let Some(here) = place.as_ref() {
                if let Some(socket) = (here.Address.lpSockaddr as *const SOCKADDR_IN).as_ref() {
                    addresses.push(std::net::Ipv4Addr::from(u32::from_be(socket.sin_addr.S_un.S_addr)).to_string());
                }
                place = here.Next;
            }
            out.push(Card {
                name: one.Description.to_string().unwrap_or_default(),
                mac: one.PhysicalAddress[..6].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"),
                wired: one.IfType == 6,
                addresses,
            });
        }
    }
    out
}
/// The devices Windows lets wake the PC, as its own tool says.
pub fn wakes() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("powercfg.exe")
        .args(["/devicequery", "wake_armed"])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

// ---- keys

fn key(code: VIRTUAL_KEY, unicode: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if unicode != 0 {
        flags |= KEYEVENTF_UNICODE;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, wScan: unicode, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
/// All down, then all up again: none stays pressed.
fn tap(keys: &[VIRTUAL_KEY]) -> bool {
    let all: Vec<INPUT> = keys.iter().map(|k| key(*k, 0, false)).chain(keys.iter().rev().map(|k| key(*k, 0, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) as usize == all.len() }
}
pub fn press(name: &str) -> Result<(), String> {
    let keys: &[VIRTUAL_KEY] = match name {
        "alt-tab" => &[VK_MENU, VK_TAB],
        "windows" => &[VK_LWIN],
        "tasks" => &[VK_CONTROL, VK_SHIFT, VK_ESCAPE],
        "copy" => &[VK_CONTROL, VK_C],
        "paste" => &[VK_CONTROL, VK_V],
        "desktop" => &[VK_LWIN, VK_D],
        "escape" => &[VK_ESCAPE],
        "enter" => &[VK_RETURN],
        "fullscreen" => &[VK_MENU, VK_RETURN],
        _ => return Err("no-such-key".into()),
    };
    if tap(keys) { Ok(()) } else { Err("windows-refused".into()) }
}
/// As letters, not as keys: "Đường dẫn trò chơi" arrives whole.
pub fn write(words: &str) -> Result<(), String> {
    let all: Vec<INPUT> = words.encode_utf16().filter(|c| *c >= 32).flat_map(|c| [key(VIRTUAL_KEY(0), c, false), key(VIRTUAL_KEY(0), c, true)]).collect();
    for part in all.chunks(64) {
        if unsafe { SendInput(part, size_of::<INPUT>() as i32) } as usize != part.len() {
            return Err("windows-refused".into());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}

// ---- a picture of the screen

pub fn shot(to: &Path) -> Result<(), String> {
    unsafe {
        let screen = GetDC(None);
        let (width, height) = (GetDeviceCaps(Some(screen), DESKTOPHORZRES), GetDeviceCaps(Some(screen), DESKTOPVERTRES));
        let memory = CreateCompatibleDC(Some(screen));
        let map = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, map.into());
        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), 0, 0, SRCCOPY);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut dots = vec![0u8; (width * height * 4).max(0) as usize];
        SelectObject(memory, old);
        let rows = GetDIBits(memory, map, 0, height as u32, Some(dots.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.map_err(why)?;
        if rows == 0 {
            return Err("no-picture".into());
        }
        crate::png::write(to, width as u32, height as u32, &dots).map_err(|e| e.to_string())
    }
}

// ---- the rest

/// A page or a `steam:` address, with what Windows opens it with.
pub fn open(what: &str) -> Result<(), String> {
    let what = wide(what);
    let done = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(what.as_ptr()), None, None, SW_SHOWNORMAL) };
    if done.0 as usize > 32 { Ok(()) } else { Err(format!("open {}", done.0 as usize)) }
}

fn sealed(data: &[u8], hide: bool) -> Result<Vec<u8>, String> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        if hide {
            CryptProtectData(&input, w!("Game Hub"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
        .map_err(why)?;
        let kept = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut c_void)));
        Ok(kept)
    }
}
/// With a key only this user of this PC has.
pub fn hide(data: &[u8]) -> Result<Vec<u8>, String> {
    sealed(data, true)
}
pub fn reveal(data: &[u8]) -> Result<Vec<u8>, String> {
    sealed(data, false)
}

fn user(path: &str) -> Option<winreg::RegKey> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(path).ok()
}
pub fn steam_folder() -> Option<PathBuf> {
    let path: String = user(r"Software\Valve\Steam")?.get_value("SteamPath").ok()?;
    Some(PathBuf::from(path)).filter(|p| p.is_dir())
}
/// A rule for this program and this port alone, and only for the home network
/// and Tailscale. Windows asks the user before it is made.
pub fn firewall(port: u16) -> Result<(), String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let words = wide(&format!(
        "/c netsh advfirewall firewall delete rule name=\"Game Hub PC\" & netsh advfirewall firewall add rule name=\"Game Hub PC\" dir=in action=allow protocol=TCP localport={port} remoteip=LocalSubnet,100.64.0.0/10 program=\"{}\" enable=yes",
        own.display()
    ));
    let done = unsafe { ShellExecuteW(None, w!("runas"), w!("cmd.exe"), PCWSTR(words.as_ptr()), None, SW_HIDE) };
    if done.0 as usize > 32 { Ok(()) } else { Err("not-allowed".into()) }
}
pub fn is_alive(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return false;
        };
        let alive = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        let _ = CloseHandle(process);
        alive
    }
}
