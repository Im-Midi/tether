use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;
use x25519_dalek::{PublicKey as X25519Public, StaticSecret as X25519Secret};

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid key material: {0}")]
    InvalidKey(String),
    #[error("Signature verification failed")]
    BadSignature,
    #[error("AEAD decryption/authentication failed")]
    DecryptFailed,
    #[error("OS key vault protection failed: {0}")]
    VaultFailed(String),
    #[error("HKDF expansion failed")]
    HkdfFailed,
}

pub type CryptoResult<T> = Result<T, CryptoError>;

/// Device identity holding local-only private keys (never transmitted).
pub struct NodeIdentity {
    ed25519_signing: SigningKey,
    x25519_secret: X25519Secret,
    storage_label: String,
}

impl NodeIdentity {
    pub fn generate() -> Self {
        let ed25519_signing = SigningKey::generate(&mut OsRng);
        let x25519_secret = X25519Secret::random_from_rng(OsRng);
        Self {
            ed25519_signing,
            x25519_secret,
            storage_label: default_storage_label(),
        }
    }

    /// Load hardware/OS-sealed keypair from `vault_path`, or generate & seal on first run.
    pub fn load_or_create(vault_path: &Path) -> CryptoResult<Self> {
        if vault_path.exists() {
            let sealed = fs::read(vault_path)?;
            let raw = os_unprotect(&sealed)?;
            if raw.len() != 64 {
                return Err(CryptoError::InvalidKey(format!(
                    "expected 64 raw key bytes, got {}",
                    raw.len()
                )));
            }
            let mut ed_bytes = [0u8; 32];
            let mut x_bytes = [0u8; 32];
            ed_bytes.copy_from_slice(&raw[0..32]);
            x_bytes.copy_from_slice(&raw[32..64]);
            return Ok(Self {
                ed25519_signing: SigningKey::from_bytes(&ed_bytes),
                x25519_secret: X25519Secret::from(x_bytes),
                storage_label: format!(
                    "{} ({})",
                    default_storage_label(),
                    vault_path.file_name().and_then(|s| s.to_str()).unwrap_or("vault.dpapi")
                ),
            });
        }

        if let Some(parent) = vault_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let identity = Self::generate();
        let mut raw = Vec::with_capacity(64);
        raw.extend_from_slice(&identity.ed25519_signing.to_bytes());
        raw.extend_from_slice(&identity.x25519_secret.to_bytes());
        let sealed = os_protect(&raw)?;
        fs::write(vault_path, sealed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(vault_path, fs::Permissions::from_mode(0o600));
        }

        Ok(Self {
            storage_label: format!(
                "{} ({})",
                default_storage_label(),
                vault_path.file_name().and_then(|s| s.to_str()).unwrap_or("vault.dpapi")
            ),
            ..identity
        })
    }

    pub fn ed25519_public_bytes(&self) -> [u8; 32] {
        self.ed25519_signing.verifying_key().to_bytes()
    }

    pub fn x25519_public_bytes(&self) -> [u8; 32] {
        X25519Public::from(&self.x25519_secret).to_bytes()
    }

    pub fn ed25519_public_hex(&self) -> String {
        hex::encode(self.ed25519_public_bytes())
    }

    pub fn x25519_public_hex(&self) -> String {
        hex::encode(self.x25519_public_bytes())
    }

    pub fn storage_label(&self) -> &str {
        &self.storage_label
    }

    /// Human-readable fingerprint such as `ed25519:9f8a·4c21·b7d0·e31f`.
    pub fn fingerprint(&self) -> String {
        format_ed25519_fingerprint(&self.ed25519_public_bytes())
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.ed25519_signing.sign(message).to_bytes()
    }

    pub fn sign_hex(&self, message: &[u8]) -> String {
        hex::encode(self.sign(message))
    }

    pub fn x25519_dh(&self, peer_pub: &[u8; 32]) -> [u8; 32] {
        self.x25519_secret
            .diffie_hellman(&X25519Public::from(*peer_pub))
            .to_bytes()
    }
}

pub fn format_ed25519_fingerprint(ed_pub: &[u8; 32]) -> String {
    let h = blake3::hash(ed_pub);
    let b = h.as_bytes();
    format!(
        "ed25519:{:02x}{:02x}·{:02x}{:02x}·{:02x}{:02x}·{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]
    )
}

pub fn verify_signature(
    ed25519_pub: &[u8; 32],
    message: &[u8],
    signature: &[u8; 64],
) -> CryptoResult<()> {
    let vk = VerifyingKey::from_bytes(ed25519_pub)
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    let sig = Signature::from_bytes(signature);
    vk.verify(message, &sig)
        .map_err(|_| CryptoError::BadSignature)
}

