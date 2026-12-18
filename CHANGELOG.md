# Changelog

本项目采用 Keep a Changelog 的风格记录变更，并遵循语义化版本（SemVer）。

- 变更类型：Added / Changed / Fixed / Security
- 版本号：`MAJOR.MINOR.PATCH`

## [Unreleased]

### Added
- MVP：WeChat / Telegram / Chrome / Edge 扫描与清理（macOS / Windows best-effort）
- 新增更多常见应用规则：QQ、Raycast、Cursor、Warp、VS Code
- 生成清理计划（Plan），支持逐条勾选动作后执行
- 执行报告（JSON）与“打开最近报告”
- Windows CredMan（Credential Manager）枚举与删除（按前缀过滤，selector 含 type）

### Changed
- Glob `**` 作为目录级动作处理，避免递归展开造成计划/证据膨胀

### Fixed
- 扫描阶段 `/**` glob 导致 evidence 为空的问题：对 `**` 模式返回 base dir 作为证据
- 执行失败时前端提示更明确（不再像“没执行”）

### Security
- 启用 CSP（不再为 null）
- 永久删除增加二次确认（前端 + 后端校验）

## [0.1.0] - 2026-02-07

### Added
- 初始 MVP
