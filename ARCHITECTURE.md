# Tether. — 极简异地加密私网与统一远控架构蓝图

> **产品定位**：融合 **Tailscale 式零配置加密私网（Mesh VPN）** 与 **RustDesk 式端到端远程控制** 的开源跨平台极简桌面工具。
>
> - **免公网 IP / 免端口映射 / 免配路由器**：登录即自动加入同一加密私网，家里 NAS、公司电脑、云服务器像在同一个局域网里。
> - **点对点直连不绕路，私钥永不出本机**：全链路基于 `Ed25519 + X25519 + Noise_IK + ChaCha20-Poly1305`，协调服务器与盲中继服务器对任何数据载荷均完全零知（0 Bytes 明文可见）。
> - **双模式网络栈**：默认 **免驱动应用层加密直连**（零弹窗、零虚拟网卡安装负担，开箱即控屏/终端/传文件/一键本地端口直达）；按需一键开启 **全局虚拟局域网模式（TUN `100.64.0.0/10`）** 供系统原生 SMB / RDP / 任意工具无感直连。
> - **全平台覆盖 & 个人 100 台免费**：基于 Tauri v2（Rust 核心 + 极简 React UI）与无头守护进程 `tetherd`（Linux / 群晖 / 飞牛 NAS Docker），个人免费层支持 100 台设备，并支持 100% 开源自托管。

---

## 1. 三平面系统拓扑（System Topology）

系统解耦为三个独立平面，确保**控制与数据彻底隔离**、**信任最小化**：

```mermaid
flowchart TB
    subgraph ControlPlane["控制面 Control Plane (tether-coord)"]
        Auth["账号鉴权 OAuth / Passkey / Magic Link<br/>个人免费配额校验 (<= 100 Devices)"]
        PeerDir["PeerMap 拓扑分发<br/>仅存设备公钥 + 加密端点信封"]
        Auth --> PeerDir
    end

    subgraph RelayPlane["零知盲中继平面 Blind Relay (tether-relay)"]
        DERP["DERP-like QUIC / WSS 盲转发节点<br/>仅凭 32B DestPubKey 转发<br/>内层密文不可解密 (0B 可见)"]
    end

    subgraph DataPlane["数据面 Data Plane (tether-core Rust Engine)"]
        DevA["本地设备 A (Windows / macOS)<br/>本机 DPAPI/Keychain 私钥"]
        DevNAS["家里群晖 NAS (tetherd Docker)<br/>100.64.0.2 · DSM :5000 / SMB :445"]
        DevWork["公司主力机 (Windows Tauri)<br/>100.64.0.12 · 4K 控屏 / 终端"]
        DevCloud["云服务器 (tetherd Linux)<br/>100.64.0.31 · SSH / Docker"]
    end

    DevA -. "HTTPS/TLS 仅同步公钥与签名 PeerMap" .-> PeerDir
    DevNAS -. "仅同步公钥" .-> PeerDir
    DevWork -. "仅同步公钥" .-> PeerDir
    DevCloud -. "仅同步公钥" .-> PeerDir

    DevA <== "首选: P2P 直连 (UDP/QUIC + Noise_IK E2EE)" ==> DevNAS
    DevA <== "首选: P2P 直连 (UDP/QUIC + Noise_IK E2EE)" ==> DevCloud
    DevA <-. "对称 NAT 兜底: 端到端加密盲中继" .-> DERP
    DERP <-. "原样转发密文帧，后台异步热切直连" .-> DevWork
```

### 1.1 控制面（`tether-coord`）
- **职责极简**：账号登录（OAuth2 / Passkey / 邮箱 Magic Link）、设备公钥注册、个人 100 台设备配额校验、基于长连接（SSE / HTTP2 Stream）增量推送经过签名的 `PeerMap` 拓扑变更、以及交换加密后的候选 NAT 端点（STUN/ICE Endpoint Envelope）。
- **零信任边界**：协调服务器**从未接收过**任何设备的私钥或业务会话密钥；即使数据库泄露，攻击者只能看到公开密钥，无法解密或伪造任何节点间流量。
- **自托管友好**：单二进制 Go/Rust + SQLite（或 PostgreSQL），支持客户端在“密钥保险箱”中一键切换自建协调服地址，个人与团队均无设备上限限制。

