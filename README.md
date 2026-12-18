# Offboard（一键离职）

Offboard 是一个面向离职/交接场景的本机清理工具：

- 扫描电脑上已安装的常见应用（MVP：WeChat、Telegram、Chrome、Edge）
- 识别本机残留的登录态/个人数据线索（主要是本地数据目录、浏览器 Profile、系统凭据存储）
- 生成“清理计划”，支持勾选动作后执行，并生成执行报告

> 重要：这是高风险工具。MVP 默认推荐使用“回收站/废纸篓”模式，避免不可逆删除。

## 支持范围（MVP）

- 平台：macOS / Windows（Linux 计划支持，但目前未覆盖）
- 应用：WeChat、QQ、Telegram Desktop、Google Chrome、Microsoft Edge、Raycast、Cursor、Warp、VS Code

规则文件位于：`rules/apps.v1.json`。

## 安装与运行（开发）

### 依赖

- Node.js（建议 LTS）
- Rust toolchain（stable）
- macOS：需要 Xcode Command Line Tools

### 安装依赖

```bash
npm install
```

### 本地构建（前端）

```bash
npm run build
```

### 打包（Tauri）

```bash
npm run tauri build
```

产物位置（macOS）：

- `.app`：`src-tauri/target/release/bundle/macos/offboard.app`
- `.dmg`：`src-tauri/target/release/bundle/dmg/offboard_0.1.0_aarch64.dmg`

> 注意：`npm run tauri dev` 需要常驻 dev server。在某些自动化/受控环境下可能会被超时中断，建议用 `tauri build` 验证端到端行为。

## 使用说明（App 内流程）

### 1) 重新扫描

打开应用后会自动扫描一次，你也可以点右上角“重新扫描”。

扫描做了两件事：

- “是否安装”：按规则检测常见安装路径（macOS 主要检查 `/Applications/*.app`）
- “证据”：按规则列出可能包含个人数据的路径/凭据线索（Evidence）

### 2) 选择应用与清理选项

在“扫描结果”页：

- 勾选要处理的应用（未检测到安装的应用不可勾选）
- 选择删除模式：
  - `回收站/废纸篓（推荐）`：把目标移动到 Trash（更安全，便于恢复）
  - `永久删除（危险）`：直接删除文件（不可恢复）
- 可选：勾选“同时清理凭据（Keychain/CredMan）”

然后点击“生成清理计划”。

### 3) 查看并勾选清理动作（Plan）

生成计划后，你会看到一组动作（Action），例如：

- `退出进程`：尝试退出应用相关进程
- `删除路径`：删除本地数据目录或浏览器 Profile
- `删除凭据`：
  - macOS：Keychain（通过 `security` 命令删除匹配 service）
  - Windows：Credential Manager（CredMan）

你可以对每个 Action 逐条勾选/取消勾选。执行时只会执行你勾选的动作。

### 4) 执行与报告

点击“执行”后：

- App 会按勾选动作执行
- 执行过程中会尽力发出进度事件（UI 显示“执行中”）
- 执行完成后生成报告（JSON），可在 App 内“打开最近报告”查看

报告文件默认写入应用数据目录（由 `directories::ProjectDirs` 决定）。

## 规则与清理内容说明

### WeChat（示例）

macOS 规则会涉及这些典型路径（可能随版本变化）：

- `~/Library/Containers/com.tencent.xinWeChat/`（容器数据）
- `~/Library/Application Support/com.tencent.xinWeChat`
- `~/Library/Application Support/WeChat`
- `~/Library/Caches/com.tencent.xinWeChat`
- `~/Library/Preferences/com.tencent.xinWeChat.plist`

清理这些路径通常会导致：本机登录态丢失、缓存/本地文件被移除（具体取决于应用实现）。

### 浏览器（Chrome / Edge）

规则会定位浏览器 User Data 目录并匹配 Profile（如 `Default`、`Profile *`），清理后通常会导致：

- 本机账号退出
- 浏览数据（缓存、部分本地存储）被移除

> MVP 默认不会在 Windows 上清理浏览器凭据（`windows_credman_target_prefixes` 为空，保守策略）。

## 安全与限制（MVP 现状）

- 默认推荐使用“回收站/废纸篓”模式
- 永久删除会在前端要求二次确认，并且后端也会拒绝未确认的永久删除请求
- Glob `**` 不做递归展开：
  - 扫描与计划生成阶段都会把 `**` 当成“目录级动作”，避免生成过大的证据/计划
- Plan 目前只存内存：应用重启后计划会丢失（报告会持久化）

## 开发者说明

### 目录结构

- `src/`：前端（React + TS）
- `src-tauri/`：后端（Tauri v2 + Rust）
- `rules/apps.v1.json`：规则库（MVP）

### 主要后端命令（Tauri commands）

- `scan(req)`：扫描安装情况与证据
- `build_plan(req)`：根据勾选应用与选项生成计划
- `execute_plan_filtered(plan_id, action_indexes, confirm_permanent)`：按勾选动作执行（MVP 推荐用这个）
- `list_reports()` / `get_report(run_id)`：报告查询

## 免责声明

本工具会执行高风险的本地数据删除操作。使用前请确认：

- 你清楚被清理的路径/凭据含义
- 你愿意承担误删或数据不可恢复的风险
