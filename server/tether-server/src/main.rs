use axum::{
    extract::{
        ws::{Message, WebSocket},
        Path as AxumPath, Query, State, WebSocketUpgrade,
    },
    http::{HeaderValue, Method, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tether_crypto::{decode_hex_32, decode_hex_64, format_ed25519_fingerprint, verify_signature};
use tether_protocol::{
    AssistLookupResp, PeerEntry, PeerMapResp, RegisterNodeReq, RelayEnvelope, ServerHealthResp,
    PERSONAL_FREE_QUOTA,
};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedNode {
    node_id: String,
    account_email: String,
    group_id: String,
    name: String,
    hostname: String,
    virtual_ip: String,
    magic_dns: String,
    platform: String,
    os_label: String,
    summary: String,
    tags: Vec<String>,
    ed25519_pub: String,
    x25519_pub: String,
    ed25519_fingerprint: String,
    direct_addr: Option<String>,
    supports_desktop: bool,
    supports_terminal: bool,
    assist_code: String,
    services: Vec<tether_protocol::PortServiceDescriptor>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CoordStore {
    next_ip_octet: u32,
    nodes_by_ed_pub: HashMap<String, PersistedNode>,
}

struct ServerState {
    data_file: PathBuf,
    unlimited: bool,
    stun_port: u16,
    store: RwLock<CoordStore>,
    relay_peers: RwLock<HashMap<[u8; 32], mpsc::UnboundedSender<Vec<u8>>>>,
    blind_packets_routed: AtomicU64,
    blind_bytes_routed: AtomicU64,
}

impl ServerState {
    fn load(data_dir: PathBuf, unlimited: bool, stun_port: u16) -> Self {
        let _ = std::fs::create_dir_all(&data_dir);
        let data_file = data_dir.join("coord-state.json");
        let store: CoordStore = std::fs::read_to_string(&data_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| CoordStore {
                next_ip_octet: 2,
                nodes_by_ed_pub: HashMap::new(),
            });
        Self {
            data_file,
            unlimited,
            stun_port,
            store: RwLock::new(store),
            relay_peers: RwLock::new(HashMap::new()),
            blind_packets_routed: AtomicU64::new(0),
            blind_bytes_routed: AtomicU64::new(0),
        }
    }

    async fn persist_locked(&self, store: &CoordStore) {
        if let Ok(json) = serde_json::to_string_pretty(store) {
            let _ = std::fs::write(&self.data_file, json);
        }
    }

    fn alloc_virtual_ip(store: &mut CoordStore) -> String {
        if store.next_ip_octet < 2 {
            store.next_ip_octet = 2;
        }
        let n = store.next_ip_octet;
        store.next_ip_octet += 1;
        let third = (n / 250) % 255;
        let fourth = (n % 250) + 1;
        format!("100.64.{third}.{fourth}")
    }
}

#[derive(Deserialize)]
struct PeerMapQuery {
    account: String,
    #[serde(default)]
    ed25519_pub: Option<String>,
}

#[derive(Deserialize)]
struct RelayWsQuery {
    x25519_pub: String,
    ed25519_pub: String,
    ts: u64,
    sig: String,
}

fn to_peer_entry(n: &PersistedNode, online: bool) -> PeerEntry {
    PeerEntry {
        node_id: n.node_id.clone(),
        account_email: n.account_email.clone(),
        group_id: n.group_id.clone(),
        name: n.name.clone(),
        hostname: n.hostname.clone(),
        virtual_ip: n.virtual_ip.clone(),
        magic_dns: n.magic_dns.clone(),
        platform: n.platform.clone(),
        os_label: n.os_label.clone(),
        summary: n.summary.clone(),
        tags: n.tags.clone(),
        ed25519_pub: n.ed25519_pub.clone(),
        x25519_pub: n.x25519_pub.clone(),
        ed25519_fingerprint: n.ed25519_fingerprint.clone(),
        direct_addr: n.direct_addr.clone(),
        supports_desktop: n.supports_desktop,
        supports_terminal: n.supports_terminal,
        online,
        services: n.services.clone(),
    }
}

async fn handle_register(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<RegisterNodeReq>,
) -> impl IntoResponse {
    let ed_pub = match decode_hex_32(&req.ed25519_pub) {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid ed25519_pub").into_response(),
    };
    if decode_hex_32(&req.x25519_pub).is_err() {
        return (StatusCode::BAD_REQUEST, "invalid x25519_pub").into_response();
    }
    let sig = match decode_hex_64(&req.signature) {
        Ok(s) => s,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid signature").into_response(),
    };

    if verify_signature(&ed_pub, &req.canonical_sign_bytes(), &sig).is_err() {
        return (StatusCode::UNAUTHORIZED, "ed25519 signature verification failed").into_response();
    }

    let mut store = state.store.write().await;
    let is_existing = store.nodes_by_ed_pub.contains_key(&req.ed25519_pub);
    let account_count = store
        .nodes_by_ed_pub
        .values()
        .filter(|n| n.account_email == req.account_email)
        .count() as u32;

    if !is_existing && !state.unlimited && account_count >= PERSONAL_FREE_QUOTA {
        return (
            StatusCode::PAYMENT_REQUIRED,
            format!("Personal free tier limit reached ({PERSONAL_FREE_QUOTA} devices)"),
        )
            .into_response();
    }

    let virtual_ip = store
        .nodes_by_ed_pub
        .get(&req.ed25519_pub)
        .map(|n| n.virtual_ip.clone())
        .unwrap_or_else(|| ServerState::alloc_virtual_ip(&mut store));

    let clean_host: String = req
        .hostname
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect::<String>()
        .to_lowercase();
    let magic_dns = format!(
        "{}.tether.lan",
        if clean_host.is_empty() { "node" } else { &clean_host }
    );
    let node_id = format!("live-{}", &req.ed25519_pub[0..12]);
    let fingerprint = format_ed25519_fingerprint(&ed_pub);
    let normalized_assist: String = req.assist_code.chars().filter(|c| c.is_ascii_digit()).collect();

    let record = PersistedNode {
        node_id,
        account_email: req.account_email.clone(),
        group_id: req.group_id,
        name: req.name,
        hostname: req.hostname,
        virtual_ip: virtual_ip.clone(),
        magic_dns: magic_dns.clone(),
        platform: req.platform,
        os_label: req.os_label,
        summary: req.summary,
        tags: req.tags,
        ed25519_pub: req.ed25519_pub.clone(),
        x25519_pub: req.x25519_pub,
        ed25519_fingerprint: fingerprint,
        direct_addr: req.direct_addr,
        supports_desktop: req.supports_desktop,
        supports_terminal: req.supports_terminal,
        assist_code: normalized_assist,
        services: req.services,
    };
    store.nodes_by_ed_pub.insert(req.ed25519_pub, record);
    state.persist_locked(&store).await;

    let relays = state.relay_peers.read().await;
    let peers: Vec<PeerEntry> = store
        .nodes_by_ed_pub
        .values()
        .filter(|n| n.account_email == req.account_email)
        .map(|n| {
            let online = decode_hex_32(&n.x25519_pub)
                .map(|k| relays.contains_key(&k))
                .unwrap_or(false);
            to_peer_entry(n, online)
        })
        .collect();

    let resp = PeerMapResp {
        assigned_ip: virtual_ip,
        magic_dns,
        quota_used: peers.len() as u32,
        quota_limit: PERSONAL_FREE_QUOTA,
        unlimited: state.unlimited,
        peers,
    };
    Json(resp).into_response()
}

async fn handle_peermap(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<PeerMapQuery>,
) -> impl IntoResponse {
    let store = state.store.read().await;
    let relays = state.relay_peers.read().await;

    let peers: Vec<PeerEntry> = store
        .nodes_by_ed_pub
        .values()
        .filter(|n| n.account_email == q.account)
        .map(|n| {
            let online = decode_hex_32(&n.x25519_pub)
                .map(|k| relays.contains_key(&k))
                .unwrap_or(false);
            to_peer_entry(n, online)
        })
        .collect();

    let (assigned_ip, magic_dns) = q
        .ed25519_pub
        .as_deref()
        .and_then(|k| store.nodes_by_ed_pub.get(k))
        .map(|n| (n.virtual_ip.clone(), n.magic_dns.clone()))
        .unwrap_or_else(|| ("100.64.0.0".to_string(), "unassigned.tether.lan".to_string()));

    Json(PeerMapResp {
        assigned_ip,
        magic_dns,
        quota_used: peers.len() as u32,
        quota_limit: PERSONAL_FREE_QUOTA,
        unlimited: state.unlimited,
        peers,
    })
}

async fn handle_assist_lookup(
    State(state): State<Arc<ServerState>>,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let normalized: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    let store = state.store.read().await;
    let relays = state.relay_peers.read().await;

    let found = store
        .nodes_by_ed_pub
        .values()
        .find(|n| n.assist_code == normalized);

    match found {
        Some(n) => {
            let online = decode_hex_32(&n.x25519_pub)
                .map(|k| relays.contains_key(&k))
                .unwrap_or(false);
            Json(AssistLookupResp {
                assist_code: normalized,
                peer: to_peer_entry(n, online),
            })
            .into_response()
        }
        None => (StatusCode::NOT_FOUND, "assist code not found").into_response(),
    }
}

async fn handle_health(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    let store = state.store.read().await;
    let relays = state.relay_peers.read().await;
    Json(ServerHealthResp {
        status: "ok".to_string(),
        registered_nodes: store.nodes_by_ed_pub.len(),
        online_relay_sessions: relays.len(),
        blind_packets_routed: state.blind_packets_routed.load(Ordering::Relaxed),
        blind_bytes_routed: state.blind_bytes_routed.load(Ordering::Relaxed),
        plaintext_bytes_visible: 0,
        stun_udp_port: state.stun_port,
        personal_free_quota: PERSONAL_FREE_QUOTA,
    })
}

async fn handle_relay_ws(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<RelayWsQuery>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let x_pub = match decode_hex_32(&q.x25519_pub) {
        Ok(k) => k,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid x25519_pub").into_response(),
    };
    let ed_pub = match decode_hex_32(&q.ed25519_pub) {
        Ok(k) => k,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid ed25519_pub").into_response(),
    };
    let sig = match decode_hex_64(&q.sig) {
        Ok(s) => s,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid sig").into_response(),
    };

    let auth_msg = format!("TETHER-RELAY-AUTH|{}|{}", q.x25519_pub, q.ts);
    if verify_signature(&ed_pub, auth_msg.as_bytes(), &sig).is_err() {
        return (StatusCode::UNAUTHORIZED, "relay auth signature invalid").into_response();
    }

    ws.on_upgrade(move |socket| run_blind_relay_socket(state, x_pub, socket))
}

async fn run_blind_relay_socket(
    state: Arc<ServerState>,
    local_x_pub: [u8; 32],
    socket: WebSocket,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();

    state.relay_peers.write().await.insert(local_x_pub, tx);

    let send_task = tokio::spawn(async move {
        while let Some(raw) = rx.recv().await {
            if ws_tx.send(Message::Binary(raw)).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Binary(bytes) => {
                // Zero-knowledge blind routing: ONLY inspect header routing keys, never inspect payload
                if let Some(env) = RelayEnvelope::decode(&bytes) {
                    if env.src_x25519 != local_x_pub {
                        continue;
                    }
                    let peers = state.relay_peers.read().await;
                    if let Some(dst_tx) = peers.get(&env.dst_x25519) {
                        let _ = dst_tx.send(bytes.clone());
                        state.blind_packets_routed.fetch_add(1, Ordering::Relaxed);
                        state
                            .blind_bytes_routed
                            .fetch_add(env.payload.len() as u64, Ordering::Relaxed);
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    state.relay_peers.write().await.remove(&local_x_pub);
    send_task.abort();
}

async fn spawn_stun_reflector(bind_ip: String, stun_port: u16) {
    let addr = format!("{bind_ip}:{stun_port}");
    let Ok(sock) = UdpSocket::bind(&addr).await else {
        eprintln!("[tether-server] STUN UDP bind failed on {addr}");
        return;
    };
    println!("[tether-server] UDP STUN reflector listening on {addr}");
    let mut buf = [0u8; 512];
    loop {
        if let Ok((n, peer)) = sock.recv_from(&mut buf).await {
            if &buf[..n] == b"TETHER_STUN_REQ" {
                let resp = format!("TETHER_STUN_ADDR {peer}");
                let _ = sock.send_to(resp.as_bytes(), peer).await;
            }
        }
    }
}

async fn cors_layer(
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

fn build_router(state: Arc<ServerState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(handle_health))
        .route("/api/v1/register", post(handle_register))
        .route("/api/v1/peermap", get(handle_peermap))
        .route("/api/v1/assist/:code", get(handle_assist_lookup))
        .route("/ws/relay", get(handle_relay_ws))
        .layer(axum::middleware::from_fn(cors_layer))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut bind = "127.0.0.1:9440".to_string();
    let mut stun_port: u16 = 9441;
    let mut data_dir = PathBuf::from(".runtime/server");
    let mut unlimited = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" if i + 1 < args.len() => {
                bind = args[i + 1].clone();
                i += 2;
            }
            "--stun-port" if i + 1 < args.len() => {
                stun_port = args[i + 1].parse().unwrap_or(9441);
                i += 2;
            }
            "--data-dir" if i + 1 < args.len() => {
                data_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--unlimited" => {
                unlimited = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    let bind_ip = bind
        .split(':')
        .next()
        .unwrap_or("127.0.0.1")
        .to_string();

    let state = Arc::new(ServerState::load(data_dir, unlimited, stun_port));
    tokio::spawn(spawn_stun_reflector(bind_ip, stun_port));

    let app = build_router(state);
    let addr: SocketAddr = bind.parse().expect("valid socket addr");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind tether-server");

    println!(
        "[tether-server] Control Plane + Zero-Knowledge Blind Relay ready at http://{addr} (unlimited={unlimited})"
    );
    axum::serve(listener, app).await.expect("serve tether-server");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tether_crypto::NodeIdentity;

    #[test]
    fn deterministic_cgnat_ip_allocation() {
        let mut store = CoordStore {
            next_ip_octet: 2,
            nodes_by_ed_pub: HashMap::new(),
        };
        assert_eq!(ServerState::alloc_virtual_ip(&mut store), "100.64.0.3");
        assert_eq!(ServerState::alloc_virtual_ip(&mut store), "100.64.0.4");
    }

    #[test]
    fn registration_signature_verification_works() {
        let id = NodeIdentity::generate();
        let mut req = RegisterNodeReq {
            account_email: "lin@tether.id".to_string(),
            group_id: "home".to_string(),
            name: "Test NAS".to_string(),
            hostname: "test-nas".to_string(),
            platform: "nas".to_string(),
            os_label: "DSM 7.2".to_string(),
            summary: "Test".to_string(),
            tags: vec!["#nas".to_string()],
            ed25519_pub: id.ed25519_public_hex(),
            x25519_pub: id.x25519_public_hex(),
            direct_addr: Some("127.0.0.1:51900".to_string()),
            supports_desktop: true,
            supports_terminal: true,
            assist_code: "829401552".to_string(),
            services: vec![],
            timestamp_ms: 1700000000000,
            signature: String::new(),
        };
        req.signature = id.sign_hex(&req.canonical_sign_bytes());
        let pub_b = decode_hex_32(&req.ed25519_pub).unwrap();
        let sig_b = decode_hex_64(&req.signature).unwrap();
        assert!(verify_signature(&pub_b, &req.canonical_sign_bytes(), &sig_b).is_ok());
    }
}
