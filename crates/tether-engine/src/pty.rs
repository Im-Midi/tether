use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::RwLock;

/// Stateful encrypted remote shell executor (runs over E2EE without opening TCP port 22).
pub struct ShellManager {
    sessions: RwLock<HashMap<String, PathBuf>>,
    default_dir: PathBuf,
}

impl ShellManager {
    pub fn new(default_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&default_dir);
        Self {
            sessions: RwLock::new(HashMap::new()),
            default_dir,
        }
    }

    pub async fn exec(&self, session_id: &str, raw_cmd: &str) -> (String, String, String, i32) {
        let cmd = raw_cmd.trim();
        let cwd = {
            let mut map = self.sessions.write().await;
            map.entry(session_id.to_string())
                .or_insert_with(|| self.default_dir.clone())
                .clone()
        };

        if cmd.is_empty() {
            return (String::new(), String::new(), cwd.display().to_string(), 0);
        }

        // Stateful `cd` handling
        if let Some(target_raw) = cmd.strip_prefix("cd ").map(str::trim) {
            let cleaned = target_raw.trim_matches('"').trim_matches('\'');
            let candidate = if PathBuf::from(cleaned).is_absolute() {
                PathBuf::from(cleaned)
            } else {
                cwd.join(cleaned)
            };
            match std::fs::canonicalize(&candidate) {
                Ok(resolved) if resolved.is_dir() => {
                    let clean_str = strip_win_verbatim(&resolved);
                    let clean_path = PathBuf::from(&clean_str);
                    self.sessions
                        .write()
                        .await
                        .insert(session_id.to_string(), clean_path);
                    return (String::new(), String::new(), clean_str, 0);
                }
                _ => {
                    return (
                        String::new(),
                        format!("cd: 找不到目录 '{}'", cleaned),
                        cwd.display().to_string(),
                        1,
                    );
                }
            }
        }

        #[cfg(windows)]
        let mut child = {
            let wrapped = format!(
                "$OutputEncoding = [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {}",
                cmd
            );
            let mut c = Command::new("powershell.exe");
            c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &wrapped])
                .current_dir(&cwd);
            c
        };

        #[cfg(not(windows))]
        let mut child = {
            let mut c = Command::new("sh");
            c.args(["-c", cmd]).current_dir(&cwd);
            c
        };

        match tokio::time::timeout(Duration::from_secs(12), child.output()).await {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout).trim_end().to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim_end().to_string();
                let code = output.status.code().unwrap_or(0);
                (stdout, stderr, cwd.display().to_string(), code)
            }
            Ok(Err(e)) => (
                String::new(),
                format!("shell spawn error: {e}"),
                cwd.display().to_string(),
                127,
            ),
            Err(_) => (
                String::new(),
                "command timed out after 12s".to_string(),
                cwd.display().to_string(),
                124,
            ),
        }
    }
}

fn strip_win_verbatim(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}
