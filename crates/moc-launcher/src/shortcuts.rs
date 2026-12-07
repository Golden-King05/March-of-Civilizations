//! Desktop and Start Menu shortcuts (Windows only).
//!
//! Anyone who got the launcher another way (a portable copy, a self-update, a
//! manual download) can create the same two shortcuts the installer makes. The
//! real Shell folders are asked for rather than guessed, so the result is right
//! even with OneDrive folder redirection, and the shortcuts point at whichever
//! executable is running.

#[cfg(windows)]
pub fn create(desktop: bool) -> Result<String, String> {
    use std::process::Command;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = if desktop { "Desktop" } else { "Programs" };
    let script = format!(
        "$f=[Environment]::GetFolderPath('{folder}'); \
         $s=(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $f 'March of Civilizations.lnk')); \
         $s.TargetPath='{exe}'; $s.WorkingDirectory='{dir}'; $s.Save(); Write-Output $f",
        exe = exe.display().to_string().replace('\'', "''"),
        dir = exe
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
            .replace('\'', "''"),
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[cfg(not(windows))]
pub fn create(_desktop: bool) -> Result<String, String> {
    Err("shortcuts are only made on Windows".to_owned())
}

/// Whether the shortcut buttons are shown.
pub const AVAILABLE: bool = cfg!(windows);