### 1.2 数据面（`tether-core` Rust 引擎）
- 桌面端内嵌于 **Tauri v2** Rust 进程；NAS 与 Linux 云服务器通过无头单文件守护进程 **`tetherd`** 运行（内存占用 < 25 MB，单行脚本或 Docker 一键拉起）。
- 同一引擎承载 **Mode A（免驱动加密隧道）** 与 **Mode B（虚拟网卡 TUN）**，共享同一套密钥体系、NAT 穿透引擎和链路调度器。

### 1.3 零知盲中继平面（`tether-relay`）
- 灵感源自 Tailscale DERP + WireGuard 加密封装，基于 HTTP/3 QUIC 或 WebSocket over TLS 443（可穿透绝大多数仅放行 443 端口的企业防火墙）。
- **盲转发协议**：帧头仅包含 `[32-byte Target NodePubKey][16-byte Nonce / ConnID]`，载荷全部为端到端 `ChaCha20-Poly1305` 密文。中继节点无私钥、无明文解析能力，且不做任何持久化落盘。

---

## 2. 零知识密码学与密钥流（Zero-Knowledge Key Hierarchy）

```mermaid
sequenceDiagram
    autonumber
    participant A as 本地设备 A (私钥锁定于 DPAPI/Keychain)
    participant C as 协调服 tether-coord (仅见公钥)
    participant R as 盲中继 tether-relay (仅见密文)
    participant B as 远端设备 B (NAS / 公司电脑)

    Note over A: 首次启动本地生成 Ed25519 身份键 + X25519 静态密钥<br/>私钥写入系统硬件安全区，永不离开本机
    A->>C: 注册公钥 Pub_A + 设备元数据 (签名证明私钥持有)
    C-->>A: 返回同账号 PeerMap (含 Pub_B 及签名证书)

    Note over A,B: 1) 快速建连 (<150ms)：通过 Relay 立即发起 Noise_IK 握手
    A->>R: Frame(To=Pub_B, Noise_IK Init [e_A, s_A 加密载荷])
    R->>B: 盲转发 Frame (无法解密载荷)
    B->>R: Frame(To=Pub_A, Noise_IK Resp [e_B, 双向认证])
    R->>A: 盲转发 Frame -> 双方派生前向安全会话密钥 (ChaCha20-Poly1305)

    Note over A,B: 2) 并行打洞与热迁移 (Zero-Drop Path Upgrade)
    par STUN / 局域网 mDNS / 生日悖论端口预测
        A-->>B: 直接发送加密 QUIC PATH_CHALLENGE (UDP)
        B-->>A: 返回加密 QUIC PATH_RESPONSE (UDP)
    end
    Note over A,B: QUIC 连接迁移至 P2P Direct 直连，中继通道自动静默回收
```

