<div align="center">
  <img src="packaging/icon.png" width="96" height="96" alt="Slufy Logo" />
  <h1>Slufy</h1>
  <p><strong>A lightweight, blazing-fast, GPU-accelerated cross-platform dual-pane file manager</strong></p>
  <p>Built with Rust and GPUI · Windows, macOS, and Linux · Keyboard-first workflow</p>

  <p>
    <img src="https://img.shields.io/badge/Rust-2024-orange?logo=rust" alt="Rust" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-blue" alt="Platform" />
    <img src="https://img.shields.io/badge/License-MITNC--1.0-red" alt="License" />
  </p>

  <p>
    <a href="README.md">简体中文</a> · <strong>English</strong>
  </p>

  <p>
    <a href="#-features">Features</a> •
    <a href="#-quick-start">Quick Start</a> •
    <a href="#-keyboard-shortcuts">Keyboard Shortcuts</a> •
    <a href="#-development">Development</a> •
    <a href="#-license">License</a>
  </p>
</div>

---

## ✨ Features

- **Dual-Pane, Multi-Tab Workspace**
  One-key switching between side-by-side and stacked layouts, tab management with tab locking, segmented breadcrumb navigation, directory hotlist, visit history, sidebar directory tree, and thumbnail grid view.
- **Instant Response on Large Directories**
  Native GPU-accelerated rendering and virtualized lists paired with natural numeric sorting and live fuzzy filtering keep navigation smooth even in folders with hundreds of thousands of files.
- **Browse Archives Like Folders**
  Open and preview **ZIP (including AES)**, **7z**, **TAR**, **GZIP**, **Zstd**, and **XZ** archives directly without extracting, with built-in packing, extraction, and integrity verification.
- **Versatile Instant Preview (Quick View / Lister)**
  Zero-copy loading for large files, supporting text (automatic encoding detection for UTF-8 / GBK / UTF-16 / Shift-JIS and more, soft wrap, inline search), hex view, and zoomable image preview for PNG / JPEG / WebP / GIF / BMP / ICO.
- **Efficient File Operations & Batch Processing**
  Async background copy, move, Trash/Recycle Bin deletion, and conflict resolution policies; system clipboard integration, internal/external drag-and-drop, and a multi-rename tool with mask templates, regex replacement, live preview, and one-click undo.
- **Built-In Power-User Toolkit**
  Full-text content search (load results directly into a pane), branch view to flatten subdirectories, text/binary file diff, directory comparison and synchronization, five checksum algorithms (BLAKE3 / SHA-256 / SHA3-256 / MD5 / CRC32), duplicate finder, file split/combine, Base64/UUE encoding and decoding, and printable HTML directory reports.
- **Remote Directories & Extensibility**
  Secure **FTP / FTPS** virtual directory mounting and a background transfer queue (pause, resume, and bandwidth limiting), cross-platform plugin and custom view extensions, plus import support for classic `wincmd.ini` configs and `wcmd_*.lng` language packs.
- **Native Experience on Every Platform**
  Built-in live Simplified Chinese / English switching without restart, light and dark themes, and OS-native keyboard shortcut layouts.

---

## 🚀 Quick Start

### Prerequisites

- **Rust**: Managed automatically via [`rust-toolchain.toml`](rust-toolchain.toml).
- **Operating Systems**: Windows 10/11 (Direct3D 11), macOS (Metal), or Linux (Vulkan).

### Build from Source

```bash
git clone https://github.com/jlu3389/Slufty.git
cd Slufty

# Build and run (release mode recommended for best performance)
cargo run --release --bin slufy
```

### Common CLI Flags

```bash
# Open specified left/right directories and reuse an existing instance
slufy /L=/path/to/left /R=/path/to/right /T /O

# Launch in standalone search or viewer mode
slufy /S=F
slufy /S=L README.md
```

---

## ⌨️ Keyboard Shortcuts

Slufy automatically activates a platform-appropriate shortcut scheme:
- **Windows / Linux**: Follows classic dual-pane file manager conventions (`F1`–`F8`, `Alt+F5/F7/F9`, etc.).
- **macOS**: Follows Apple HIG and Finder conventions (`⌘` / `⌥` / `⌃` chords, preserving system `⌘Q` / `⌘H` / `⌘M` without Windows function keys).

### Core Actions

