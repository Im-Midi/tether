use base64::Engine as _;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tether_engine::{
    EngineConfig, EngineSnapshot, FileTransferResult, LivePeerView, NetworkMode,
    TerminalExecResult, TetherEngine, TunStatus,
};
use tokio::sync::RwLock;

#[derive(Clone, Default)]
struct SharedEngine(Arc<RwLock<Option<Arc<TetherEngine>>>>);

impl SharedEngine {
    async fn require(&self) -> Result<Arc<TetherEngine>, String> {
        for _ in 0..40 {
            if let Some(eng) = self.0.read().await.clone() {
                return Ok(eng);
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Err("Tether 核心引擎尚未初始化完成".to_string())
    }
}

#[tauri::command]
async fn tether_get_state(state: State<'_, SharedEngine>) -> Result<EngineSnapshot, String> {
    let eng = state.require().await?;
    Ok(eng.snapshot().await)
}

#[tauri::command]
async fn tether_set_mode(
    mode: NetworkMode,
    state: State<'_, SharedEngine>,
) -> Result<TunStatus, String> {
    let eng = state.require().await?;
    Ok(eng.set_network_mode(mode).await)
}

#[tauri::command]
async fn tether_set_dns(enabled: bool, state: State<'_, SharedEngine>) -> Result<TunStatus, String> {
    let eng = state.require().await?;
    Ok(eng.set_magic_dns(enabled).await)
}

#[tauri::command]
async fn tether_peer_upgrade(peer_id: String, state: State<'_, SharedEngine>) -> Result<f64, String> {
    let eng = state.require().await?;
    eng.upgrade_peer_to_direct(&peer_id).await
}

#[tauri::command]
async fn tether_terminal_exec(
    peer_id: String,
    session_id: String,
    command: String,
    state: State<'_, SharedEngine>,
) -> Result<TerminalExecResult, String> {
    let eng = state.require().await?;
    eng.exec_remote_terminal(&peer_id, &session_id, &command)
        .await
}

#[tauri::command]
async fn tether_screen_start(
    peer_id: String,
    quality: String,
    fps: u8,
    state: State<'_, SharedEngine>,
) -> Result<(), String> {
    let eng = state.require().await?;
    eng.start_remote_screen(&peer_id, &quality, fps).await
}

#[tauri::command]
async fn tether_screen_stop(peer_id: String, state: State<'_, SharedEngine>) -> Result<(), String> {
    let eng = state.require().await?;
    eng.stop_remote_screen(&peer_id).await
}

#[tauri::command]
async fn tether_screen_input(
    peer_id: String,
    kind: String,
    x_norm: f32,
    y_norm: f32,
    button: Option<String>,
    key: Option<String>,
    state: State<'_, SharedEngine>,
) -> Result<(), String> {
    let eng = state.require().await?;
    eng.send_remote_input(&peer_id, kind, x_norm, y_norm, button, key)
        .await
}

#[tauri::command]
async fn tether_files_send(
    peer_id: String,
    file_name: String,
    data_b64: String,
    state: State<'_, SharedEngine>,
) -> Result<FileTransferResult, String> {
    let eng = state.require().await?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&data_b64)
        .map_err(|e| format!("invalid base64: {e}"))?;
    eng.send_encrypted_file(&peer_id, file_name, bytes).await
}

#[tauri::command]
async fn tether_tunnel_toggle(
    peer_id: String,
    service_id: String,
    remote_port: u16,
    local_port: u16,
    state: State<'_, SharedEngine>,
) -> Result<bool, String> {
    let eng = state.require().await?;
    eng.toggle_port_tunnel(&peer_id, &service_id, remote_port, local_port)
        .await
}

#[tauri::command]
async fn tether_assist_connect(
    code: String,
    pin: String,
    state: State<'_, SharedEngine>,
) -> Result<LivePeerView, String> {
    let eng = state.require().await?;
    eng.connect_assist_code(&code, &pin).await
}

#[tauri::command]
async fn tether_set_coord_url(
    coord_url: String,
    state: State<'_, SharedEngine>,
) -> Result<(), String> {
    let eng = state.require().await?;
    eng.set_coord_url(coord_url).await;
    Ok(())
}

fn build_platform_config(data_dir: PathBuf) -> EngineConfig {
    let coord_url = std::env::var("TETHER_COORD_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:9440".to_string());

    #[cfg(target_os = "android")]
    {
        EngineConfig {
            account_email: "lin@tether.id".to_string(),
            group_id: "home".to_string(),
            name: "Android 移动端 · Tether".to_string(),
            hostname: "android-tether".to_string(),
            platform: "linux".to_string(),
            os_label: "Android · Tauri Native App".to_string(),
            summary: "原生安卓端到端加密节点 · 支持移动控屏、远程终端与文件闪传".to_string(),
            tags: vec!["#android".to_string(), "#mobile".to_string(), "#e2ee".to_string()],
            coord_url,
            data_dir,
            p2p_bind: "0.0.0.0:0".to_string(),
            allow_remote_input: false,
            supports_desktop: false,
            supports_terminal: false,
            services: vec![],
            prefer_relay_first: false,
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        EngineConfig {
            account_email: "lin@tether.id".to_string(),
            group_id: "home".to_string(),
            name: "Windows 桌面端 · Tether".to_string(),
            hostname: "win11-desktop".to_string(),
            platform: if cfg!(windows) { "windows" } else { "macos" }.to_string(),
            os_label: if cfg!(windows) {
                "Windows 11 · Native Desktop App".to_string()
            } else {
                "Desktop · Native App".to_string()
            },
            summary: "Windows 原生桌面客户端 · DPAPI 硬件密钥锁定 · 支持被控抓屏与终端".to_string(),
            tags: vec!["#windows".to_string(), "#desktop".to_string(), "#e2ee".to_string()],
            coord_url,
            data_dir,
            p2p_bind: "0.0.0.0:0".to_string(),
            allow_remote_input: true,
            supports_desktop: true,
            supports_terminal: true,
            services: vec![],
            prefer_relay_first: false,
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = SharedEngine::default();
    let setup_shared = shared.clone();

    tauri::Builder::default()
        .manage(shared)
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from(".runtime/native-app"));

            let slot = setup_shared.clone();
            tauri::async_runtime::spawn(async move {
                let cfg = build_platform_config(data_dir);
                match TetherEngine::start(cfg).await {
                    Ok(engine) => {
                        let mut sub = engine.ui_events.subscribe();
                        *slot.0.write().await = Some(engine);
                        let _ = app_handle.emit("tether-event", serde_json::json!({ "event": "state_changed" }));

                        while let Ok(ev) = sub.recv().await {
                            let _ = app_handle.emit("tether-event", &ev);
                        }
                    }
                    Err(e) => {
                        eprintln!("[tether-native] failed to boot engine: {e}");
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            tether_get_state,
            tether_set_mode,
            tether_set_dns,
            tether_peer_upgrade,
            tether_terminal_exec,
            tether_screen_start,
            tether_screen_stop,
            tether_screen_input,
            tether_files_send,
            tether_tunnel_toggle,
            tether_assist_connect,
            tether_set_coord_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tether native client");
}
