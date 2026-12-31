# Third-party notices

Mica-code uses the following directly selected components. The complete Rust dependency graph is recorded in `Cargo.lock`; all vendored crate sources and their license files are included under `vendor/`.

| Component | License | Use |
| --- | --- | --- |
| GPUI, GPUI Kit, GPUI Component 0.3.0 / 1.2.0 | Apache-2.0 | Native desktop UI |
| RMCP 3.17.1 | Apache-2.0 | Streamable HTTP MCP client |
| mermaid-rs-renderer 0.3.1 | MIT | Native Mermaid-to-SVG rendering |
| vl-convert-rs 2.0.0-rc7 | BSD-3-Clause | Native Vega/Vega-Lite conversion |
| reqwest 0.13.6 | MIT OR Apache-2.0 | HTTP provider transport |
| keyring 3.6.3 | MIT OR Apache-2.0 | Operating-system credential store |
| eventsource-stream 0.2.3 | MIT OR Apache-2.0 | SSE parsing |
| Deno 2.9.0 | MIT and included third-party licenses | Pinned TypeScript runtime for Windows and Linux x64 |
| Pyodide 314.0.0 | MPL-2.0 and included package licenses | Pinned Python runtime and WebAssembly packages |
| Rust-GPUI-HybridDecorations reference | GPL-3.0-or-later for SPDX compositor/test files; no license stated for other excerpts | Linux hybrid GPUI title row and included reference snapshot |

`vl-convert-rs` contains vendored JavaScript dependencies, including Vega, Vega-Lite and vega-embed, as well as font material. Their license texts remain with the crate; the included Liberation Sans font is under the SIL Open Font License. No vendored JavaScript is downloaded by Mica-code at runtime.

## Runtime licenses and provenance

- `tools/runtime-manifest.json` records the pinned versions, official archive URLs and SHA-256 hashes for both Deno platforms and Pyodide.
- `tools/licenses/deno/` contains the license files from the official Deno `v2.9.0` source tree and a `sources.json` hash manifest. Empty files are explicitly marked as empty test fixtures in that manifest.
- `tools/licenses/pyodide/core/` contains the license files from the exact Pyodide commit recorded by the official npm package metadata.
- `tools/licenses/pyodide/wheels/` contains wheel metadata and license files. Packages whose wheels did not include a license file have additional license texts from their official PyPI sdists, recorded in `sdist-sources.json`.
- `tools/licenses/pyodide/source-manifest.tsv` records the official CDN/PyPI URLs and SHA-256 hashes used to verify the included Pyodide files.

## Reference material

- DeepSeek Harness, upstream commit `c66d095`, is MIT-licensed, copyright 2026 DeepSeek. Mica-code is an independent Rust implementation and does not load or modify an upstream installation. The upstream license is included as `licenses/DeepSeek-Harness-LICENSE.txt`.
- OpenCode desktop context indicator, commit `46edf436f74c484b6d953b64de7c7ca81f1ff0c9` (`anomalyco/opencode`, 2026-12-31), is MIT-licensed, copyright 2025 opencode. Mica-code independently implements the context indicator and usage presentation in Rust/GPUI. No OpenCode runtime, JavaScript plugin or plugin host is loaded. The license is included as `licenses/OpenCode-LICENSE.txt`.
- The LM Studio cache reference was used as read-only reference material. Mica-code implements the longest-common-prefix idea natively over 24 prompts per model and does not execute a Node proxy.
- The inline-charts skill was used as read-only reference material. Mica-code does not start its renderers or servers.
- The user-provided Rust-GPUI-HybridDecorations package supplies the current app-side hybrid GPUI behavior. Mica-code's adaptation in `crates/mica-app/src/hybrid_chrome.rs` is used by the Linux UI. Eleven unchanged reference files, their original hash lines and provenance are included under `references/rust-gpui-hybrid-decorations/`; the original README and SKILL files are omitted as documented there. The C compositor snapshot is not compiled, installed or used to change a compositor. Its GPL-3.0-or-later text is included as `licenses/Rust-GPUI-HybridDecorations-LICENSE.txt`; the source package states no license for the remaining excerpt files.
- The Mica-code logo is included as a project asset under `assets/`.
