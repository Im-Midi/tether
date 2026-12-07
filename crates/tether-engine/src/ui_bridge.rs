use axum::{
    extract::{
        ws::{Message, WebSocket},
        Path, State, WebSocketUpgrade,
    },
    http::{HeaderValue, Method, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;

use crate::engine::TetherEngine;
use crate::tun::NetworkMode;

#[derive(Deserialize)]
struct ModeReq {
    mode: NetworkMode,
}

#[derive(Deserialize)]
struct MagicDnsReq {
    enabled: bool,
}

#[derive(Deserialize)]
struct TerminalExecReq {
    peer_id: String,
    session_id: String,
    command: String,
}

#[derive(Deserialize)]
struct ScreenStartReq {
    peer_id: String,
    #[serde(default = "default_quality")]
    quality: String,
    #[serde(default = "default_fps")]
    fps: u8,
}

fn default_quality() -> String {
    "smooth".to_string()
}

fn default_fps() -> u8 {
    8
}

#[derive(Deserialize)]
struct ScreenStopReq {
    peer_id: String,
}

#[derive(Deserialize)]
struct ScreenInputReq {
    peer_id: String,
    kind: String,
    x_norm: f32,
    y_norm: f32,
    button: Option<String>,
    key: Option<String>,
}

#[derive(Deserialize)]
struct FileSendReq {
    peer_id: String,
    file_name: String,
    data_b64: String,
}

#[derive(Deserialize)]
struct TunnelToggleReq {
    peer_id: String,
    service_id: String,
    remote_port: u16,
    local_port: u16,
}

#[derive(Deserialize)]
struct AssistConnectReq {
    code: String,
    pin: String,
}

#[derive(Deserialize)]
struct CoordSettingsReq {
    coord_url: String,
}

async fn cors_middleware(
    req: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if req.method() == Method::OPTIONS {
        let mut res = StatusCode::NO_CONTENT.into_response();
        res.headers_mut()
            .insert("access-control-allow-origin", HeaderValue::from_static("*"));
        res.headers_mut().insert(
            "access-control-allow-methods",
            HeaderValue::from_static("GET,POST,OPTIONS"),
        );
        res.headers_mut().insert(
            "access-control-allow-headers",
            HeaderValue::from_static("content-type"),
        );
        return res;
    }
    let mut res = next.run(req).await;
    res.headers_mut()
        .insert("access-control-allow-origin", HeaderValue::from_static("*"));
    res
}

async fn api_state(State(eng): State<Arc<TetherEngine>>) -> impl IntoResponse {
    Json(eng.snapshot().await)
}

async fn api_set_mode(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<ModeReq>,
) -> impl IntoResponse {
    Json(eng.set_network_mode(req.mode).await)
}

async fn api_set_dns(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<MagicDnsReq>,
) -> impl IntoResponse {
    Json(eng.set_magic_dns(req.enabled).await)
}

async fn api_peer_ping(
    State(eng): State<Arc<TetherEngine>>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match eng.ping_peer(&peer_id).await {
        Ok(rtt) => Json(serde_json::json!({ "ok": true, "latency_ms": rtt })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_peer_upgrade(
    State(eng): State<Arc<TetherEngine>>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    match eng.upgrade_peer_to_direct(&peer_id).await {
        Ok(rtt) => Json(serde_json::json!({ "ok": true, "latency_ms": rtt })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_terminal_exec(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<TerminalExecReq>,
) -> impl IntoResponse {
    match eng
        .exec_remote_terminal(&req.peer_id, &req.session_id, &req.command)
        .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_screen_start(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<ScreenStartReq>,
) -> impl IntoResponse {
    match eng
        .start_remote_screen(&req.peer_id, &req.quality, req.fps)
        .await
    {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_screen_stop(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<ScreenStopReq>,
) -> impl IntoResponse {
    match eng.stop_remote_screen(&req.peer_id).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_screen_input(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<ScreenInputReq>,
) -> impl IntoResponse {
    match eng
        .send_remote_input(
            &req.peer_id,
            req.kind,
            req.x_norm,
            req.y_norm,
            req.button,
            req.key,
        )
        .await
    {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_files_send(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<FileSendReq>,
) -> impl IntoResponse {
    let data = match base64::engine::general_purpose::STANDARD.decode(&req.data_b64) {
        Ok(d) => d,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("invalid base64: {e}")).into_response(),
    };
    match eng
        .send_encrypted_file(&req.peer_id, req.file_name, data)
        .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_tunnel_toggle(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<TunnelToggleReq>,
) -> impl IntoResponse {
    match eng
        .toggle_port_tunnel(&req.peer_id, &req.service_id, req.remote_port, req.local_port)
        .await
    {
        Ok(active) => Json(serde_json::json!({ "ok": true, "active": active })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, e).into_response(),
    }
}

async fn api_assist_connect(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<AssistConnectReq>,
) -> impl IntoResponse {
    match eng.connect_assist_code(&req.code, &req.pin).await {
        Ok(peer) => Json(peer).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn api_settings_coord(
    State(eng): State<Arc<TetherEngine>>,
    Json(req): Json<CoordSettingsReq>,
) -> impl IntoResponse {
    eng.set_coord_url(req.coord_url).await;
    Json(serde_json::json!({ "ok": true }))
}

async fn ws_events(
    State(eng): State<Arc<TetherEngine>>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ui_ws(eng, socket))
}

async fn handle_ui_ws(eng: Arc<TetherEngine>, socket: WebSocket) {
    let (mut tx, mut rx) = socket.split();
    let mut sub = eng.ui_events.subscribe();

    let writer = tokio::spawn(async move {
        while let Ok(ev) = sub.recv().await {
            if let Ok(json) = serde_json::to_string(&ev) {
                if tx.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
        }
    });

    while let Some(Ok(msg)) = rx.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }
    writer.abort();
}

pub async fn serve_ui_bridge(engine: Arc<TetherEngine>, port: u16) -> Result<(), String> {
    let app = Router::new()
        .route("/api/state", get(api_state))
        .route("/api/mode", post(api_set_mode))
        .route("/api/dns", post(api_set_dns))
        .route("/api/peers/:id/ping", post(api_peer_ping))
        .route("/api/peers/:id/upgrade", post(api_peer_upgrade))
        .route("/api/terminal/exec", post(api_terminal_exec))
        .route("/api/screen/start", post(api_screen_start))
        .route("/api/screen/stop", post(api_screen_stop))
        .route("/api/screen/input", post(api_screen_input))
        .route("/api/files/send", post(api_files_send))
        .route("/api/tunnels/toggle", post(api_tunnel_toggle))
        .route("/api/assist/connect", post(api_assist_connect))
        .route("/api/settings/coord", post(api_settings_coord))
        .route("/ws/events", get(ws_events))
        .layer(axum::middleware::from_fn(cors_middleware))
        .with_state(engine);

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bridge bind {addr} failed: {e}"))?;
    println!("[tether-engine] Local UI bridge listening at http://{addr}");
    axum::serve(listener, app)
        .await
        .map_err(|e| e.to_string())
}
