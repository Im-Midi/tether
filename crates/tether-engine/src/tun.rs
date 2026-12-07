use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    DriverlessTunnel,
    VirtualLanTun,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunStatus {
    pub mode: NetworkMode,
    pub magic_dns_enabled: bool,
    pub virtual_ip: String,
    pub wintun_dll_present: bool,
    pub status_summary: String,
}

pub fn detect_wintun_driver() -> bool {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("wintun.dll").exists() {
                    return true;
                }
            }
        }
        Path::new(r"C:\Windows\System32\wintun.dll").exists()
    }
    #[cfg(not(windows))]
    {
        Path::new("/dev/net/tun").exists()
    }
}

pub fn build_tun_status(mode: NetworkMode, magic_dns: bool, virtual_ip: &str) -> TunStatus {
    let wintun_dll_present = detect_wintun_driver();
    let status_summary = match mode {
        NetworkMode::DriverlessTunnel => {
            "免驱动应用层加密直连（零网卡弹窗 · 用户态 E2EE 多路复用）".to_string()
        }
        NetworkMode::VirtualLanTun => {
            if wintun_dll_present {
                format!("虚拟局域网 TUN 已就绪 ({virtual_ip} · 驱动已检测到)")
            } else {
                format!(
                    "虚拟局域网模式已启用 ({virtual_ip} · 用户态端口代理兼容，放入 wintun.dll 可接管全局内核路由)"
                )
            }
        }
    };
    TunStatus {
        mode,
        magic_dns_enabled: magic_dns,
        virtual_ip: virtual_ip.to_string(),
        wintun_dll_present,
        status_summary,
    }
}
