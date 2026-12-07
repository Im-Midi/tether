<div align="center">
  <img src="docs/images/logo-desktop.png" width="112" alt="Tether. Logo" />
  <h1>Tether.</h1>
  <p><strong>不用公网 IP · 不用开端口 · 不用配路由器 —— 登录即组网的极简开源端到端加密私网与统一远控</strong></p>
  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-8fb67a?style=flat-square" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Rust-2021%20Workspace-eceef2?style=flat-square" alt="Rust" />
    <img src="https://img.shields.io/badge/Client-Tauri%20v2%20Native-8fb67a?style=flat-square" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Android%20%7C%20NAS%2FLinux-eceef2?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/Crypto-X25519%20%2B%20ChaCha20--Poly1305-8fb67a?style=flat-square" alt="E2EE" />
  </p>
</div>

---

想连家里的群晖 / 飞牛 NAS、公司的办公电脑、或者云上的 Linux 服务器，第一反应是不是又要折腾 **公网 IP、端口映射、路由器设置、防火墙放行**？

**`Tether.`** 把 **Tailscale 式零配置加密私网（Mesh Private LAN）** 与 **RustDesk 式点对点远程控制** 融进一个极简哑光曜石黑原生客户端里：

- **登录即组网**：所有设备自动进入同一张 `100.64.0.0/10` 加密私网，像在同一个局域网里一样互访。
- **点对点直连不绕路，私钥永不出本机**：全链路基于 `Ed25519 + X25519 (Noise_IK) + ChaCha20-Poly1305` 端到端加密；私钥通过 **Windows DPAPI** / **Android FBE 私有沙箱** 硬件锁死在本机，协调服与盲中继服务器对数据内容 **0 Bytes 明文可见**。
- **双模式网络栈**：默认 **免驱动应用层加密直连**（零管理员弹窗、零虚拟网卡安装负担）；按需一键开启 **全局虚拟局域网（TUN `100.64.x.x`）**，原生资源管理器 SMB、RDP 与任意客户端直接访问。
- **组网与远控合一**：沉浸式 60FPS 远程控屏、免开公网 22 端口的加密 SSH/PTY 终端、`BLAKE3` 逐块验签满速 P2P 文件闪传、一键内网 TCP 端口直达、以及面向亲友临时协助的 **9 位协助码（SPAKE2+）**。
- **原生覆盖 · 个人 100 台设备以内免费**：提供纯原生 **Windows 客户端（安装包 / 便携版）**、**Android 原生 APK** 与无头 **NAS / Linux 守护进程 `tetherd`**，100% 开源可单二进制自托管（自托管无设备上限）。

---

## 界面预览

### 1. 登录即组网 · 加密私网设备矩阵
家里 NAS、公司主机、云服务器按分组一目了然，实时透视 `P2P 直连` / `加密中继` 延迟与 `100.64.x.x` 地址。

![Tether. 加密私网设备矩阵](docs/images/ui-matrix.png)

### 2. 零知识端到端加密链路透视 & 双模式网络栈
点击任意链路状态即可透视 `X25519 + ChaCha20-Poly1305` 密钥指纹与 `0 Bytes` 盲中继明文证明，并在右侧抽屉自由切换「免驱动加密直连」与「全局虚拟局域网 TUN」。

![零知识加密透视与双模式网络栈](docs/images/ui-e2ee-tun.png)

### 3. 一键沉浸式 60FPS 远程控屏 & 免 22 端口加密终端
同一条端到端加密通道直接承载远程桌面（多屏切换、原画 4:4:4、双向剪贴板、隐私黑屏）与远程加密 Shell，云服务器可直接彻底关闭公网 22 端口。

![远程桌面与加密终端](docs/images/ui-remote-control.png)

### 4. Windows & Android 原生双端覆盖
告别臃肿网页套壳，针对 Windows 桌面键鼠与 Android 移动端触控独立优化交互，搭配极简双环互锁品牌图标。

![Windows 与 Android 原生双端](docs/images/ui-platforms.png)

---

## 快速开始

### 方式一：直接下载预编译包（推荐）