| Action | Windows / Linux | macOS |
| :--- | :--- | :--- |
| Switch active pane | `Tab` / `Shift+Tab` | `Tab` / `⇧Tab` |
| Open / Parent directory | `Enter` / `Backspace` | `⏎` or `⌘↓` / `⌘↑` or `⌫` |
| Copy / Move to opposite pane | `F5` / `F6` | `⌃⌘C` / `⌃⌘M` |
| New folder / Inline rename | `F7` / `F2` | `⇧⌘N` / `⇧⏎` |
| Move to Trash / Permanently delete | `F8` or `Del` / `Shift+Del` | `⌘⌫` / `⌥⌘⌫` |
| Quick View / Fullscreen viewer / External editor | `Ctrl+Q` / `F3` / `F4` | `⌘Y` / `⌥⌘Y` / `⌘E` |
| Full-text search / Quick filter | `Alt+F7` / `Ctrl+F` or `/` | `⇧⌘F` / `⌘F` or `/` |
| Multi-rename tool / Command palette | `Ctrl+M` / `Ctrl+K` | `⇧⌘R` / `⌘K` |
| Settings / Shortcut help | `Ctrl+,` / `F1` | `⌘,` / `⌘?` |

<details>
<summary><strong>Show full shortcut reference</strong></summary>

<br />

| Action | Windows / Linux | macOS |
| :--- | :--- | :--- |
| History back / forward | `Alt+Left` / `Alt+Right` | `⌘[` / `⌘]` |
| Mark item & move (auto-calculates folder size) | `Space` / `Insert` / `Shift+Up/Down` | `Space` / `⇧↑` / `⇧↓` |
| Calculate sizes for all folders in pane | `Alt+Shift+Enter` | `⌥⇧⏎` |
| Copy / Cut / Paste / Select all | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+A` | `⌘C` / `⌘X` / `⌘V` / `⌘A` |
| Copy full path | `Ctrl+Shift+C` | `⌥⌘C` (also `⇧⌘C`) |
| Directory hotlist / Visit history | `Ctrl+D` / `Alt+Down` | `⌘D` / `⇧⌘H` |
| New / Close / Switch tab | `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab` | `⌘T` / `⌘W` / `⌃Tab` (also `⇧⌘]`) |
| Open folder in new tab / New background tab | `Ctrl+Up` / `Ctrl+Shift+N` | `⌥⌘↓` / `⌥⌘T` |
| Edit path / Refresh / Swap panes | `Ctrl+L` / `Ctrl+R` / `Ctrl+U` | `⌘L` (also `⇧⌘G`) / `⌘R` / `⌘U` |
| New empty file | `Shift+F4` | `⌘N` |
| Toggle hidden files | `Ctrl+H` | `⇧⌘.` |
| Sort by name / extension / time / size | `Ctrl+F3` – `Ctrl+F6` | `⌃⌘1` – `⌃⌘4` |
| Pack / Extract / Test archive | `Alt+F5` / `Alt+F9` / `Alt+Shift+F9` | `⌥⌘P` / `⌥⌘U` / `⌥⇧⌘U` |
| Branch view (flatten subdirectories) | `Ctrl+B` | `⌘B` |
| Compare files / Synchronize directories | `Alt+Shift+C` / `Alt+Shift+S` | `⌥⇧⌘C` / `⌥⇧⌘S` |
| Checksums & duplicates / Attributes & comments | `Alt+Shift+H` / `Ctrl+Z` | `⌥⇧⌘H` / `⌘I` |
| Directory tree / Thumbnail view / Vertical split | `Alt+F10` / `Ctrl+Shift+F1` / `Ctrl+Shift+V` | `⌥⌘S` / `⌥⌘G` / `⇧⌘V` |
| FTP connections / Transfer queue / Plugins | `Ctrl+Shift+F` / `Ctrl+Shift+Q` / `Ctrl+Shift+P` | `⇧⌘K` / `⇧⌘J` / `⇧⌘P` |
| File utilities | `Ctrl+Shift+U` | `⇧⌘U` |
| Focus command line / Insert filename / Context menu | ``Ctrl+` `` / `Ctrl+Enter` / `Shift+F10` | ``⌃` `` / `⌘⏎` / `⌃⏎` |
| Quit / Hide / Hide others / Minimize | — | `⌘Q` / `⌘H` / `⌥⌘H` / `⌘M` |

</details>

---

## 🛠️ Development

```bash
# Check formatting
cargo fmt --all -- --check

# Lint with Clippy
cargo clippy --workspace --all-targets -- -D warnings

# Run tests
cargo test --workspace
```

---

## 📄 License

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (SPDX: `LicenseRef-MITNC-1.0`, source-available license; see [the-shop/mitnc](https://github.com/the-shop/mitnc)), which grants no rights to Anthropic, PBC, its affiliates, or its automated systems. For third-party dependencies and their license disclosures, see [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

> Trademark notice: Slufy is an independent project. Third-party software, format, and tool names referenced in this document (such as Total Commander, `wincmd.ini`, and `wcmd_*.lng`) are mentioned solely to describe compatibility and migration support, and remain the trademarks and property of their respective owners.
