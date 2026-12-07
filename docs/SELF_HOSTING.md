# Tether. 自托管部署指南（Server + NAS Docker）

`Tether.` 支持 100% 开源自托管。自建服务端仅需一台极低配置的轻量云主机（1C1G 即可），单二进制同时提供 **控制面协调服 + 零知盲中继 + UDP STUN 反射器**，且在 `--unlimited` 模式下不限设备数量。

---

## 1. 防火墙需放行的端口

在你的自托管云服务器安全组 / 防火墙放行以下 2 个端口即可：

| 端口 | 协议 | 用途 |
| :--- | :--- | :--- |
| `9440` | TCP | HTTP 协调 API（`/api/v1/*`）与 WebSocket 零知盲中继（`/ws/relay`） |
| `9441` | UDP | 轻量 STUN 外网端点探测反射器（用于 NAT 打洞直连） |

> 生产环境建议在 `9440` 前套一层 Caddy / Nginx TLS 反向代理（开启 WebSocket 升级头 `Upgrade` / `Connection`），客户端填写 `https://your-domain.com`。

---

## 2. Docker Compose 一键部署服务端

```bash
git clone https://github.com/Im-Midi/tether.git
cd tether/deploy
docker compose up -d tether-server
```

查看运行日志与零知统计接口：

```bash
docker compose logs -f tether-server
curl http://127.0.0.1:9440/api/v1/health
```

或直接使用编译好的单二进制启动：

```bash
./tether-server \
  --bind 0.0.0.0:9440 \
  --stun-port 9441 \
  --data-dir /var/lib/tether-server \
  --unlimited
```

---

## 3. 群晖 / 飞牛 NAS 接入（`tetherd` 无头节点）

在家里 NAS 上运行 `tetherd`，即可把 NAS 无感加入你的加密私网（无需公网 IP、无需路由器端口映射）：

```yaml
services:
  tetherd-nas:
    build:
      context: ..
      dockerfile: deploy/Dockerfile
    network_mode: host
    command:
      - "--name"
      - "群晖 NAS DS923+"
      - "--hostname"
      - "synology-nas"
      - "--platform"
      - "nas"
      - "--group"
      - "home"
      - "--coord-url"
      - "http://<你的自托管服务器地址>:9440"
      - "--data-dir"
      - "/var/lib/tether"
      - "--p2p-bind"
      - "0.0.0.0:51820"
    volumes:
      - ./data/nas:/var/lib/tether
    restart: unless-stopped
```

`tetherd` 首次启动会在 `/var/lib/tether` 本地生成设备密钥对并自动注册到你的协调服，随后你的 Windows 和 Android 客户端即可在 `Home · 家里` 分组中直接看到该 NAS 并一键映射 DSM `:5000` 或打开加密终端。

---

## 4. 客户端切换至自托管服务器

1. 打开 **Tether. Windows 或 Android 原生客户端**；
2. 点击左侧微缩导轨中的 **盾牌图标（密钥保险库与协调服设置）**；
3. 将协调服地址修改为你的自托管地址（例如 `http://your-server-ip:9440` 或 `https://tether.example.com`）并保存；
4. 客户端将立即使用本机原有硬件锁定私钥向新协调服同步设备拓扑。