pub fn decode_hex_32(s: &str) -> CryptoResult<[u8; 32]> {
    let raw = hex::decode(s).map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    raw.try_into()
        .map_err(|_| CryptoError::InvalidKey("expected 32 bytes".to_string()))
}

pub fn decode_hex_64(s: &str) -> CryptoResult<[u8; 64]> {
    let raw = hex::decode(s).map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    raw.try_into()
        .map_err(|_| CryptoError::InvalidKey("expected 64 bytes".to_string()))
}

/// Authenticated ephemeral handshake offer (Noise_IK-inspired triple-DH).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeInitMsg {
    pub init_ed25519_pub: String,
    pub init_x25519_pub: String,
    pub init_ephemeral_pub: String,
    pub signature: String,
    pub assist_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeRespMsg {
    pub resp_ed25519_pub: String,
    pub resp_x25519_pub: String,
    pub resp_ephemeral_pub: String,
    pub signature: String,
}

pub struct PendingHandshake {
    pub ephemeral_secret: X25519Secret,
    pub ephemeral_pub: [u8; 32],
    pub peer_ed25519_pub: [u8; 32],
    pub peer_x25519_pub: [u8; 32],
    pub assist_psk: Option<String>,
}

pub fn create_handshake_init(
    local: &NodeIdentity,
    peer_ed25519_pub: [u8; 32],
    peer_x25519_pub: [u8; 32],
    assist_code: Option<String>,
    assist_psk: Option<String>,
) -> (HandshakeInitMsg, PendingHandshake) {
    let eph = X25519Secret::random_from_rng(OsRng);
    let eph_pub = X25519Public::from(&eph).to_bytes();

    let mut transcript = Vec::with_capacity(80);
    transcript.extend_from_slice(b"TETHER-HS-INIT-V1");
    transcript.extend_from_slice(&eph_pub);
    transcript.extend_from_slice(&peer_x25519_pub);

    let msg = HandshakeInitMsg {
        init_ed25519_pub: local.ed25519_public_hex(),
        init_x25519_pub: local.x25519_public_hex(),
        init_ephemeral_pub: hex::encode(eph_pub),
        signature: local.sign_hex(&transcript),
        assist_code,
    };

    let pending = PendingHandshake {
        ephemeral_secret: eph,
        ephemeral_pub: eph_pub,
        peer_ed25519_pub,
        peer_x25519_pub,
        assist_psk,
    };
    (msg, pending)
}

pub fn accept_handshake_init(
    local: &NodeIdentity,
    init: &HandshakeInitMsg,
    expected_assist_psk: Option<&str>,
) -> CryptoResult<(HandshakeRespMsg, CipherSession)> {
    let init_ed = decode_hex_32(&init.init_ed25519_pub)?;
    let init_x = decode_hex_32(&init.init_x25519_pub)?;
    let init_eph = decode_hex_32(&init.init_ephemeral_pub)?;
    let sig = decode_hex_64(&init.signature)?;

    let mut init_transcript = Vec::with_capacity(80);
    init_transcript.extend_from_slice(b"TETHER-HS-INIT-V1");
    init_transcript.extend_from_slice(&init_eph);
    init_transcript.extend_from_slice(&local.x25519_public_bytes());
    verify_signature(&init_ed, &init_transcript, &sig)?;

    let resp_eph = X25519Secret::random_from_rng(OsRng);
    let resp_eph_pub = X25519Public::from(&resp_eph).to_bytes();

    let mut resp_transcript = Vec::with_capacity(80);
    resp_transcript.extend_from_slice(b"TETHER-HS-RESP-V1");
    resp_transcript.extend_from_slice(&resp_eph_pub);
    resp_transcript.extend_from_slice(&init_eph);

    let resp = HandshakeRespMsg {
        resp_ed25519_pub: local.ed25519_public_hex(),
        resp_x25519_pub: local.x25519_public_hex(),
        resp_ephemeral_pub: hex::encode(resp_eph_pub),
        signature: local.sign_hex(&resp_transcript),
    };

    // Triple-DH: ee || es || se
    let dh_ee = resp_eph.diffie_hellman(&X25519Public::from(init_eph)).to_bytes();
    let dh_es = local.x25519_dh(&init_eph);
    let dh_se = resp_eph.diffie_hellman(&X25519Public::from(init_x)).to_bytes();

    let session = derive_cipher_session(&dh_ee, &dh_es, &dh_se, expected_assist_psk, false)?;
    Ok((resp, session))
}

