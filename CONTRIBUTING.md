# Contributing to Tether.

感谢你关注并参与 `Tether.` 的开源建设！

## 开发环境准备

- **Rust**：1.80+（带 `cargo` 与 `rustfmt` / `clippy`）
- **Node.js**：20+
- **Android 交叉编译（可选）**：Android SDK API 36 + NDK 29 + `rustup target add aarch64-linux-android`

## 常用本地校验命令

```bash
# 运行全部 Rust 单元测试（密码学 / 线协议 / 引擎 / 控制面与盲中继）
cargo test --workspace

# 前端 TypeScript 类型检查与构建
npm install
npm run build
```

## 核心设计红线（请务必遵守）

1. **零知识安全边界**：严禁任何代码路径将本机 `Ed25519` / `X25519` 私钥、会话对称密钥或未加密业务载荷上传至 `tether-server` 或写入明文日志。
2. **极简视觉克制**：UI 严格遵循 `src/styles/theme.css` 的哑光曜石黑配色与克制语义色点（`#8FB67A` 直连 / `#D69A5E` 中继），避免引入花哨渐变或冗余导航栏。
3. **原生优先**：桌面端与移动端核心引擎均通过 Tauri v2 进程内 IPC 直接运行，不强依赖外部浏览器或中心化云服务。

## 提交 PR 流程

1. Fork 本仓库并基于 `main` 创建特性分支（如 `feat/dxgi-capture` 或 `fix/tun-routing`）。
2. 确保 `cargo test --workspace` 与 `npm run build` 全部通过。
3. 提交清晰简洁的 Pull Request，附上变更说明与实测验证步骤。
