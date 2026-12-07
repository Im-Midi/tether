use serde::{Deserialize, Serialize};
use tether_crypto::{HandshakeInitMsg, HandshakeRespMsg};

pub const PERSONAL_FREE_QUOTA: u32 = 100;
pub const RELAY_MAGIC: &[u8; 4] = b"TR01";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayPayloadKind {
    HandshakeInit = 1,
    HandshakeResp = 2,
    EncryptedFrame = 3,
}

impl RelayPayloadKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::HandshakeInit),
            2 => Some(Self::HandshakeResp),
            3 => Some(Self::EncryptedFrame),
            _ => None,
        }
    }
}

/// Zero-knowledge blind relay binary envelope.
/// Relay server ONLY inspects `dst_x25519` (32 bytes) to route opaque bytes;
/// inner payload for `EncryptedFrame` is ChaCha20-Poly1305 ciphertext (0 bytes readable by relay).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayEnvelope {
    pub kind: RelayPayloadKind,
    pub src_x25519: [u8; 32],
    pub dst_x25519: [u8; 32],
    pub payload: Vec<u8>,
}

impl RelayEnvelope {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + 1 + 32 + 32 + self.payload.len());
        out.extend_from_slice(RELAY_MAGIC);
        out.push(self.kind as u8);
        out.extend_from_slice(&self.src_x25519);
        out.extend_from_slice(&self.dst_x25519);
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() < 69 || &raw[0..4] != RELAY_MAGIC {
            return None;
        }
        let kind = RelayPayloadKind::from_u8(raw[4])?;
        let mut src_x25519 = [0u8; 32];
        let mut dst_x25519 = [0u8; 32];
        src_x25519.copy_from_slice(&raw[5..37]);
        dst_x25519.copy_from_slice(&raw[37..69]);
        let payload = raw[69..].to_vec();
        Some(Self {
            kind,
            src_x25519,
            dst_x25519,
            payload,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortServiceDescriptor {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub remote_port: u16,
    pub local_port: u16,
}

/// Public-only node registration sent to Control Plane (`tether-coord`).
/// Private keys NEVER leave the device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterNodeReq {
    pub account_email: String,
    pub group_id: String,
    pub name: String,
    pub hostname: String,
    pub platform: String,
    pub os_label: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub ed25519_pub: String,
    pub x25519_pub: String,
    pub direct_addr: Option<String>,
    pub supports_desktop: bool,
    pub supports_terminal: bool,
    pub assist_code: String,
    pub services: Vec<PortServiceDescriptor>,
    pub timestamp_ms: u64,
    pub signature: String,
}

impl RegisterNodeReq {
    pub fn canonical_sign_bytes(&self) -> Vec<u8> {
        format!(
            "TETHER-REG-V1|{}|{}|{}|{}|{}",
            self.account_email, self.hostname, self.ed25519_pub, self.x25519_pub, self.timestamp_ms
        )
        .into_bytes()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerEntry {
    pub node_id: String,
    pub account_email: String,
    pub group_id: String,
    pub name: String,
    pub hostname: String,
    pub virtual_ip: String,
    pub magic_dns: String,
    pub platform: String,
    pub os_label: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub ed25519_pub: String,
    pub x25519_pub: String,
    pub ed25519_fingerprint: String,
    pub direct_addr: Option<String>,
    pub supports_desktop: bool,
    pub supports_terminal: bool,
    pub online: bool,
    pub services: Vec<PortServiceDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerMapResp {
    pub assigned_ip: String,
    pub magic_dns: String,
    pub quota_used: u32,
    pub quota_limit: u32,
    pub unlimited: bool,
    pub peers: Vec<PeerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistLookupResp {
    pub assist_code: String,
    pub peer: PeerEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerHealthResp {
    pub status: String,
    pub registered_nodes: usize,
    pub online_relay_sessions: usize,
    pub blind_packets_routed: u64,
    pub blind_bytes_routed: u64,
    pub plaintext_bytes_visible: u64,
    pub stun_udp_port: u16,
    pub personal_free_quota: u32,
}

/// LAN UDP multicast/broadcast presence beacon for sub-millisecond direct discovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanBeacon {
    pub magic: String,
    pub account_email: String,
    pub hostname: String,
    pub ed25519_pub: String,
    pub x25519_pub: String,
    pub p2p_tcp_port: u16,
    pub signature: String,
}

/// Multiplexed application frames encrypted end-to-end inside `CipherSession`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InnerFrame {
    Ping {
        seq: u64,
        sent_ts_ms: u64,
    },
    Pong {
        seq: u64,
        sent_ts_ms: u64,
    },
    TerminalExec {
        req_id: String,
        session_id: String,
        command: String,
    },
    TerminalOutput {
        req_id: String,
        session_id: String,
        stdout: String,
        stderr: String,
        cwd: String,
        exit_code: i32,
    },
    ScreenStart {
        quality: String,
        fps: u8,
    },
    ScreenStop,
    ScreenFrame {
        seq: u64,
        width: u32,
        height: u32,
        jpeg_b64: String,
        ts_ms: u64,
    },
    RemoteInput {
        kind: String,
        x_norm: f32,
        y_norm: f32,
        button: Option<String>,
        key: Option<String>,
    },
    FileStart {
        transfer_id: String,
        file_name: String,
        total_bytes: u64,
        expected_blake3: String,
    },
    FileChunk {
        transfer_id: String,
        offset: u64,
        data_b64: String,
    },
    FileComplete {
        transfer_id: String,
        verified: bool,
        actual_blake3: String,
        short_blake3: String,
        saved_path: String,
    },
    TunnelOpen {
        stream_id: String,
        remote_port: u16,
    },
    TunnelOpened {
        stream_id: String,
        ok: bool,
        error: Option<String>,
    },
    TunnelData {
        stream_id: String,
        data_b64: String,
    },
    TunnelClose {
        stream_id: String,
    },
}

/// Direct P2P wire packet sent over TCP/QUIC stream (length-prefixed JSON for handshake or binary ciphertext).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "pkt", rename_all = "snake_case")]
pub enum DirectWirePacket {
    HandshakeInit(HandshakeInitMsg),
    HandshakeResp(HandshakeRespMsg),
    Cipher { data_b64: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_envelope_binary_roundtrip() {
        let env = RelayEnvelope {
            kind: RelayPayloadKind::EncryptedFrame,
            src_x25519: [0x11; 32],
            dst_x25519: [0x22; 32],
            payload: vec![1, 2, 3, 4, 5, 6],
        };
        let encoded = env.encode();
        let decoded = RelayEnvelope::decode(&encoded).expect("decode envelope");
        assert_eq!(env, decoded);
    }

    #[test]
    fn inner_frame_serialization() {
        let frame = InnerFrame::TerminalExec {
            req_id: "r1".to_string(),
            session_id: "s1".to_string(),
            command: "whoami".to_string(),
        };
        let bytes = serde_json::to_vec(&frame).expect("serialize");
        let parsed: InnerFrame = serde_json::from_slice(&bytes).expect("deserialize");
        match parsed {
            InnerFrame::TerminalExec { command, .. } => assert_eq!(command, "whoami"),
            _ => panic!("wrong variant"),
        }
    }
}
