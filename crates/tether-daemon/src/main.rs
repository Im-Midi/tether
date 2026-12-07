use axum::{response::Html, routing::get, Router};
use std::net::SocketAddr;
use std::path::PathBuf;
use tether_engine::{serve_ui_bridge, EngineConfig, TetherEngine};
use tether_protocol::PortServiceDescriptor;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut account = "lin@tether.id".to_string();
    let mut group_id = "home".to_string();
    let mut name = "Tether Node".to_string();
    let mut hostname = "tether-node".to_string();
    let mut platform = if cfg!(windows) { "windows" } else { "linux" }.to_string();
    let mut os_label = if cfg!(windows) {
        "Windows 11 · Tether Rust Engine".to_string()
    } else {
        "Linux · tetherd".to_string()
    };
    let mut summary = "实时端到端加密节点 · 私钥锁定本机 · 支持控屏、终端、闪传与端口隧道".to_string();
    let mut coord_url = "http://127.0.0.1:9440".to_string();
    let mut data_dir = PathBuf::from(".runtime/node-default");
    let mut p2p_bind = "127.0.0.1:0".to_string();
    let mut bridge_port: Option<u16> = None;
    let mut demo_http_port: Option<u16> = None;
    let mut allow_remote_input = false;
    let mut prefer_relay_first = false;
    let mut tags: Vec<String> = vec!["#live".to_string(), "#e2ee".to_string()];

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--account" if i + 1 < args.len() => {
                account = args[i + 1].clone();
                i += 2;
            }
            "--group" if i + 1 < args.len() => {
                group_id = args[i + 1].clone();
                i += 2;
            }
            "--name" if i + 1 < args.len() => {
                name = args[i + 1].clone();
                i += 2;
            }
            "--hostname" if i + 1 < args.len() => {
                hostname = args[i + 1].clone();
                i += 2;
            }
            "--platform" if i + 1 < args.len() => {
                platform = args[i + 1].clone();
                i += 2;
            }
            "--os-label" if i + 1 < args.len() => {
                os_label = args[i + 1].clone();
                i += 2;
            }
            "--summary" if i + 1 < args.len() => {
                summary = args[i + 1].clone();
                i += 2;
            }
            "--coord-url" if i + 1 < args.len() => {
                coord_url = args[i + 1].clone();
                i += 2;
            }
            "--data-dir" if i + 1 < args.len() => {
                data_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--p2p-bind" if i + 1 < args.len() => {
                p2p_bind = args[i + 1].clone();
                i += 2;
            }
            "--bridge-port" if i + 1 < args.len() => {
                bridge_port = args[i + 1].parse().ok();
                i += 2;
            }
            "--demo-http-port" if i + 1 < args.len() => {
                demo_http_port = args[i + 1].parse().ok();
                i += 2;
            }
            "--tag" if i + 1 < args.len() => {
                tags.push(args[i + 1].clone());
                i += 2;
            }
            "--allow-input" => {
                allow_remote_input = true;
                i += 1;
            }
            "--prefer-relay" => {
                prefer_relay_first = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    let mut services = Vec::new();
    if let Some(http_port) = demo_http_port {
        services.push(PortServiceDescriptor {
            id: format!("live-svc-{hostname}-{http_port}"),
            name: format!("{name} · 内网 Web 控制台"),
            protocol: "http".to_string(),
            remote_port: http_port,
            local_port: http_port + 10000,
        });

        let host_label = name.clone();
        let hname = hostname.clone();
        tokio::spawn(async move {
            let html = format!(
                r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><title>{host_label} — 内网控制台</title>
<style>body{{margin:0;background:#111214;color:#eceef2;font-family:Inter,system-ui,sans-serif;display:grid;place-items:center;height:100vh}}
.card{{background:#1b1c20;border:1px solid rgba(255,255,255,.08);border-radius:14px;padding:28px 32px;max-width:480px}}
.badge{{color:#8fb67a;font-family:monospace;font-size:12px}} h1{{font-size:18px;margin:10px 0 8px}} p{{color:#8e929b;font-size:13px;line-height:1.6}}</style></head>
<body><div class="card"><div class="badge">● TETHER E2EE PORT TUNNEL ACTIVE</div>
<h1>{host_label} ({hname})</h1>
<p>你正在通过 <strong>ChaCha20-Poly1305 端到端加密私网端口隧道</strong> 直接访问此内网 Web 服务（远端端口 :{http_port}），全程无需公网 IP、无需路由器端口映射。</p></div></body></html>"#
            );
            let app = Router::new().route("/", get(move || async move { Html(html.clone()) }));
            let addr: SocketAddr = format!("127.0.0.1:{http_port}").parse().unwrap();
            if let Ok(listener) = tokio::net::TcpListener::bind(addr).await {
                println!("[tetherd] Private LAN service listening on http://{addr} (tunnelable over E2EE)");
                let _ = axum::serve(listener, app).await;
            }
        });
    }

    let cfg = EngineConfig {
        account_email: account,
        group_id,
        name: name.clone(),
        hostname: hostname.clone(),
        platform,
        os_label,
        summary,
        tags,
        coord_url,
        data_dir,
        p2p_bind,
        allow_remote_input,
        supports_desktop: true,
        supports_terminal: true,
        services,
        prefer_relay_first,
    };

    let engine = TetherEngine::start(cfg)
        .await
        .expect("start TetherEngine");

    println!(
        "[tetherd] Node '{}' ({}) started | Fingerprint: {} | Assist: {} (PIN: {})",
        name,
        hostname,
        engine.identity.fingerprint(),
        engine.assist_code,
        engine.assist_pin
    );

    if let Some(bport) = bridge_port {
        serve_ui_bridge(engine, bport)
            .await
            .expect("serve local UI bridge");
    } else {
        tokio::signal::ctrl_c().await.ok();
    }
}
