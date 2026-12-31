# Hybrid reference provenance

The included files are the complete, unchanged user-provided
`rust-gpui-hybrid-decorations` reference package. All 13 entries in
`SHA256SUMS` were verified before this copy was added. The original manifest
SHA-256 is `0c1bb62160687a8122d511ef3b54ad7ebef278eb059e279d07e086974024e6c1`.

No included reference file was edited. `SHA256SUMS` is the original package
manifest and covers `LICENSE`, `README.md`, `SKILL.md` and the 10 files under
`references/`.

`crates/mica-app/src/hybrid_chrome.rs` is Mica-code's app-side adaptation and is
compiled for Linux. The C compositor files and functional test under
`references/` are a reference snapshot, not drop-in replacements. They are not
compiled, installed or used to modify a compositor by the Mica-code build.

The source package states GPL-3.0-or-later for files with an SPDX header under
`references/compositor/` and `references/tests/`; the license text is included.
It states no license for the remaining excerpt files.
