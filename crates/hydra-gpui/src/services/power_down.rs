//! Windows tells every window that it shuts down, and waits for the answer: a
//! hidden one sends the saves that aren't in the cloud yet, and says so on
//! the shutdown screen meanwhile.

/// `is_needed` is asked first; `work` is done before the computer goes off.
/// Both run on a thread of this module.
pub fn watch(is_needed: fn() -> bool, work: fn()) {
    #[cfg(windows)]
    {
        let _ = platform::CALLS.set((is_needed, work));
        let started = std::thread::Builder::new()
            .name("power-down".into())
            .spawn(platform::run);
        if let Err(error) = started {
            log::error!("[Save sync] power: {error}");
        }
    }
    #[cfg(not(windows))]
    let _ = (is_needed, work);
}

#[cfg(windows)]
mod platform {
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Shutdown::{
        ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PBT_APMSUSPEND,
        RegisterClassW, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION, WNDCLASSW, WS_POPUP,
    };

    pub static CALLS: OnceLock<(fn() -> bool, fn())> = OnceLock::new();

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    unsafe extern "system" fn hear(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some((is_needed, work)) = CALLS.get() else {
            // SAFETY: the arguments are the ones this was called with.
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        };
        match message {
            WM_QUERYENDSESSION => {
                if is_needed() {
                    let reason = wide(&crate::app::tr_string("hub_saves.power_down"));
                    // SAFETY: the window is this thread's; the text ends in 0.
                    unsafe { ShutdownBlockReasonCreate(window, reason.as_ptr()) };
                }
                1
            }
            WM_ENDSESSION => {
                if wparam != 0 && is_needed() {
                    work();
                }
                // SAFETY: the window is this thread's.
                unsafe { ShutdownBlockReasonDestroy(window) };
                0
            }
            WM_POWERBROADCAST if wparam == PBT_APMSUSPEND as WPARAM => {
                // two seconds at most: what doesn't make it goes on after
                if is_needed() {
                    let _ = std::thread::Builder::new()
                        .name("before-sleep".into())
                        .spawn(*work);
                    std::thread::sleep(std::time::Duration::from_millis(1_800));
                }
                1
            }
            // SAFETY: the arguments are the ones this was called with.
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    pub fn run() {
        let class = wide("GameHubPowerDown");
        // SAFETY: the class and the window belong to this thread, whose loop
        // runs as long as the app does; the names end in 0.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let made = WNDCLASSW {
                lpfnWndProc: Some(hear),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&made) == 0 {
                return log::warn!("[Save sync] power: no window class");
            }
            // never shown; a window for messages alone isn't told
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if window.is_null() {
                return log::warn!("[Save sync] power: no window");
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    }
}