前往本项目 [GitHub Releases](https://github.com/Im-Midi/tether/releases) 下载对应平台成品：

| 平台 | 文件 | 说明 |
| :--- | :--- | :--- |
| **Windows 安装包** | `Tether_0.1.0_x64-setup.exe` | NSIS 中文图形安装向导（带专属安装图标） |
| **Windows 便携版** | `Tether-Windows-Portable.exe` | 单文件绿色免安装原生客户端 |
| **Android 手机端** | `Tether_0.1.0_android_arm64.apk` | ARM64 正式签名原生客户端 |
| **产品宣传片** | `Tether_Product_Promo_1080p.mp4` | 30 秒 1080p 界面与功能演示短片 |

### 方式二：Docker 一键部署开源自托管协调服 & NAS 节点

自托管协调服 + 零知盲中继仅需单个无状态二进制（`tether-server`），附带 `--unlimited` 参数完全解除设备数限制：

```bash
git clone https://github.com/Im-Midi/tether.git
cd tether/deploy
docker compose up -d
```

- 协调 API & 零知 WebSocket 盲中继：`9440/tcp`
- 轻量 UDP STUN 反射打洞端口：`9441/udp`

详细部署教程（含群晖 / 飞牛 NAS 挂接与客户端切换自托管地址）请参阅 [docs/SELF_HOSTING.md](docs/SELF_HOSTING.md)。

### 方式三：从源码编译

前置环境：`Rust 1.80+`、`Node.js 20+`（构建 Android 另需 Android SDK & NDK）。

```bash
# 1. 安装前端依赖
npm install

# 2. 运行全工作区加密、协议、服务端与引擎单元测试
cargo test --workspace

# 3. 构建 Windows 原生 Release 客户端与 NSIS 安装包
npx tauri build

# 4. 构建 Android ARM64 原生 APK
npx tauri android build --apk
```

---

## 代码仓库结构

整个项目采用 **Rust Workspace + Tauri v2** 统一架构，密码学、协议帧、引擎内核与服务端完全解耦：

| 模块 | 职责说明 |
| :--- | :--- |
| [`crates/tether-crypto`](crates/tether-crypto) | `Ed25519` 身份、`X25519` 三重 DH `Noise_IK` 握手、`HKDF-SHA256`、`ChaCha20-Poly1305` AEAD、`BLAKE3` 哈希、9 位协助码 PSK 派生、Win32 DPAPI / Android FBE 本机密钥保险库 |
| [`crates/tether-protocol`](crates/tether-protocol) | 线协议 DTO、二进制零知中继信封 `RelayEnvelope`（`TR01` 魔数 + 双端 32B 公钥 + AEAD 密文）、多路复用内部帧 `InnerFrame` |
| [`crates/tether-engine`](crates/tether-engine) | P2P 直连 TCP + 零知盲中继 WebSocket 双通道调度、FIFO 有序帧路由、Win32 GDI 桌面采集与受控 `SendInput`、状态化加密终端、Wintun 检测、本地 TCP 端口隧道与 BLAKE3 文件直传 |
| [`crates/tether-daemon`](crates/tether-daemon) | 面向群晖 / 飞牛 NAS 与 Linux 云服务器的无头单二进制守护进程 `tetherd` |
| [`server/tether-server`](server/tether-server) | Axum 控制面（`/api/v1/register`、`/api/v1/peermap`、`/api/v1/assist/:code`，默认个人 100 台配额 + `--unlimited`）+ 零知盲中继 (`/ws/relay`) + UDP STUN 反射器 |
| [`src-tauri`](src-tauri) | Tauri v2 原生宿主（Windows + Android），通过进程内 Native IPC 直接驱动 `tether-engine` |
| [`src`](src) | React + TypeScript 极简哑光曜石黑交互界面（适配桌面无边框窗口与 Android 移动端单列触控） |
| [`deploy`](deploy) | `Dockerfile` 与 `docker-compose.yml` 自托管编排 |

更多三平面拓扑与零知识密钥流详解，请参阅 [ARCHITECTURE.md](ARCHITECTURE.md)。

---

## 安全模型声明

1. **私钥永不出本机**：设备首次启动在本地生成 `Ed25519` 与 `X25519` 密钥对，Windows 下经 Win32 `CryptProtectData` (DPAPI) 绑定当前用户与硬件封存，Android 下封存于系统 FBE 应用私有沙箱，绝不上传至任何服务器。
2. **中继完全盲转发**：当严格对称 NAT 或企业防火墙禁用 UDP 触发盲中继兜底时，中继服务器仅读取 32 字节源/目的公钥完成路由转发，无法解密内层 `ChaCha20-Poly1305` 载荷（`plaintext_bytes_visible = 0`）。
3. **100% 开源可审计**：控制面、中继面与客户端核心代码全部开源于本仓库，欢迎安全审计与 PR（详见 [CONTRIBUTING.md](CONTRIBUTING.md)）。

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。欢迎 Star、Issue 与 Pull Request！
