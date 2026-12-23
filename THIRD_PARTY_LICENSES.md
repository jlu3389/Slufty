# Third-Party Open Source Licenses

Slufy itself is licensed under the **MIT + NO CLAUDE License (MITNC-1.0)** (`LicenseRef-MITNC-1.0`, see [LICENSE](LICENSE) and [the-shop/mitnc](https://github.com/the-shop/mitnc)).

In accordance with open-source attribution and binary redistribution obligations, this document discloses third-party Rust crates included in Slufy's dependency graph (`Cargo.lock`), with particular attention to file-level weak copyleft (`MPL-2.0`) and multi-licensed components.

---

## 1. Mozilla Public License 2.0 (`MPL-2.0`) Components

Under Section 3.2 of the MPL-2.0, binary distributions of Larger Works incorporating MPL-2.0 Covered Software must inform recipients how to obtain the source code of those MPL-2.0 components. Slufy uses the following unmodified upstream MPL-2.0 crates:

| Crate | Version | Usage | Upstream Source |
| :--- | :--- | :--- | :--- |
| `nucleo-matcher` | `0.3.1` | Direct dependency (fuzzy filtering & command matching) | https://crates.io/crates/nucleo-matcher |
| `dwrote` | `0.11.5` | Transitive dependency via `gpui-kit` (Windows DirectWrite bindings) | https://crates.io/crates/dwrote |
| `option-ext` | `0.2.0` | Transitive dependency (platform directory resolution) | https://crates.io/crates/option-ext |
| `cbindgen` | `0.28.0` / `0.29.4` | Build-time transitive dependency only (not linked into binaries) | https://crates.io/crates/cbindgen |

The full text of the Mozilla Public License 2.0 is available at: https://www.mozilla.org/en-US/MPL/2.0/

---

## 2. Multi-Licensed Components Used Under Permissive Option

The following transitive dependencies offer multiple license choices; Slufy elects the permissive **Apache-2.0** or **MIT** license option:

| Crate | Version | Declared License Expression | Elected License |
| :--- | :--- | :--- | :--- |
| `r-efi` | `5.3.0` / `7.2.0` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | `Apache-2.0` |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` | `Apache-2.0` |

---

## 3. Permissive Direct & Transitive Dependencies

All remaining external crates in `Cargo.lock` are licensed under permissive open-source licenses (`MIT`, `MIT-0`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `0BSD`, `BSL-1.0`, `Unlicense`, `CC0-1.0`, `Unicode-3.0`, `bzip2-1.0.6`), including:

- `gpui-kit` (UI framework & GPU rendering)
- `encoding_rs`, `ignore`, `image`, `regex`, `similar`, `notify`, `sysinfo`, `trash`, `libloading`, `jiff`, `serde`, `toml`, `anyhow`
- `zip`, `sevenz-rust2`, `tar`, `flate2`, `zstd`, `lzma-rs`
- `blake3`, `sha2`, `sha3`, `md-5`, `crc32fast`, `hex`, `base64`, `rustls`, `rustls-native-certs`, `rustls-pki-types`, `zeroize`

To reproduce the exact full dependency license inventory from `Cargo.lock`, run `cargo metadata --format-version 1`.