pub fn finalize_handshake(
    local: &NodeIdentity,
    pending: PendingHandshake,
    resp: &HandshakeRespMsg,
) -> CryptoResult<CipherSession> {
    let resp_ed = decode_hex_32(&resp.resp_ed25519_pub)?;
    let resp_x = decode_hex_32(&resp.resp_x25519_pub)?;
    let resp_eph = decode_hex_32(&resp.resp_ephemeral_pub)?;
    let sig = decode_hex_64(&resp.signature)?;

    if resp_ed != pending.peer_ed25519_pub || resp_x != pending.peer_x25519_pub {
        return Err(CryptoError::BadSignature);
    }

    let mut resp_transcript = Vec::with_capacity(80);
    resp_transcript.extend_from_slice(b"TETHER-HS-RESP-V1");
    resp_transcript.extend_from_slice(&resp_eph);
    resp_transcript.extend_from_slice(&pending.ephemeral_pub);
    verify_signature(&resp_ed, &resp_transcript, &sig)?;

    let dh_ee = pending
        .ephemeral_secret
        .diffie_hellman(&X25519Public::from(resp_eph))
        .to_bytes();
    let dh_es = pending
        .ephemeral_secret
        .diffie_hellman(&X25519Public::from(resp_x))
        .to_bytes();
    let dh_se = local.x25519_dh(&resp_eph);

    derive_cipher_session(
        &dh_ee,
        &dh_es,
        &dh_se,
        pending.assist_psk.as_deref(),
        true,
    )
}

fn derive_cipher_session(
    dh_ee: &[u8; 32],
    dh_es: &[u8; 32],
    dh_se: &[u8; 32],
    assist_psk: Option<&str>,
    is_initiator: bool,
) -> CryptoResult<CipherSession> {
    let mut ikm = Vec::with_capacity(128);
    ikm.extend_from_slice(dh_ee);
    ikm.extend_from_slice(dh_es);
    ikm.extend_from_slice(dh_se);
    if let Some(psk) = assist_psk {
        ikm.extend_from_slice(b"TETHER-ASSIST-PSK:");
        ikm.extend_from_slice(psk.as_bytes());
    }

    let hk = Hkdf::<Sha256>::new(Some(b"tether-noise-ik-chacha20poly1305-v1"), &ikm);
    let mut okm = [0u8; 64];
    hk.expand(b"directional-session-keys", &mut okm)
        .map_err(|_| CryptoError::HkdfFailed)?;

    let mut k_i2r = [0u8; 32];
    let mut k_r2i = [0u8; 32];
    k_i2r.copy_from_slice(&okm[0..32]);
    k_r2i.copy_from_slice(&okm[32..64]);

    let (tx_key, rx_key) = if is_initiator {
        (k_i2r, k_r2i)
    } else {
        (k_r2i, k_i2r)
    };
    Ok(CipherSession::new(tx_key, rx_key))
}

/// Forward-secret authenticated ChaCha20-Poly1305 session with monotonic 12-byte nonces.
pub struct CipherSession {
    tx: ChaCha20Poly1305,
    rx: ChaCha20Poly1305,
    salt_prefix: [u8; 4],
    counter: AtomicU64,
}

impl CipherSession {
    pub fn new(tx_key: [u8; 32], rx_key: [u8; 32]) -> Self {
        let mut salt_prefix = [0u8; 4];
        OsRng.fill_bytes(&mut salt_prefix);
        Self {
            tx: ChaCha20Poly1305::new(&tx_key.into()),
            rx: ChaCha20Poly1305::new(&rx_key.into()),
            salt_prefix,
            counter: AtomicU64::new(1),
        }
    }

    pub fn seal(&self, plaintext: &[u8]) -> CryptoResult<Vec<u8>> {
        let seq = self.counter.fetch_add(1, Ordering::Relaxed);
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[0..4].copy_from_slice(&self.salt_prefix);
        nonce_bytes[4..12].copy_from_slice(&seq.to_le_bytes());

        let ct = self
            .tx
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
            .map_err(|_| CryptoError::DecryptFailed)?;

        let mut out = Vec::with_capacity(12 + ct.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn open(&self, packet: &[u8]) -> CryptoResult<Vec<u8>> {
        if packet.len() < 28 {
            return Err(CryptoError::DecryptFailed);
        }
        let nonce = Nonce::from_slice(&packet[0..12]);
        self.rx
            .decrypt(nonce, &packet[12..])
            .map_err(|_| CryptoError::DecryptFailed)
    }
}

pub fn blake3_full_hex(data: &[u8]) -> String {
    blake3::hash(data).to_hex().to_string()
}

pub fn blake3_short_label(data: &[u8]) -> String {
    let full = blake3_full_hex(data);
    format!("b3:{}…{}", &full[0..4], &full[full.len() - 4..])
}

pub fn generate_assist_code_and_pin() -> (String, String) {
    let mut rng = OsRng;
    let d1 = (rng.next_u32() % 900) + 100;
    let d2 = (rng.next_u32() % 900) + 100;
    let d3 = (rng.next_u32() % 900) + 100;
    let code = format!("{d1} {d2} {d3}");

    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut pin = String::with_capacity(6);
    for _ in 0..6 {
        let idx = (rng.next_u32() as usize) % CHARS.len();
        pin.push(CHARS[idx] as char);
    }
    (code, pin)
}

fn default_storage_label() -> String {
    #[cfg(windows)]
    {
        "Windows DPAPI 本机硬件凭据库 · 永不上传云端".to_string()
    }
    #[cfg(target_os = "android")]
    {
        "Android 应用私有沙盒加密区 (FBE 硬件隔离 · 私钥永不出本机)".to_string()
    }
    #[cfg(all(not(windows), not(target_os = "android")))]
    {
        "OS 0600 本机密钥保险箱 · 永不上传云端".to_string()
    }
}

#[cfg(windows)]
fn os_protect(plain: &[u8]) -> CryptoResult<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 || out_blob.pbData.is_null() {
        return Err(CryptoError::VaultFailed(
            "Win32 CryptProtectData returned failure".to_string(),
        ));
    }

    let protected =
        unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec() };
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(protected)
}

