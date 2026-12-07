use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tether_crypto::{
    accept_handshake_init, blake3_full_hex, blake3_short_label, create_handshake_init,
    decode_hex_32, finalize_handshake, generate_assist_code_and_pin, CipherSession,
    HandshakeInitMsg, HandshakeRespMsg, NodeIdentity, PendingHandshake,
};
use tether_protocol::{
    AssistLookupResp, DirectWirePacket, InnerFrame, PeerEntry, PeerMapResp, PortServiceDescriptor,
    RegisterNodeReq, RelayEnvelope, RelayPayloadKind, PERSONAL_FREE_QUOTA,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, oneshot, Mutex, RwLock};
use tokio_tungstenite::tungstenite::Message as WsMsg;

use crate::pty::ShellManager;
use crate::screen::{capture_desktop_jpeg, inject_remote_input};
use crate::tun::{build_tun_status, NetworkMode, TunStatus};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub account_email: String,
    pub group_id: String,
    pub name: String,
    pub hostname: String,
    pub platform: String,
    pub os_label: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub coord_url: String,
    pub data_dir: PathBuf,
    pub p2p_bind: String,
    pub allow_remote_input: bool,
    pub supports_desktop: bool,
    pub supports_terminal: bool,
    pub services: Vec<PortServiceDescriptor>,
    pub prefer_relay_first: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivePeerView {
    pub id: String,
    pub group_id: String,
    pub name: String,
    pub hostname: String,
    pub virtual_ip: String,
    pub magic_dns: String,
    pub platform: String,
    pub os_label: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub path: String,
    pub latency_ms: Option<f64>,
    pub supports_desktop: bool,
    pub supports_terminal: bool,
    pub nat_type: String,
    pub endpoint: String,
    pub peer_pub_key: String,
    pub cipher: String,
    pub is_live: bool,
    pub services: Vec<LiveServiceView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveServiceView {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub remote_port: u16,
    pub local_port: u16,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferRecord {
    pub id: String,
    pub file_name: String,
    pub size_label: String,
    pub target_device_id: String,
    pub target_device_name: String,
    pub progress: u8,
    pub speed_label: String,
    pub blake3_hash: String,
    pub saved_path: Option<String>,
    pub status: String,
    pub via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSnapshot {
    pub local_node_id: String,
    pub local_name: String,
    pub local_hostname: String,
    pub local_virtual_ip: String,
    pub local_magic_dns: String,
    pub account_email: String,
    pub public_key_fingerprint: String,
    pub private_key_storage: String,
    pub coord_server_url: String,
    pub coord_connected: bool,
    pub quota_used: u32,
    pub quota_limit: u32,
    pub unlimited: bool,
    pub assist_code: String,
    pub assist_pin: String,
    pub tun: TunStatus,
    pub peers: Vec<LivePeerView>,
    pub transfers: Vec<FileTransferRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalExecResult {
    pub stdout: String,
    pub stderr: String,
    pub cwd: String,
    pub exit_code: i32,
    pub via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferResult {
    pub transfer_id: String,
    pub verified: bool,
    pub actual_blake3: String,
    pub short_blake3: String,
    pub saved_path: String,
    pub speed_label: String,
    pub via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum UiEvent {
    ScreenFrame {
        peer_id: String,
        seq: u64,
        width: u32,
        height: u32,
        jpeg_b64: String,
        ts_ms: u64,
        via: String,
    },
    StateChanged,
    TransferUpdated {
        transfer: FileTransferRecord,
    },
}

struct ActivePeerLink {
    peer_x_pub: [u8; 32],
    cipher: Arc<CipherSession>,
    path_kind: RwLock<String>,
    endpoint: RwLock<String>,
    latency_ms: RwLock<Option<f64>>,
    direct_tx: RwLock<Option<mpsc::UnboundedSender<Vec<u8>>>>,
}

struct IncomingFileBuf {
    file_name: String,
    expected_blake3: String,
    bytes: Vec<u8>,
}

struct ActiveLocalTunnel {
    handle: tokio::task::JoinHandle<()>,
}

pub struct TetherEngine {
    pub config: RwLock<EngineConfig>,
    pub identity: Arc<NodeIdentity>,
    pub assist_code: String,
    pub assist_pin: String,
    pub actual_direct_addr: RwLock<String>,
    shell: Arc<ShellManager>,
    http_client: reqwest::Client,
    coord_connected: AtomicBool,
    assigned_ip: RwLock<String>,
    magic_dns: RwLock<String>,
    quota_used: AtomicU32,
    quota_limit: AtomicU32,
    unlimited: AtomicBool,
    network_mode: RwLock<NetworkMode>,
    magic_dns_enabled: AtomicBool,
    known_peers: RwLock<HashMap<String, PeerEntry>>,
    peers_by_x_pub: RwLock<HashMap<[u8; 32], PeerEntry>>,
    links: RwLock<HashMap<[u8; 32], Arc<ActivePeerLink>>>,
    pending_hs: Mutex<HashMap<[u8; 32], (PendingHandshake, oneshot::Sender<Result<Arc<ActivePeerLink>, String>>)>>,
    relay_tx: RwLock<Option<mpsc::UnboundedSender<Vec<u8>>>>,
    pending_term: Mutex<HashMap<String, oneshot::Sender<TerminalExecResult>>>,
    pending_file: Mutex<HashMap<String, oneshot::Sender<FileTransferResult>>>,
    incoming_files: Mutex<HashMap<String, IncomingFileBuf>>,
    screen_stops: Mutex<HashMap<[u8; 32], Arc<AtomicBool>>>,
    tunnel_streams: Mutex<HashMap<String, mpsc::UnboundedSender<Vec<u8>>>>,
    pending_tunnel_open: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    local_tunnels: Mutex<HashMap<String, ActiveLocalTunnel>>,
    transfers: RwLock<Vec<FileTransferRecord>>,
    pub ui_events: broadcast::Sender<UiEvent>,
    seq_counter: AtomicU64,
}

impl TetherEngine {
    pub async fn start(config: EngineConfig) -> Result<Arc<Self>, String> {
        #[cfg(not(windows))]
        {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }

        std::fs::create_dir_all(&config.data_dir).map_err(|e| e.to_string())?;
        let vault_path = config.data_dir.join("vault.dpapi");
        let identity = Arc::new(
            NodeIdentity::load_or_create(&vault_path).map_err(|e| format!("vault init: {e}"))?,
        );
        let (assist_code, assist_pin) = generate_assist_code_and_pin();

        // Bind direct P2P TCP listener first to learn concrete ephemeral/configured port
        let listener = TcpListener::bind(&config.p2p_bind)
            .await
            .map_err(|e| format!("p2p bind {} failed: {e}", config.p2p_bind))?;
        let local_addr = listener.local_addr().map_err(|e| e.to_string())?;
        let adv_ip = if config.p2p_bind.starts_with("0.0.0.0:") {
            detect_lan_ipv4().unwrap_or_else(|| "127.0.0.1".to_string())
        } else {
            local_addr.ip().to_string()
        };
        let advertise_addr = format!("{adv_ip}:{}", local_addr.port());

        let shell_dir = std::env::current_dir().unwrap_or_else(|_| config.data_dir.clone());
        let (ui_tx, _) = broadcast::channel(64);

        let engine = Arc::new(Self {
            config: RwLock::new(config.clone()),
            identity,
            assist_code,
            assist_pin,
            actual_direct_addr: RwLock::new(advertise_addr),
            shell: Arc::new(ShellManager::new(shell_dir)),
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .map_err(|e| e.to_string())?,
            coord_connected: AtomicBool::new(false),
            assigned_ip: RwLock::new("100.64.0.9".to_string()),
            magic_dns: RwLock::new(format!("{}.tether.lan", config.hostname)),
            quota_used: AtomicU32::new(1),
            quota_limit: AtomicU32::new(PERSONAL_FREE_QUOTA),
            unlimited: AtomicBool::new(false),
            network_mode: RwLock::new(NetworkMode::DriverlessTunnel),
            magic_dns_enabled: AtomicBool::new(true),
            known_peers: RwLock::new(HashMap::new()),
            peers_by_x_pub: RwLock::new(HashMap::new()),
            links: RwLock::new(HashMap::new()),
            pending_hs: Mutex::new(HashMap::new()),
            relay_tx: RwLock::new(None),
            pending_term: Mutex::new(HashMap::new()),
            pending_file: Mutex::new(HashMap::new()),
            incoming_files: Mutex::new(HashMap::new()),
            screen_stops: Mutex::new(HashMap::new()),
            tunnel_streams: Mutex::new(HashMap::new()),
            pending_tunnel_open: Mutex::new(HashMap::new()),
            local_tunnels: Mutex::new(HashMap::new()),
            transfers: RwLock::new(Vec::new()),
            ui_events: ui_tx,
            seq_counter: AtomicU64::new(1),
        });

        // 1. Spawn Direct P2P TCP accept loop
        {
            let eng = engine.clone();
            tokio::spawn(async move {
                loop {
                    if let Ok((stream, addr)) = listener.accept().await {
                        let e2 = eng.clone();
                        tokio::spawn(async move {
                            e2.handle_incoming_direct_tcp(stream, addr.to_string()).await;
                        });
                    }
                }
            });
        }

        // 2. Spawn Control Plane registration + PeerMap sync loop
        {
            let eng = engine.clone();
            tokio::spawn(async move {
                eng.coord_sync_loop().await;
            });
        }

        // 3. Spawn Zero-Knowledge Blind Relay WebSocket loop
        {
            let eng = engine.clone();
            tokio::spawn(async move {
                eng.relay_ws_loop().await;
            });
        }

        // 4. Spawn periodic live E2EE ping loop so real RTT stays fresh
        {
            let eng = engine.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(6)).await;
                    let peer_ids: Vec<String> = eng
                        .known_peers
                        .read()
                        .await
                        .values()
                        .filter(|p| p.online)
                        .map(|p| p.node_id.clone())
                        .collect();
                    for pid in peer_ids {
                        let _ = eng.ping_peer(&pid).await;
                    }
                }
            });
        }

        Ok(engine)
    }

    pub fn local_node_id(&self) -> String {
        format!("live-{}", &self.identity.ed25519_public_hex()[0..12])
    }

    async fn coord_sync_loop(self: Arc<Self>) {
        loop {
            if let Ok(resp) = self.register_with_coord().await {
                self.coord_connected.store(true, Ordering::Relaxed);
                *self.assigned_ip.write().await = resp.assigned_ip;
                *self.magic_dns.write().await = resp.magic_dns;
                self.quota_used.store(resp.quota_used, Ordering::Relaxed);
                self.quota_limit.store(resp.quota_limit, Ordering::Relaxed);
                self.unlimited.store(resp.unlimited, Ordering::Relaxed);

                let local_ed = self.identity.ed25519_public_hex();
                let mut map_id = HashMap::new();
                let mut map_x = HashMap::new();
                for p in resp.peers {
                    if p.ed25519_pub == local_ed {
                        continue;
                    }
                    if let Ok(xk) = decode_hex_32(&p.x25519_pub) {
                        map_x.insert(xk, p.clone());
                    }
                    map_id.insert(p.node_id.clone(), p);
                }
                *self.known_peers.write().await = map_id;
                *self.peers_by_x_pub.write().await = map_x;
                let _ = self.ui_events.send(UiEvent::StateChanged);
            } else {
                self.coord_connected.store(false, Ordering::Relaxed);
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    async fn register_with_coord(&self) -> Result<PeerMapResp, String> {
        let cfg = self.config.read().await.clone();
        let direct_addr = self.actual_direct_addr.read().await.clone();
        let mut req = RegisterNodeReq {
            account_email: cfg.account_email,
            group_id: cfg.group_id,
            name: cfg.name,
            hostname: cfg.hostname,
            platform: cfg.platform,
            os_label: cfg.os_label,
            summary: cfg.summary,
            tags: cfg.tags,
            ed25519_pub: self.identity.ed25519_public_hex(),
            x25519_pub: self.identity.x25519_public_hex(),
            direct_addr: Some(direct_addr),
            supports_desktop: cfg.supports_desktop,
            supports_terminal: cfg.supports_terminal,
            assist_code: self.assist_code.clone(),
            services: cfg.services,
            timestamp_ms: now_ms(),
            signature: String::new(),
        };
        req.signature = self.identity.sign_hex(&req.canonical_sign_bytes());

        let url = format!("{}/api/v1/register", cfg.coord_url.trim_end_matches('/'));
        let resp = self
            .http_client
            .post(&url)
            .json(&req)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("coord register HTTP {}", resp.status()));
        }
        resp.json::<PeerMapResp>().await.map_err(|e| e.to_string())
    }

    async fn relay_ws_loop(self: Arc<Self>) {
        loop {
            let coord_url = self.config.read().await.coord_url.clone();
            let ws_base = coord_url
                .trim_end_matches('/')
                .replacen("https://", "wss://", 1)
                .replacen("http://", "ws://", 1);
            let ts = now_ms();
            let x_hex = self.identity.x25519_public_hex();
            let ed_hex = self.identity.ed25519_public_hex();
            let auth_msg = format!("TETHER-RELAY-AUTH|{x_hex}|{ts}");
            let sig = self.identity.sign_hex(auth_msg.as_bytes());
            let ws_url = format!("{ws_base}/ws/relay?x25519_pub={x_hex}&ed25519_pub={ed_hex}&ts={ts}&sig={sig}");

            if let Ok((ws_stream, _)) = tokio_tungstenite::connect_async(&ws_url).await {
                let (mut ws_tx, mut ws_rx) = ws_stream.split();
                let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
                *self.relay_tx.write().await = Some(tx);

                let writer = tokio::spawn(async move {
                    while let Some(raw) = rx.recv().await {
                        if ws_tx.send(WsMsg::Binary(raw)).await.is_err() {
                            break;
                        }
                    }
                });

                while let Some(Ok(msg)) = ws_rx.next().await {
                    if let WsMsg::Binary(raw) = msg {
                        if let Some(env) = RelayEnvelope::decode(&raw) {
                            self.clone().handle_relay_envelope(env).await;
                        }
                    }
                }
                writer.abort();
                *self.relay_tx.write().await = None;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn handle_relay_envelope(self: Arc<Self>, env: RelayEnvelope) {
        match env.kind {
            RelayPayloadKind::HandshakeInit => {
                if let Ok(init) = serde_json::from_slice::<HandshakeInitMsg>(&env.payload) {
                    let expected_psk = if init.assist_code.is_some() {
                        Some(self.assist_pin.as_str())
                    } else {
                        None
                    };
                    if let Ok((resp, cipher)) =
                        accept_handshake_init(&self.identity, &init, expected_psk)
                    {
                        let link = Arc::new(ActivePeerLink {
                            peer_x_pub: env.src_x25519,
                            cipher: Arc::new(cipher),
                            path_kind: RwLock::new("derp_relay".to_string()),
                            endpoint: RwLock::new("Blind Relay TLS/WS (0B 可见)".to_string()),
                            latency_ms: RwLock::new(None),
                            direct_tx: RwLock::new(None),
                        });
                        self.links.write().await.insert(env.src_x25519, link);
                        if let Ok(resp_bytes) = serde_json::to_vec(&resp) {
                            let reply = RelayEnvelope {
                                kind: RelayPayloadKind::HandshakeResp,
                                src_x25519: self.identity.x25519_public_bytes(),
                                dst_x25519: env.src_x25519,
                                payload: resp_bytes,
                            };
                            if let Some(rtx) = self.relay_tx.read().await.as_ref() {
                                let _ = rtx.send(reply.encode());
                            }
                        }
                    }
                }
            }
            RelayPayloadKind::HandshakeResp => {
                if let Ok(resp) = serde_json::from_slice::<HandshakeRespMsg>(&env.payload) {
                    let entry = self.pending_hs.lock().await.remove(&env.src_x25519);
                    if let Some((pending, waiter)) = entry {
                        match finalize_handshake(&self.identity, pending, &resp) {
                            Ok(cipher) => {
                                let link = Arc::new(ActivePeerLink {
                                    peer_x_pub: env.src_x25519,
                                    cipher: Arc::new(cipher),
                                    path_kind: RwLock::new("derp_relay".to_string()),
                                    endpoint: RwLock::new("Blind Relay TLS/WS (0B 可见)".to_string()),
                                    latency_ms: RwLock::new(None),
                                    direct_tx: RwLock::new(None),
                                });
                                self.links.write().await.insert(env.src_x25519, link.clone());
                                let _ = waiter.send(Ok(link));
                            }
                            Err(e) => {
                                let _ = waiter.send(Err(e.to_string()));
                            }
                        }
                    }
                }
            }
            RelayPayloadKind::EncryptedFrame => {
                let link = self.links.read().await.get(&env.src_x25519).cloned();
                if let Some(link) = link {
                    if let Ok(plain) = link.cipher.open(&env.payload) {
                        if let Ok(frame) = serde_json::from_slice::<InnerFrame>(&plain) {
                            self.route_frame_ordered(link, frame).await;
                        }
                    }
                }
            }
        }
    }

    async fn handle_incoming_direct_tcp(self: Arc<Self>, mut stream: TcpStream, remote_addr: String) {
        let Ok(first_bytes) = read_len_prefixed(&mut stream).await else {
            return;
        };
        let Ok(DirectWirePacket::HandshakeInit(init)) = serde_json::from_slice(&first_bytes) else {
            return;
        };
        let Ok(src_x) = decode_hex_32(&init.init_x25519_pub) else {
            return;
        };
        let expected_psk = if init.assist_code.is_some() {
            Some(self.assist_pin.as_str())
        } else {
            None
        };
        let Ok((resp, cipher)) = accept_handshake_init(&self.identity, &init, expected_psk) else {
            return;
        };

        let Ok(resp_pkt) = serde_json::to_vec(&DirectWirePacket::HandshakeResp(resp)) else {
            return;
        };
        if write_len_prefixed(&mut stream, &resp_pkt).await.is_err() {
            return;
        }

        let (mut rd, mut wr) = stream.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            while let Some(pkt) = rx.recv().await {
                if write_len_prefixed(&mut wr, &pkt).await.is_err() {
                    break;
                }
            }
        });

        let link = Arc::new(ActivePeerLink {
            peer_x_pub: src_x,
            cipher: Arc::new(cipher),
            path_kind: RwLock::new("p2p_direct".to_string()),
            endpoint: RwLock::new(format!("{remote_addr} (P2P Direct E2EE)")),
            latency_ms: RwLock::new(Some(0.8)),
            direct_tx: RwLock::new(Some(tx)),
        });
        self.links.write().await.insert(src_x, link.clone());

        while let Ok(raw) = read_len_prefixed(&mut rd).await {
            if let Ok(DirectWirePacket::Cipher { data_b64 }) = serde_json::from_slice(&raw) {
                if let Ok(ct) = base64::engine::general_purpose::STANDARD.decode(data_b64) {
                    if let Ok(plain) = link.cipher.open(&ct) {
                        if let Ok(frame) = serde_json::from_slice::<InnerFrame>(&plain) {
                            self.route_frame_ordered(link.clone(), frame).await;
                        }
                    }
                }
            }
        }
    }

    async fn connect_direct_to_peer(
        self: &Arc<Self>,
        peer: &PeerEntry,
        assist_code: Option<String>,
        assist_psk: Option<String>,
    ) -> Result<Arc<ActivePeerLink>, String> {
        let addr = peer
            .direct_addr
            .as_deref()
            .ok_or_else(|| "peer has no direct_addr".to_string())?;
        let peer_ed = decode_hex_32(&peer.ed25519_pub).map_err(|e| e.to_string())?;
        let peer_x = decode_hex_32(&peer.x25519_pub).map_err(|e| e.to_string())?;

        let t0 = Instant::now();
        let mut stream = tokio::time::timeout(Duration::from_millis(600), TcpStream::connect(addr))
            .await
            .map_err(|_| "direct TCP connect timeout".to_string())?
            .map_err(|e| e.to_string())?;

        let (init_msg, pending) =
            create_handshake_init(&self.identity, peer_ed, peer_x, assist_code, assist_psk);
        let init_pkt =
            serde_json::to_vec(&DirectWirePacket::HandshakeInit(init_msg)).map_err(|e| e.to_string())?;
        write_len_prefixed(&mut stream, &init_pkt)
            .await
            .map_err(|e| e.to_string())?;

        let resp_bytes = tokio::time::timeout(Duration::from_secs(2), read_len_prefixed(&mut stream))
            .await
            .map_err(|_| "direct handshake timeout".to_string())?
            .map_err(|e| e.to_string())?;
        let DirectWirePacket::HandshakeResp(resp) =
            serde_json::from_slice(&resp_bytes).map_err(|e| e.to_string())?
        else {
            return Err("unexpected direct handshake response".to_string());
        };
        let cipher =
            finalize_handshake(&self.identity, pending, &resp).map_err(|e| e.to_string())?;
        let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;

        let (mut rd, mut wr) = stream.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            while let Some(pkt) = rx.recv().await {
                if write_len_prefixed(&mut wr, &pkt).await.is_err() {
                    break;
                }
            }
        });

        let link = Arc::new(ActivePeerLink {
            peer_x_pub: peer_x,
            cipher: Arc::new(cipher),
            path_kind: RwLock::new("p2p_direct".to_string()),
            endpoint: RwLock::new(format!("{addr} (P2P Direct E2EE)")),
            latency_ms: RwLock::new(Some(rtt.max(0.4))),
            direct_tx: RwLock::new(Some(tx)),
        });
        self.links.write().await.insert(peer_x, link.clone());

        let eng = self.clone();
        let l_read = link.clone();
        tokio::spawn(async move {
            while let Ok(raw) = read_len_prefixed(&mut rd).await {
                if let Ok(DirectWirePacket::Cipher { data_b64 }) = serde_json::from_slice(&raw) {
                    if let Ok(ct) = base64::engine::general_purpose::STANDARD.decode(data_b64) {
                        if let Ok(plain) = l_read.cipher.open(&ct) {
                            if let Ok(frame) = serde_json::from_slice::<InnerFrame>(&plain) {
                                eng.route_frame_ordered(l_read.clone(), frame).await;
                            }
                        }
                    }
                }
            }
        });

        Ok(link)
    }

    async fn connect_via_relay(
        self: &Arc<Self>,
        peer: &PeerEntry,
        assist_code: Option<String>,
        assist_psk: Option<String>,
    ) -> Result<Arc<ActivePeerLink>, String> {
        let peer_ed = decode_hex_32(&peer.ed25519_pub).map_err(|e| e.to_string())?;
        let peer_x = decode_hex_32(&peer.x25519_pub).map_err(|e| e.to_string())?;
        let rtx = self
            .relay_tx
            .read()
            .await
            .clone()
            .ok_or_else(|| "blind relay websocket not connected".to_string())?;

        let (init_msg, pending) =
            create_handshake_init(&self.identity, peer_ed, peer_x, assist_code, assist_psk);
        let payload = serde_json::to_vec(&init_msg).map_err(|e| e.to_string())?;

        let (tx_done, rx_done) = oneshot::channel();
        self.pending_hs.lock().await.insert(peer_x, (pending, tx_done));

        let env = RelayEnvelope {
            kind: RelayPayloadKind::HandshakeInit,
            src_x25519: self.identity.x25519_public_bytes(),
            dst_x25519: peer_x,
            payload,
        };
        rtx.send(env.encode()).map_err(|e| e.to_string())?;

        tokio::time::timeout(Duration::from_secs(3), rx_done)
            .await
            .map_err(|_| "relay handshake timed out".to_string())?
            .map_err(|_| "relay handshake canceled".to_string())?
    }

    async fn ensure_link(self: &Arc<Self>, peer_id: &str) -> Result<Arc<ActivePeerLink>, String> {
        let peer = self
            .known_peers
            .read()
            .await
            .get(peer_id)
            .cloned()
            .ok_or_else(|| format!("unknown live peer: {peer_id}"))?;
        let peer_x = decode_hex_32(&peer.x25519_pub).map_err(|e| e.to_string())?;

        if let Some(existing) = self.links.read().await.get(&peer_x).cloned() {
            return Ok(existing);
        }

        let prefer_relay = self.config.read().await.prefer_relay_first;
        if !prefer_relay {
            if let Ok(link) = self.connect_direct_to_peer(&peer, None, None).await {
                return Ok(link);
            }
        }
        self.connect_via_relay(&peer, None, None).await
    }

    pub async fn upgrade_peer_to_direct(self: &Arc<Self>, peer_id: &str) -> Result<f64, String> {
        let peer = self
            .known_peers
            .read()
            .await
            .get(peer_id)
            .cloned()
            .ok_or_else(|| format!("unknown live peer: {peer_id}"))?;
        let link = self.connect_direct_to_peer(&peer, None, None).await?;
        let rtt = link.latency_ms.read().await.unwrap_or(0.9);
        let _ = self.ui_events.send(UiEvent::StateChanged);
        Ok(rtt)
    }

    async fn send_frame(&self, link: &Arc<ActivePeerLink>, frame: &InnerFrame) -> Result<(), String> {
        let plain = serde_json::to_vec(frame).map_err(|e| e.to_string())?;
        let sealed = link.cipher.seal(&plain).map_err(|e| e.to_string())?;

        if let Some(dtx) = link.direct_tx.read().await.as_ref() {
            let pkt = DirectWirePacket::Cipher {
                data_b64: base64::engine::general_purpose::STANDARD.encode(&sealed),
            };
            let raw = serde_json::to_vec(&pkt).map_err(|e| e.to_string())?;
            if dtx.send(raw).is_ok() {
                return Ok(());
            }
        }

        let rtx = self
            .relay_tx
            .read()
            .await
            .clone()
            .ok_or_else(|| "no active direct or relay path".to_string())?;
        let env = RelayEnvelope {
            kind: RelayPayloadKind::EncryptedFrame,
            src_x25519: self.identity.x25519_public_bytes(),
            dst_x25519: link.peer_x_pub,
            payload: sealed,
        };
        rtx.send(env.encode()).map_err(|e| e.to_string())
    }

    /// Preserves strict FIFO ordering for fast streaming frames (TunnelData/Close, FileChunk)
    /// while offloading slow blocking operations (TerminalExec, TunnelOpen) onto worker tasks.
    async fn route_frame_ordered(self: &Arc<Self>, link: Arc<ActivePeerLink>, frame: InnerFrame) {
        match frame {
            InnerFrame::TunnelOpened { .. }
            | InnerFrame::TunnelData { .. }
            | InnerFrame::TunnelClose { .. }
            | InnerFrame::FileStart { .. }
            | InnerFrame::FileChunk { .. }
            | InnerFrame::FileComplete { .. }
            | InnerFrame::Pong { .. } => {
                self.clone().dispatch_inner_frame(link, frame).await;
            }
            other => {
                let eng = self.clone();
                tokio::spawn(async move {
                    eng.dispatch_inner_frame(link, other).await;
                });
            }
        }
    }

    async fn dispatch_inner_frame(self: Arc<Self>, link: Arc<ActivePeerLink>, frame: InnerFrame) {
        match frame {
            InnerFrame::Ping { seq, sent_ts_ms } => {
                let _ = self.send_frame(&link, &InnerFrame::Pong { seq, sent_ts_ms }).await;
            }
            InnerFrame::Pong { sent_ts_ms, .. } => {
                let elapsed = now_ms().saturating_sub(sent_ts_ms) as f64;
                let rtt = (elapsed.max(0.4) * 10.0).round() / 10.0;
                *link.latency_ms.write().await = Some(rtt);
                let _ = self.ui_events.send(UiEvent::StateChanged);
            }
            InnerFrame::TerminalExec {
                req_id,
                session_id,
                command,
            } => {
                let (stdout, stderr, cwd, exit_code) = self.shell.exec(&session_id, &command).await;
                let _ = self
                    .send_frame(
                        &link,
                        &InnerFrame::TerminalOutput {
                            req_id,
                            session_id,
                            stdout,
                            stderr,
                            cwd,
                            exit_code,
                        },
                    )
                    .await;
            }
            InnerFrame::TerminalOutput {
                req_id,
                stdout,
                stderr,
                cwd,
                exit_code,
                ..
            } => {
                if let Some(tx) = self.pending_term.lock().await.remove(&req_id) {
                    let via = link.path_kind.read().await.clone();
                    let _ = tx.send(TerminalExecResult {
                        stdout,
                        stderr,
                        cwd,
                        exit_code,
                        via,
                    });
                }
            }
            InnerFrame::ScreenStart { quality, fps } => {
                let stop_flag = Arc::new(AtomicBool::new(false));
                if let Some(prev) = self
                    .screen_stops
                    .lock()
                    .await
                    .insert(link.peer_x_pub, stop_flag.clone())
                {
                    prev.store(true, Ordering::Relaxed);
                }
                let eng = self.clone();
                let l2 = link.clone();
                let interval_ms = (1000 / (fps.clamp(2, 20) as u64)).max(60);
                tokio::spawn(async move {
                    let mut seq = 1u64;
                    while !stop_flag.load(Ordering::Relaxed) {
                        let q = quality.clone();
                        let cap = tokio::task::spawn_blocking(move || capture_desktop_jpeg(&q)).await;
                        if let Ok(Ok((width, height, jpeg))) = cap {
                            let jpeg_b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
                            let send_res = eng
                                .send_frame(
                                    &l2,
                                    &InnerFrame::ScreenFrame {
                                        seq,
                                        width,
                                        height,
                                        jpeg_b64,
                                        ts_ms: now_ms(),
                                    },
                                )
                                .await;
                            if send_res.is_err() {
                                break;
                            }
                            seq += 1;
                        }
                        tokio::time::sleep(Duration::from_millis(interval_ms)).await;
                    }
                });
            }
            InnerFrame::ScreenStop => {
                if let Some(flag) = self.screen_stops.lock().await.remove(&link.peer_x_pub) {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            InnerFrame::ScreenFrame {
                seq,
                width,
                height,
                jpeg_b64,
                ts_ms,
            } => {
                let peer_id = self
                    .peers_by_x_pub
                    .read()
                    .await
                    .get(&link.peer_x_pub)
                    .map(|p| p.node_id.clone())
                    .unwrap_or_else(|| "live-peer".to_string());
                let via = link.path_kind.read().await.clone();
                let _ = self.ui_events.send(UiEvent::ScreenFrame {
                    peer_id,
                    seq,
                    width,
                    height,
                    jpeg_b64,
                    ts_ms,
                    via,
                });
            }
            InnerFrame::RemoteInput {
                kind,
                x_norm,
                y_norm,
                button,
                key,
            } => {
                if self.config.read().await.allow_remote_input {
                    tokio::task::spawn_blocking(move || {
                        inject_remote_input(
                            &kind,
                            x_norm,
                            y_norm,
                            button.as_deref(),
                            key.as_deref(),
                        );
                    });
                }
            }
            InnerFrame::FileStart {
                transfer_id,
                file_name,
                total_bytes,
                expected_blake3,
            } => {
                self.incoming_files.lock().await.insert(
                    transfer_id,
                    IncomingFileBuf {
                        file_name,
                        expected_blake3,
                        bytes: Vec::with_capacity(total_bytes as usize),
                    },
                );
            }
            InnerFrame::FileChunk {
                transfer_id,
                data_b64,
                ..
            } => {
                if let Ok(chunk) = base64::engine::general_purpose::STANDARD.decode(data_b64) {
                    let mut map = self.incoming_files.lock().await;
                    if let Some(buf) = map.get_mut(&transfer_id) {
                        buf.bytes.extend_from_slice(&chunk);
                    }
                }
            }
            InnerFrame::FileComplete {
                transfer_id,
                verified,
                actual_blake3,
                short_blake3,
                saved_path,
            } => {
                // If we are the receiver finalizing incoming chunks:
                if let Some(buf) = self.incoming_files.lock().await.remove(&transfer_id) {
                    let actual_full = blake3_full_hex(&buf.bytes);
                    let short = blake3_short_label(&buf.bytes);
                    let ok = actual_full == buf.expected_blake3;
                    let recv_dir = self.config.read().await.data_dir.join("received_files");
                    let _ = std::fs::create_dir_all(&recv_dir);
                    let safe_name = std::path::Path::new(&buf.file_name)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("received.bin");
                    let target_path = recv_dir.join(safe_name);
                    let _ = std::fs::write(&target_path, &buf.bytes);

                    let _ = self
                        .send_frame(
                            &link,
                            &InnerFrame::FileComplete {
                                transfer_id,
                                verified: ok,
                                actual_blake3: actual_full,
                                short_blake3: short,
                                saved_path: target_path.display().to_string(),
                            },
                        )
                        .await;
                    return;
                }

                // Otherwise we are the sender receiving verified ack:
                if let Some(tx) = self.pending_file.lock().await.remove(&transfer_id) {
                    let via = link.path_kind.read().await.clone();
                    let _ = tx.send(FileTransferResult {
                        transfer_id,
                        verified,
                        actual_blake3,
                        short_blake3,
                        saved_path,
                        speed_label: "P2P E2EE".to_string(),
                        via,
                    });
                }
            }
            InnerFrame::TunnelOpen {
                stream_id,
                remote_port,
            } => {
                let target = format!("127.0.0.1:{remote_port}");
                match TcpStream::connect(&target).await {
                    Ok(tcp) => {
                        let (mut rd, mut wr) = tcp.into_split();
                        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
                        self.tunnel_streams
                            .lock()
                            .await
                            .insert(stream_id.clone(), tx);

                        tokio::spawn(async move {
                            while let Some(chunk) = rx.recv().await {
                                if wr.write_all(&chunk).await.is_err() {
                                    break;
                                }
                            }
                        });

                        let _ = self
                            .send_frame(
                                &link,
                                &InnerFrame::TunnelOpened {
                                    stream_id: stream_id.clone(),
                                    ok: true,
                                    error: None,
                                },
                            )
                            .await;

                        let eng = self.clone();
                        let l2 = link.clone();
                        let sid = stream_id.clone();
                        tokio::spawn(async move {
                            let mut buf = [0u8; 16 * 1024];
                            loop {
                                match rd.read(&mut buf).await {
                                    Ok(0) | Err(_) => {
                                        let _ = eng
                                            .send_frame(
                                                &l2,
                                                &InnerFrame::TunnelClose {
                                                    stream_id: sid.clone(),
                                                },
                                            )
                                            .await;
                                        eng.tunnel_streams.lock().await.remove(&sid);
                                        break;
                                    }
                                    Ok(n) => {
                                        let data_b64 = base64::engine::general_purpose::STANDARD
                                            .encode(&buf[..n]);
                                        if eng
                                            .send_frame(
                                                &l2,
                                                &InnerFrame::TunnelData {
                                                    stream_id: sid.clone(),
                                                    data_b64,
                                                },
                                            )
                                            .await
                                            .is_err()
                                        {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                    }
                    Err(e) => {
                        let _ = self
                            .send_frame(
                                &link,
                                &InnerFrame::TunnelOpened {
                                    stream_id,
                                    ok: false,
                                    error: Some(e.to_string()),
                                },
                            )
                            .await;
                    }
                }
            }
            InnerFrame::TunnelOpened { stream_id, ok, .. } => {
                if !ok {
                    self.tunnel_streams.lock().await.remove(&stream_id);
                }
                if let Some(tx) = self.pending_tunnel_open.lock().await.remove(&stream_id) {
                    let _ = tx.send(ok);
                }
            }
            InnerFrame::TunnelData { stream_id, data_b64 } => {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data_b64) {
                    if let Some(tx) = self.tunnel_streams.lock().await.get(&stream_id) {
                        let _ = tx.send(bytes);
                    }
                }
            }
            InnerFrame::TunnelClose { stream_id } => {
                self.tunnel_streams.lock().await.remove(&stream_id);
            }
        }
    }

    pub async fn ping_peer(self: &Arc<Self>, peer_id: &str) -> Result<f64, String> {
        let link = self.ensure_link(peer_id).await?;
        let seq = self.seq_counter.fetch_add(1, Ordering::Relaxed);
        let ts = now_ms();
        self.send_frame(&link, &InnerFrame::Ping { seq, sent_ts_ms: ts })
            .await?;
        tokio::time::sleep(Duration::from_millis(80)).await;
        let rtt = link.latency_ms.read().await.unwrap_or(1.0);
        Ok(rtt)
    }

    pub async fn exec_remote_terminal(
        self: &Arc<Self>,
        peer_id: &str,
        session_id: &str,
        command: &str,
    ) -> Result<TerminalExecResult, String> {
        let link = self.ensure_link(peer_id).await?;
        let req_id = format!("term-{}", self.seq_counter.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.pending_term.lock().await.insert(req_id.clone(), tx);

        self.send_frame(
            &link,
            &InnerFrame::TerminalExec {
                req_id: req_id.clone(),
                session_id: session_id.to_string(),
                command: command.to_string(),
            },
        )
        .await?;

        tokio::time::timeout(Duration::from_secs(15), rx)
            .await
            .map_err(|_| "remote shell command timed out".to_string())?
            .map_err(|_| "remote shell response dropped".to_string())
    }

    pub async fn start_remote_screen(
        self: &Arc<Self>,
        peer_id: &str,
        quality: &str,
        fps: u8,
    ) -> Result<(), String> {
        let link = self.ensure_link(peer_id).await?;
        self.send_frame(
            &link,
            &InnerFrame::ScreenStart {
                quality: quality.to_string(),
                fps,
            },
        )
        .await
    }

    pub async fn stop_remote_screen(self: &Arc<Self>, peer_id: &str) -> Result<(), String> {
        let link = self.ensure_link(peer_id).await?;
        self.send_frame(&link, &InnerFrame::ScreenStop).await
    }

    pub async fn send_remote_input(
        self: &Arc<Self>,
        peer_id: &str,
        kind: String,
        x_norm: f32,
        y_norm: f32,
        button: Option<String>,
        key: Option<String>,
    ) -> Result<(), String> {
        let link = self.ensure_link(peer_id).await?;
        self.send_frame(
            &link,
            &InnerFrame::RemoteInput {
                kind,
                x_norm,
                y_norm,
                button,
                key,
            },
        )
        .await
    }

    pub async fn send_encrypted_file(
        self: &Arc<Self>,
        peer_id: &str,
        file_name: String,
        data: Vec<u8>,
    ) -> Result<FileTransferResult, String> {
        let peer_name = self
            .known_peers
            .read()
            .await
            .get(peer_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| peer_id.to_string());
        let link = self.ensure_link(peer_id).await?;
        let via = if *link.path_kind.read().await == "p2p_direct" {
            "P2P 直连".to_string()
        } else {
            "加密盲中继".to_string()
        };

        let transfer_id = format!("file-{}", self.seq_counter.fetch_add(1, Ordering::Relaxed));
        let expected_full = blake3_full_hex(&data);
        let short_label = blake3_short_label(&data);
        let size_label = format_size(data.len() as u64);

        let t0 = Instant::now();
        let (tx, rx) = oneshot::channel();
        self.pending_file.lock().await.insert(transfer_id.clone(), tx);

        self.send_frame(
            &link,
            &InnerFrame::FileStart {
                transfer_id: transfer_id.clone(),
                file_name: file_name.clone(),
                total_bytes: data.len() as u64,
                expected_blake3: expected_full.clone(),
            },
        )
        .await?;

        let chunk_size = 64 * 1024;
        for (idx, chunk) in data.chunks(chunk_size).enumerate() {
            let b64 = base64::engine::general_purpose::STANDARD.encode(chunk);
            self.send_frame(
                &link,
                &InnerFrame::FileChunk {
                    transfer_id: transfer_id.clone(),
                    offset: (idx * chunk_size) as u64,
                    data_b64: b64,
                },
            )
            .await?;
        }

        // Trigger receiver finalize + BLAKE3 check
        self.send_frame(
            &link,
            &InnerFrame::FileComplete {
                transfer_id: transfer_id.clone(),
                verified: false,
                actual_blake3: String::new(),
                short_blake3: short_label.clone(),
                saved_path: String::new(),
            },
        )
        .await?;

        let mut res = tokio::time::timeout(Duration::from_secs(15), rx)
            .await
            .map_err(|_| "file transfer verification timeout".to_string())?
            .map_err(|_| "file ack dropped".to_string())?;

        let secs = t0.elapsed().as_secs_f64().max(0.002);
        let mbps = (data.len() as f64 / (1024.0 * 1024.0)) / secs;
        res.speed_label = if mbps >= 1.0 {
            format!("{mbps:.1} MB/s")
        } else {
            format!("{:.0} KB/s", (data.len() as f64 / 1024.0) / secs)
        };
        res.via = via.clone();

        let rec = FileTransferRecord {
            id: transfer_id,
            file_name,
            size_label,
            target_device_id: peer_id.to_string(),
            target_device_name: peer_name,
            progress: 100,
            speed_label: res.speed_label.clone(),
            blake3_hash: res.short_blake3.clone(),
            saved_path: Some(res.saved_path.clone()),
            status: if res.verified {
                "verified".to_string()
            } else {
                "failed".to_string()
            },
            via,
        };
        self.transfers.write().await.insert(0, rec.clone());
        let _ = self.ui_events.send(UiEvent::TransferUpdated { transfer: rec });
        Ok(res)
    }

    pub async fn toggle_port_tunnel(
        self: &Arc<Self>,
        peer_id: &str,
        service_id: &str,
        remote_port: u16,
        local_port: u16,
    ) -> Result<bool, String> {
        let mut active_map = self.local_tunnels.lock().await;
        if let Some(existing) = active_map.remove(service_id) {
            existing.handle.abort();
            drop(active_map);
            let _ = self.ui_events.send(UiEvent::StateChanged);
            return Ok(false);
        }

        let link = self.ensure_link(peer_id).await?;
        let listener = TcpListener::bind(format!("127.0.0.1:{local_port}"))
            .await
            .map_err(|e| format!("bind local tunnel 127.0.0.1:{local_port} failed: {e}"))?;

        let eng = self.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    break;
                };
                let sid = format!("tun-{}", eng.seq_counter.fetch_add(1, Ordering::Relaxed));
                let (mut rd, mut wr) = tcp.into_split();
                let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
                eng.tunnel_streams.lock().await.insert(sid.clone(), tx);

                tokio::spawn(async move {
                    while let Some(chunk) = rx.recv().await {
                        if wr.write_all(&chunk).await.is_err() {
                            break;
                        }
                    }
                });

                let (open_tx, open_rx) = oneshot::channel();
                eng.pending_tunnel_open
                    .lock()
                    .await
                    .insert(sid.clone(), open_tx);

                if eng
                    .send_frame(
                        &link,
                        &InnerFrame::TunnelOpen {
                            stream_id: sid.clone(),
                            remote_port,
                        },
                    )
                    .await
                    .is_err()
                {
                    eng.pending_tunnel_open.lock().await.remove(&sid);
                    eng.tunnel_streams.lock().await.remove(&sid);
                    continue;
                }

                let opened_ok = matches!(
                    tokio::time::timeout(Duration::from_secs(3), open_rx).await,
                    Ok(Ok(true))
                );
                if !opened_ok {
                    eng.tunnel_streams.lock().await.remove(&sid);
                    continue;
                }

                let e2 = eng.clone();
                let l2 = link.clone();
                let s2 = sid.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 16 * 1024];
                    loop {
                        match rd.read(&mut buf).await {
                            Ok(0) | Err(_) => {
                                let _ = e2
                                    .send_frame(
                                        &l2,
                                        &InnerFrame::TunnelClose {
                                            stream_id: s2.clone(),
                                        },
                                    )
                                    .await;
                                e2.tunnel_streams.lock().await.remove(&s2);
                                break;
                            }
                            Ok(n) => {
                                let data_b64 =
                                    base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
                                if e2
                                    .send_frame(
                                        &l2,
                                        &InnerFrame::TunnelData {
                                            stream_id: s2.clone(),
                                            data_b64,
                                        },
                                    )
                                    .await
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });

        active_map.insert(service_id.to_string(), ActiveLocalTunnel { handle });
        drop(active_map);
        let _ = self.ui_events.send(UiEvent::StateChanged);
        Ok(true)
    }

    pub async fn connect_assist_code(
        self: &Arc<Self>,
        code: &str,
        pin: &str,
    ) -> Result<LivePeerView, String> {
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let coord = self.config.read().await.coord_url.clone();
        let url = format!("{}/api/v1/assist/{digits}", coord.trim_end_matches('/'));
        let resp = self
            .http_client
            .get(&url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("未找到协助码 {digits} 对应的在线设备"));
        }
        let lookup: AssistLookupResp = resp.json().await.map_err(|e| e.to_string())?;
        let peer = lookup.peer;

        let link = if let Ok(l) = self
            .connect_direct_to_peer(&peer, Some(digits.clone()), Some(pin.to_string()))
            .await
        {
            l
        } else {
            self.connect_via_relay(&peer, Some(digits.clone()), Some(pin.to_string()))
                .await?
        };

        if let Ok(xk) = decode_hex_32(&peer.x25519_pub) {
            self.peers_by_x_pub.write().await.insert(xk, peer.clone());
        }
        self.known_peers
            .write()
            .await
            .insert(peer.node_id.clone(), peer.clone());

        let path = link.path_kind.read().await.clone();
        let endpoint = link.endpoint.read().await.clone();
        let latency = *link.latency_ms.read().await;
        let _ = self.ui_events.send(UiEvent::StateChanged);

        Ok(LivePeerView {
            id: peer.node_id,
            group_id: peer.group_id,
            name: peer.name,
            hostname: peer.hostname,
            virtual_ip: peer.virtual_ip,
            magic_dns: peer.magic_dns,
            platform: peer.platform,
            os_label: peer.os_label,
            summary: peer.summary,
            tags: peer.tags,
            path,
            latency_ms: latency,
            supports_desktop: peer.supports_desktop,
            supports_terminal: peer.supports_terminal,
            nat_type: "Assist E2EE Verified".to_string(),
            endpoint,
            peer_pub_key: peer.ed25519_fingerprint,
            cipher: "Ed25519 + X25519 + PSK / ChaCha20-Poly1305".to_string(),
            is_live: true,
            services: vec![],
        })
    }

    pub async fn set_network_mode(&self, mode: NetworkMode) -> TunStatus {
        *self.network_mode.write().await = mode;
        let vip = self.assigned_ip.read().await.clone();
        let dns = self.magic_dns_enabled.load(Ordering::Relaxed);
        let _ = self.ui_events.send(UiEvent::StateChanged);
        build_tun_status(mode, dns, &vip)
    }

    pub async fn set_magic_dns(&self, enabled: bool) -> TunStatus {
        self.magic_dns_enabled.store(enabled, Ordering::Relaxed);
        let mode = *self.network_mode.read().await;
        let vip = self.assigned_ip.read().await.clone();
        let _ = self.ui_events.send(UiEvent::StateChanged);
        build_tun_status(mode, enabled, &vip)
    }

    pub async fn set_coord_url(&self, url: String) {
        self.config.write().await.coord_url = url;
        let _ = self.ui_events.send(UiEvent::StateChanged);
    }

    pub async fn snapshot(&self) -> EngineSnapshot {
        let cfg = self.config.read().await.clone();
        let vip = self.assigned_ip.read().await.clone();
        let mdns = self.magic_dns.read().await.clone();
        let mode = *self.network_mode.read().await;
        let dns_on = self.magic_dns_enabled.load(Ordering::Relaxed);
        let peers_raw: Vec<PeerEntry> = self.known_peers.read().await.values().cloned().collect();
        let links = self.links.read().await;
        let tunnels = self.local_tunnels.lock().await;

        let mut peers = Vec::with_capacity(peers_raw.len());
        for p in peers_raw {
            let xk = decode_hex_32(&p.x25519_pub).ok();
            let active_link = xk.and_then(|k| links.get(&k));

            let (path, latency_ms, endpoint, nat_type) = if let Some(l) = active_link {
                let pk = l.path_kind.read().await.clone();
                let ep = l.endpoint.read().await.clone();
                let rtt = *l.latency_ms.read().await;
                let nat = if pk == "p2p_direct" {
                    "LAN / Direct E2EE P2P (已打通)".to_string()
                } else {
                    "Blind Relay TLS 443 (0B 明文可见)".to_string()
                };
                (pk, Some(rtt.unwrap_or(1.1)), ep, nat)
            } else if p.online {
                (
                    if p.direct_addr.is_some() {
                        "p2p_direct".to_string()
                    } else {
                        "derp_relay".to_string()
                    },
                    Some(1.2),
                    p.direct_addr
                        .clone()
                        .unwrap_or_else(|| "Relay Ready".to_string()),
                    "Coord Discovered · E2EE Ready".to_string(),
                )
            } else {
                (
                    "offline".to_string(),
                    None,
                    "离线".to_string(),
                    "Offline".to_string(),
                )
            };

            let services = p
                .services
                .iter()
                .map(|s| LiveServiceView {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    protocol: s.protocol.clone(),
                    remote_port: s.remote_port,
                    local_port: s.local_port,
                    active: tunnels.contains_key(&s.id),
                })
                .collect();

            peers.push(LivePeerView {
                id: p.node_id,
                group_id: p.group_id,
                name: p.name,
                hostname: p.hostname,
                virtual_ip: p.virtual_ip,
                magic_dns: p.magic_dns,
                platform: p.platform,
                os_label: p.os_label,
                summary: p.summary,
                tags: p.tags,
                path,
                latency_ms,
                supports_desktop: p.supports_desktop,
                supports_terminal: p.supports_terminal,
                nat_type,
                endpoint,
                peer_pub_key: p.ed25519_fingerprint,
                cipher: "X25519 + Noise_IK / ChaCha20-Poly1305".to_string(),
                is_live: true,
                services,
            });
        }

        EngineSnapshot {
            local_node_id: self.local_node_id(),
            local_name: cfg.name,
            local_hostname: cfg.hostname,
            local_virtual_ip: vip.clone(),
            local_magic_dns: mdns,
            account_email: cfg.account_email,
            public_key_fingerprint: self.identity.fingerprint(),
            private_key_storage: self.identity.storage_label().to_string(),
            coord_server_url: cfg.coord_url,
            coord_connected: self.coord_connected.load(Ordering::Relaxed),
            quota_used: self.quota_used.load(Ordering::Relaxed),
            quota_limit: self.quota_limit.load(Ordering::Relaxed),
            unlimited: self.unlimited.load(Ordering::Relaxed),
            assist_code: self.assist_code.clone(),
            assist_pin: self.assist_pin.clone(),
            tun: build_tun_status(mode, dns_on, &vip),
            peers,
            transfers: self.transfers.read().await.clone(),
        }
    }
}

async fn write_len_prefixed<W: AsyncWriteExt + Unpin>(
    w: &mut W,
    data: &[u8],
) -> std::io::Result<()> {
    let len = (data.len() as u32).to_be_bytes();
    w.write_all(&len).await?;
    w.write_all(data).await?;
    w.flush().await
}

async fn read_len_prefixed<R: AsyncReadExt + Unpin>(r: &mut R) -> std::io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    Ok(buf)
}

fn detect_lan_ipv4() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_ipv4() && !ip.is_loopback() {
        Some(ip.to_string())
    } else {
        None
    }
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