### 2.1 密钥分层设计
1. **设备身份密钥（Identity Key, `Ed25519`）**：用于向协调服证明身份及对本机公布的端点信息签名；私钥存储于：
   - Windows：DPAPI + Credential Manager（可选绑定 TPM）
   - macOS：Keychain Services (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`)
   - Linux / NAS：Secret Service（libsecret）或 `0600` 权限系统机器密钥加密文件
2. **节点静态传输密钥（Node Key, `X25519`）**：用于 `Noise_IK`（免驱动 QUIC 通道）与 WireGuard（TUN 虚拟局域网通道）的点对点双向认证密钥协商。
3. **前向安全会话密钥（Ephemeral Session Keys）**：每次连接生成临时 `X25519` 密钥对，通过 `HKDF-SHA256` 派生双向独立的 `ChaCha20-Poly1305` 对称密钥，每 2 分钟或每传输 2 GiB 自动轮换（Rekey），确保历史密文不可逆向破解。
4. **临时协助模式（RustDesk-like Ad-Hoc Assist）**：当需要远程协助非本人账号下的朋友电脑时，被控端生成 **9 位临时协助 ID + 6 位动态密码**，双方通过 **SPAKE2+（口令认证密钥协商）** 直接派生端到端加密密钥，同样保证中继服务器不可见内容，会话结束密钥立即销毁。

---

## 3. NAT 穿透与 P2P 直连引擎

为了实现“不用公网 IP、不用开端口、不用配路由器”，`tether-p2p` 采用四级并行发现 + 秒级热切换策略：

1. **Tier 0 — 同局域网直发现（< 1 ms）**：通过 mDNS (`_tether._udp.local`) 与私有子网 UDP 广播探测，若手机/笔记本与群晖 NAS 同处家庭 Wi-Fi，自动走局域网千兆/万兆直连，不经任何外网。
2. **Tier 1 — IPv6 直连**：双端均具备公网 IPv6 时直接走加密 UDPv6，免除 NAT 开销。
3. **Tier 2 — 全锥/受限锥 NAT 打洞**：通过多地轻量 STUN 服务器（RFC 8489）感知外网映射端口，配合 UPnP / NAT-PMP / PCP，双方依据协调服下发的加密候选列表并发发送探测包打穿防火墙。
4. **Tier 3 — 对称型 NAT 生日悖论打洞（Hard NAT Traversal）**：针对企业双层 NAT / 移动蜂窝网，参照 Tailscale 策略在预测端口窗口内发射 256 个低 TTL / 随机端口探测包，利用生日悖论显著提高跨对称 NAT 直连成功率。
5. **Tier 4 — 零延迟首包 + 盲中继兜底**：用户点击“控屏”或“连接”时，**无需等待打洞超时**——首包立即经 `tether-relay` 加密建立会话（< 150 ms 见画面），后台异步完成 P2P 打洞后通过 QUIC Connection Migration 无感热切至点对点直连，画面与终端零中断。

---

## 4. 双模式网络栈设计（Dual-Mode Networking）

这是本方案兼顾“开箱极简”与“完整局域网体验”的核心架构：

### 4.1 Mode A：免驱动应用层加密直连（默认模式）
无需管理员权限、无需安装虚拟网卡驱动、无系统网络弹窗。基于 `quinn`（Rust QUIC）在单条端到端加密连接上多路复用四类业务通道：

| 逻辑通道 | 传输语义 | 技术实现 | 典型场景 |
| :--- | :--- | :--- | :--- |
| **Remote Desktop 视频流** | QUIC Unreliable Datagram (零队头阻塞) | Windows `DXGI Desktop Duplication` / macOS `ScreenCaptureKit` / Linux `PipeWire` → 硬件编解码 `H.265 / AV1` (NVENC / VideoToolbox / VA-API / 软解兜底) | 4K 60fps 流畅控屏，弱网自动丢旧帧保低延迟 |
| **输入 / 剪贴板 / 音频** | QUIC Reliable Bi-Stream | 键鼠事件注入 (`SendInput` / `CGEvent` / `uinput`)、双向剪贴板同步、Opus 48kHz 音频、隐私黑屏控制 | 零延迟键鼠操作、Ctrl+Alt+Del 注入、远程办公 |
| **加密 SSH / 原生 PTY** | QUIC Reliable Bi-Stream | Rust `portable-pty` 直接绑定目标机 Shell（Bash/Zsh/PowerShell），**云服务器甚至无需公网开放 22 端口** | 一键打开 NAS 或阿里云终端 |
| **P2P 文件闪传** | 多路并发 Reliable Streams | 4 MiB 分块并发传输 + `BLAKE3` 哈希完整性校验 + 断点续传 + 拖拽投送 | 局域网/跨城点对点满速传大文件 |
| **一键本地端口直达** | QUIC Stream ↔ Local TCP Listener | 将远端任意内网端口（如群晖 DSM `:5000`、Docker `:8080`、MySQL `:3306`）映射至本机 `127.0.0.1:<local_port>` | 零配置打开家里 NAS 网页管理后台 |

### 4.2 Mode B：全局虚拟局域网模式（按需一键开启 `TUN`）
当用户希望直接使用 Windows 资源管理器访问 `\\100.64.0.2\media`（SMB 挂载 NAS 盘）、使用系统原生 RDP、或者让浏览器/IDE/数据库客户端直接访问虚拟内网 IP 时，在右侧抽屉一键开启：
- 加载用户态 WireGuard 协议栈（`boringtun`）与系统轻量虚拟网卡（Windows `wintun.dll`、macOS `utun`、Linux `/dev/net/tun`）。
- 自动配置确定性 CGNAT 私有网段 **`100.64.0.0/10`**（RFC 6598，不与家庭 `192.168.x.x` 或公司 `10.x.x.x` 冲突）。
- 启用内置 **MagicDNS**（如 `nas.tether.lan`、`office-pc.tether.lan`）与 **子网路由（Subnet Router）**（让家里一台挂着 `tetherd` 的 NAS 或软路由转发整个 `192.168.31.0/24` 家庭内网，连没装客户端的路由器后台和摄像头也能访问）。

---

## 5. 实际工程结构与交付状态

### 5.1 Rust Workspace + Tauri v2 目录结构

```text
tether/
├── README.md                     # 开源项目主文档与快速开始
├── ARCHITECTURE.md               # 本文档（三平面系统与零知识密码学蓝图）
├── LICENSE                       # MIT 开源协议
├── Cargo.toml                    # Rust Workspace 根清单（6 个成员 Crate）
├── src/                          # React + TypeScript 极简哑光曜石黑 UI（桌面 + Android 触控适配）
│   ├── types/mesh.ts             # 前后端统一领域模型（映射 Rust serde DTO）
│   ├── styles/theme.css          # 哑光曜石黑设计令牌与移动端响应式规则
│   ├── utils/liveEngine.ts       # 纯 Tauri v2 进程内 Native IPC 桥接
│   └── components/               # 左侧微缩导轨 / 分组卡片 / 零知透视 / 双模抽屉 / 控屏与终端
├── src-tauri/                    # Tauri v2 原生宿主（Windows x64 + Android ARM64）
│   ├── tauri.conf.json           # 无边框暗色桌面窗口与 NSIS 中文向导配置
│   ├── src/lib.rs                # 进程内 IPC Commands & Events（直接托管 tether-engine）
│   └── gen/android/              # Android 原生 Gradle 工程与多密度图标
├── crates/
│   ├── tether-crypto/            # Ed25519 / X25519 / Noise_IK / HKDF / ChaCha20-Poly1305 / BLAKE3 / DPAPI & FBE 密钥库
│   ├── tether-protocol/          # 线协议 DTO、TR01 盲中继二进制信封与多路复用 InnerFrame
│   ├── tether-engine/            # P2P 直连 + 盲中继双通道、FIFO 帧路由、GDI 屏幕流、加密 Shell、端口隧道、BLAKE3 闪传、Wintun 检测
│   └── tether-daemon/            # 无头守护进程 tetherd（群晖 / 飞牛 NAS 与 Linux 服务器）
├── server/
│   └── tether-server/            # 单二进制 Axum 协调服（<=100 配额 / --unlimited）+ 零知盲中继 + UDP STUN 反射器
├── deploy/                       # Dockerfile & docker-compose.yml 自托管编排
└── docs/                         # 自托管部署文档、界面截图与社区发布文章
```

### 5.2 当前实现与验证里程碑（`v0.1.0`）
- **核心密码学与协议闭环**：`tether-crypto`、`tether-protocol` 与 `tether-server` 单元测试全绿，完整验证本地密钥库加密落盘、端到端密文握手与盲中继 `0 Bytes` 明文边界。
- **P2P 与盲中继数据面实机验证**：双节点实机跑通加密终端命令执行、有序 FIFO 本地 TCP 端口隧道、Win32 GDI 桌面帧流捕获与 `BLAKE3` 文件直传验签。
- **原生双端正式构建**：输出 Windows 独立便携客户端、NSIS 中文安装包、无头 `tetherd` / `tether-server` 以及 Android ARM64 `v2/v3` 验签 APK，全程零 Web 套壳依赖。
