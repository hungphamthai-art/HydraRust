//! Game Hub's save sync beside the app (Windows): `gamehub-sync watch`, which
//! ends by itself when this app does. It waits until the user has signed in
//! to Google Drive (opening `gamehub-sync.exe` offers that). On Bazzite the
//! Decky plugin runs the same program.

/// Starts it, when the package has it.
pub fn start() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let Some(program) = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("gamehub-sync.exe")))
            .filter(|path| path.is_file())
        else {
            return;
        };
        let started = std::process::Command::new(program)
            .args(["watch", "--parent", &std::process::id().to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        if let Err(error) = started {
            log::error!("Save sync: couldn't start: {error}");
        }
    }
}
