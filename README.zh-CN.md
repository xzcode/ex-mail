# EX Mail

<img src="assets/ex-brand/icon.png" width="80" height="80" alt="EX Mail logo" />

[English](README.md)

本地优先、开源、跨平台邮件聚合客户端。直接连接邮箱服务商，不要求注册 EX Mail 账号。

## 下载

[EX Mail v0.1.1 修复预览版](https://github.com/xzcode/ex-mail/releases/tag/v0.1.1) 已发布 Linux 安装包；[v0.1.0 预览版](https://github.com/xzcode/ex-mail/releases/tag/v0.1.0) 仍可下载。

| 平台 | 安装包 | 验证情况 |
| --- | --- | --- |
| Windows x64（0.1.0） | [EXE](https://github.com/xzcode/ex-mail/releases/download/v0.1.0/Mail-EX-0.1.0-windows-x64.exe) | 原生 CI 构建、核心测试通过 |
| Linux x86-64（0.1.1） | [DEB](https://github.com/xzcode/ex-mail/releases/download/v0.1.1/Mail-EX-0.1.1-linux-x86_64.deb) | 优化编译、解包启动、IPC 和草稿关闭回归通过 |
| macOS ARM64 / Intel | 待补充 | DMG 最终签名验收未完成 |

[0.1.1 SHA-256 校验文件](https://github.com/xzcode/ex-mail/releases/download/v0.1.1/SHA256SUMS.txt) · [0.1.1 构建清单](https://github.com/xzcode/ex-mail/releases/download/v0.1.1/build-manifest.json)

本版本为预览版，建议先使用测试邮箱。Windows 安装包没有 Authenticode 正式签名。

## 功能

目前包含多账号、TLS IMAP/SMTP/POP3、统一收件箱、文件夹同步、星标与已读、邮件移动、HTML 安全阅读、附件、富文本、签名、草稿、OAuth 授权实现、全文搜索、批量操作、保存搜索、自动分类、联系人、模板、持久化发件箱、定时发送、EML/MBOX/CSV/JSON 导入导出、备份恢复、存储维护、本地日历、ICS、CalDAV 只读同步、会议邀请和回复草稿、提醒与通知实现。M9 增加独立撰写／阅读窗口、全局设置和更多主题。

发布源码 `21f26bf`：Linux 优化版安装包启动、17 项核心测试及 2 项本机 TLS 联调通过；Windows 原生构建成功。三个托管平台核心测试通过。macOS 最终签名验收、真实服务商、完整桌面交互和系统通知展示尚未验收。详情见 [M9 说明](docs/M9.md) 和 [验证记录](docs/BUILD_EVIDENCE.md)。

开发环境：Node.js 22+、当前稳定版 Rust、Tauri 2 系统依赖。运行 `npm ci`、`npm run build`、`npm run tauri dev`；独立核心测试：`cargo test --manifest-path core/Cargo.toml`。

[产品规范](docs/PRODUCT.md) · [架构](docs/ARCHITECTURE.md) · [路线图](docs/ROADMAP.md) · [交接](docs/HANDOFF.md)

## 移动端开发

Android、iOS 与桌面端共用 Rust/Tauri/Vue 项目，已建立移动端入口、手机单栏界面、原生文档导入，以及 Android 附件保存、系统分享与文档导出源码；iOS 导出及分享、移动端 OAuth 仍待完善。Android ARM64 调试包已构建并完成静态校验；真机验收、正式签名和移动端发布尚待完成。参见[移动端路线与构建说明](docs/MOBILE.md)。


master 开发版本为 0.1.2，Linux DEB 候选包已通过原生启动检查；当前已发布预览版仍为 v0.1.1。

## 更名与兼容性

项目现统一为 **EX Mail**（`xzcode/ex-mail`，原名 Mail EX）。旧版 Release 保留原始文件名；桌面应用标识 `com.xzcode.mail-ex`、移动端应用标识 `com.xzcode.mailex`、原生可执行文件 `mail-ex`、数据库及备份/配置格式标识保留，以保护现有数据。各平台安装器的覆盖升级行为仍需验收，升级前请备份。新构建产物使用 EX Mail 品牌。后续验证使用 [GitHub Actions](https://github.com/xzcode/ex-mail/actions)。
