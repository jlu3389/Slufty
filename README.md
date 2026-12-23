<div align="center">
  <img src="packaging/icon.png" width="96" height="96" alt="Slufy Logo" />
  <h1>Slufy</h1>
  <p><strong>轻量、极速、GPU 加速的跨平台双面板文件管理器</strong></p>
  <p>基于 Rust 与 GPUI 构建 · 支持 Windows、macOS 与 Linux · 全键盘高效操控</p>

  <p>
    <img src="https://img.shields.io/badge/Rust-2024-orange?logo=rust" alt="Rust" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-blue" alt="Platform" />
    <img src="https://img.shields.io/badge/License-MITNC--1.0-red" alt="License" />
  </p>

  <p>
    <strong>简体中文</strong> · <a href="README.en.md">English</a>
  </p>

  <p>
    <a href="#-核心特性">核心特性</a> •
    <a href="#-快速开始">快速开始</a> •
    <a href="#-快捷键">快捷键</a> •
    <a href="#-开发与构建">开发与构建</a> •
    <a href="#-许可协议">许可协议</a>
  </p>
</div>

---

## ✨ 核心特性

- **双面板多标签工作台**
  支持左右 / 上下分栏一键切换、多标签管理、标签锁定防误关、分段面包屑导航、目录收藏、访问历史、侧边目录树与缩略图网格视图。
- **海量目录瞬时响应**
  原生 GPU 硬件渲染与虚拟化列表，搭配自然数字排序与实时模糊过滤，在十万级文件目录下依然保持顺滑流畅。
- **把压缩包当文件夹逛**
  无需解压即可直接进入 **ZIP（含 AES）**、**7z**、**TAR**、**GZIP**、**Zstd**、**XZ** 压缩包浏览与预览，并支持一键打包、解压与归档完整性校验。
- **全能即时预览（Quick View / Lister）**
  大文件零拷贝秒开，支持文本（自动探测 UTF-8 / GBK / UTF-16 / Shift-JIS 等编码、软换行、内嵌查找）、十六进制视图，以及 PNG / JPEG / WebP / GIF / BMP / ICO 图片缩放预览。
- **高效文件操作与批量处理**
  后台异步复制、移动、回收站/废纸篓安全删除与同名冲突策略选择；支持系统文件剪贴板、面板内外拖放，以及支持掩码模板、正则替换、实时预览与一键撤销的多重批量重命名工具。
- **内置专业工具箱**
  全文内容搜索（结果可直接装入面板操作）、子目录展平视图、双文件文本/二进制对比、双目录比较与同步、五种哈希校验（BLAKE3 / SHA-256 / SHA3-256 / MD5 / CRC32）、重复文件查找、大文件分卷拆分合并、Base64/UUE 编解码与可打印 HTML 目录报告。
- **远程目录与灵活扩展**
  支持安全 **FTP / FTPS** 远程目录挂载与后台传输队列（支持暂停、断点续传与限速），提供跨平台插件与自定义视图扩展能力，并兼容导入经典 `wincmd.ini` 配置与 `wcmd_*.lng` 语言包。
- **真正贴合各平台的原生体验**
  内置简体中文与英文实时无重启切换、深浅色主题，以及按操作系统独立定制的原生快捷键方案。

---

## 🚀 快速开始

### 环境要求

- **Rust**：仓库通过 [`rust-toolchain.toml`](rust-toolchain.toml) 自动管理所需工具链版本。
- **系统支持**：Windows 10/11（Direct3D 11）、macOS（Metal）或 Linux（Vulkan）。

### 从源码运行

```bash
git clone https://github.com/jlu3389/Slufty.git
cd Slufty

# 编译并启动（推荐 release 模式以获得最佳性能）
cargo run --release --bin slufy
```

### 常用命令行参数

```bash
# 指定左右面板初始目录并复用单实例
slufy /L=/path/to/left /R=/path/to/right /T /O

# 以独立搜索窗口或独立查看器模式启动
slufy /S=F
slufy /S=L README.md
```

---

## ⌨️ 快捷键

Slufy 会根据当前操作系统自动启用独立的原生快捷键体系：
- **Windows / Linux**：沿用经典双面板文件管理器操作习惯（`F1`–`F8`、`Alt+F5/F7/F9` 等）。
- **macOS**：遵循 Apple HIG 与 Finder 习惯（使用 `⌘` / `⌥` / `⌃` 组合键，保留系统原生 `⌘Q` / `⌘H` / `⌘M`，不使用 Windows 功能键）。

### 高频核心操作

