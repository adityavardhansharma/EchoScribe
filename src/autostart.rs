//! "Start at login": a systemd user service that runs `echoscribe daemon`.

use std::process::Command;

fn unit_path() -> std::path::PathBuf {
    crate::config::home().join(".config/systemd/user/echoscribe.service")
}

pub fn enabled() -> bool {
    Command::new("systemctl").args(["--user", "is-enabled", "echoscribe.service"]).output().is_ok_and(|o| o.status.success())
}

pub fn set(on: bool) -> Result<(), String> {
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let unit = format!(
            "[Unit]\nDescription=EchoScribe dictation\nPartOf=graphical-session.target\nAfter=graphical-session.target\n\n[Service]\nExecStart={} daemon\nRestart=on-failure\n\n[Install]\nWantedBy=graphical-session.target\n",
            exe.display()
        );
        let p = unit_path();
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, unit).map_err(|e| e.to_string())?;
        let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
        let ok = Command::new("systemctl").args(["--user", "enable", "echoscribe.service"]).status().is_ok_and(|s| s.success());
        if ok { Ok(()) } else { Err("systemctl could not enable the service".into()) }
    } else {
        let _ = Command::new("systemctl").args(["--user", "disable", "echoscribe.service"]).status();
        Ok(())
    }
}