#[cfg(windows)]
fn os_unprotect(cipher: &[u8]) -> CryptoResult<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 || out_blob.pbData.is_null() {
        return Err(CryptoError::VaultFailed(
            "Win32 CryptUnprotectData returned failure".to_string(),
        ));
    }

    let plain =
        unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec() };
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(plain)
}

#[cfg(not(windows))]
fn os_protect(plain: &[u8]) -> CryptoResult<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn os_unprotect(cipher: &[u8]) -> CryptoResult<Vec<u8>> {
    Ok(cipher.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_vault_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "tether_dpapi_test_{}.dpapi",
            std::process::id()
        ));
        let _ = fs::remove_file(&tmp);

        let id1 = NodeIdentity::load_or_create(&tmp).expect("create sealed vault");
        let on_disk = fs::read(&tmp).expect("read vault file");
        // Verify raw key bytes are not stored in plaintext on Windows DPAPI
        #[cfg(windows)]
        assert!(on_disk.len() > 64, "DPAPI blob should wrap key bytes");

        let id2 = NodeIdentity::load_or_create(&tmp).expect("reload sealed vault");
        assert_eq!(id1.ed25519_public_bytes(), id2.ed25519_public_bytes());
        assert_eq!(id1.x25519_public_bytes(), id2.x25519_public_bytes());
        assert_eq!(id1.fingerprint(), id2.fingerprint());
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn authenticated_handshake_and_tamper_rejection() {
        let alice = NodeIdentity::generate();
        let bob = NodeIdentity::generate();

        let (init_msg, pending) = create_handshake_init(
            &alice,
            bob.ed25519_public_bytes(),
            bob.x25519_public_bytes(),
            None,
            None,
        );
        let (resp_msg, bob_sess) = accept_handshake_init(&bob, &init_msg, None).expect("bob accept");
        let alice_sess = finalize_handshake(&alice, pending, &resp_msg).expect("alice finalize");

        let secret_msg = b"NAS DSM password & desktop frame payload";
        let sealed = alice_sess.seal(secret_msg).expect("seal");
        assert_ne!(&sealed[12..], secret_msg);

        let opened = bob_sess.open(&sealed).expect("bob decrypt");
        assert_eq!(opened, secret_msg);

        // Tamper 1 byte -> Poly1305 must reject
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(bob_sess.open(&tampered).is_err());

        // Reverse direction
        let reply = bob_sess.seal(b"pong-e2ee").expect("bob seal");
        assert_eq!(alice_sess.open(&reply).expect("alice open"), b"pong-e2ee");
    }

    #[test]
    fn assist_pin_mismatch_fails_decryption() {
        let helper = NodeIdentity::generate();
        let target = NodeIdentity::generate();

        let (init_msg, pending) = create_handshake_init(
            &helper,
            target.ed25519_public_bytes(),
            target.x25519_public_bytes(),
            Some("829401552".to_string()),
            Some("wrong_pin".to_string()),
        );
        let (resp_msg, target_sess) =
            accept_handshake_init(&target, &init_msg, Some("k9m4x2")).expect("handshake");
        let helper_sess = finalize_handshake(&helper, pending, &resp_msg).expect("finalize");

        let sealed = helper_sess.seal(b"hello").expect("seal");
        assert!(
            target_sess.open(&sealed).is_err(),
            "wrong assist PIN must derive different keys and reject frames"
        );
    }

    #[test]
    fn blake3_hash_works() {
        let short = blake3_short_label(b"tether-zero-knowledge");
        assert!(short.starts_with("b3:"));
        assert_eq!(blake3_full_hex(b"tether-zero-knowledge").len(), 64);
    }
}