| 操作 | Windows / Linux | macOS |
| :--- | :--- | :--- |
| 切换左右面板 | `Tab` / `Shift+Tab` | `Tab` / `⇧Tab` |
| 打开 / 返回上级 | `Enter` / `Backspace` | `⏎` 或 `⌘↓` / `⌘↑` 或 `⌫` |
| 复制 / 移动到目标面板 | `F5` / `F6` | `⌃⌘C` / `⌃⌘M` |
| 新建目录 / 行内重命名 | `F7` / `F2` | `⇧⌘N` / `⇧⏎` |
| 移入回收站 / 永久删除 | `F8` 或 `Del` / `Shift+Del` | `⌘⌫` / `⌥⌘⌫` |
| 快速预览 / 全屏查看 / 外部编辑 | `Ctrl+Q` / `F3` / `F4` | `⌘Y` / `⌥⌘Y` / `⌘E` |
| 全文搜索 / 即时过滤 | `Alt+F7` / `Ctrl+F` 或 `/` | `⇧⌘F` / `⌘F` 或 `/` |
| 批量重命名 / 命令面板 | `Ctrl+M` / `Ctrl+K` | `⇧⌘R` / `⌘K` |
| 设置 / 快捷键帮助 | `Ctrl+,` / `F1` | `⌘,` / `⌘?` |

<details>
<summary><strong>展开完整快捷键对照表</strong></summary>

<br />

| 功能 | Windows / Linux | macOS |
| :--- | :--- | :--- |
| 访问历史后退 / 前进 | `Alt+Left` / `Alt+Right` | `⌘[` / `⌘]` |
| 标记项并移动（目录自动算大小） | `Space` / `Insert` / `Shift+Up/Down` | `Space` / `⇧↑` / `⇧↓` |
| 统计当前面板全部目录大小 | `Alt+Shift+Enter` | `⌥⇧⏎` |
| 复制 / 剪切 / 粘贴 / 全选 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+A` | `⌘C` / `⌘X` / `⌘V` / `⌘A` |
| 复制完整路径 | `Ctrl+Shift+C` | `⌥⌘C`（兼容 `⇧⌘C`） |
| 目录收藏热表 / 访问历史 | `Ctrl+D` / `Alt+Down` | `⌘D` / `⇧⌘H` |
| 新建 / 关闭 / 切换标签页 | `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab` | `⌘T` / `⌘W` / `⌃Tab`（兼容 `⇧⌘]`） |
| 新标签打开目录 / 后台新建标签 | `Ctrl+Up` / `Ctrl+Shift+N` | `⌥⌘↓` / `⌥⌘T` |
| 编辑路径 / 刷新 / 交换面板 | `Ctrl+L` / `Ctrl+R` / `Ctrl+U` | `⌘L`（兼容 `⇧⌘G`）/ `⌘R` / `⌘U` |
| 新建空白文件 | `Shift+F4` | `⌘N` |
| 显示/隐藏隐藏文件 | `Ctrl+H` | `⇧⌘.` |
| 按名称 / 扩展名 / 时间 / 大小排序 | `Ctrl+F3` – `Ctrl+F6` | `⌃⌘1` – `⌃⌘4` |
| 打包 / 解压 / 校验归档 | `Alt+F5` / `Alt+F9` / `Alt+Shift+F9` | `⌥⌘P` / `⌥⌘U` / `⌥⇧⌘U` |
| 子目录展平视图 | `Ctrl+B` | `⌘B` |
| 双文件对比 / 双目录同步 | `Alt+Shift+C` / `Alt+Shift+S` | `⌥⇧⌘C` / `⌥⇧⌘S` |
| 哈希校验与查重 / 属性与注释 | `Alt+Shift+H` / `Ctrl+Z` | `⌥⇧⌘H` / `⌘I` |
| 目录树 / 缩略图 / 上下分栏 | `Alt+F10` / `Ctrl+Shift+F1` / `Ctrl+Shift+V` | `⌥⌘S` / `⌥⌘G` / `⇧⌘V` |
| FTP 管理 / 传输队列 / 插件中心 | `Ctrl+Shift+F` / `Ctrl+Shift+Q` / `Ctrl+Shift+P` | `⇧⌘K` / `⇧⌘J` / `⇧⌘P` |
| 文件实用工具箱 | `Ctrl+Shift+U` | `⇧⌘U` |
| 命令行聚焦 / 插入文件名 / 上下文菜单 | ``Ctrl+` `` / `Ctrl+Enter` / `Shift+F10` | ``⌃` `` / `⌘⏎` / `⌃⏎` |
| 退出 / 隐藏 / 隐藏其他 / 最小化 | — | `⌘Q` / `⌘H` / `⌥⌘H` / `⌘M` |

</details>

---

## 🛠️ 开发与构建

```bash
# 代码格式检查
cargo fmt --all -- --check

# 静态检查
cargo clippy --workspace --all-targets -- -D warnings

# 运行测试
cargo test --workspace
```

---

## 📄 许可协议

本项目采用 [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)（SPDX: `LicenseRef-MITNC-1.0`，源可用协议，详见 [the-shop/mitnc](https://github.com/the-shop/mitnc)）许可，不包含对 Anthropic, PBC 及其关联方与相关自动化系统的授权。第三方依赖及许可声明请参阅 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。

> 商标声明：Slufy 为独立开发的项目，文中提及的第三方软件、格式与工具名称（如 Total Commander、`wincmd.ini`、`wcmd_*.lng` 等）仅用于说明兼容与迁移能力，其商标及相关权益归各自所有者所有。
