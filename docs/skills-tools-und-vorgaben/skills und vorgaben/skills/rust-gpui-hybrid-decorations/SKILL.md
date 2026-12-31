---
name: rust-gpui-hybrid-decorations
description: "Load when building or changing a Mica/Rust/GPUI app with hybrid server-side decorations: an app-owned 48 px title/search row, centered search, working window dragging, and only three compositor-drawn SSD buttons. Also load when transferring this window design to another Wayland app ID."
---

# Rust GPUI Hybrid Decorations

Use this design when an app draws its own title/search row while Mica draws only Minimize, Maximize/Restore, and Close. Hybrid mode is an explicit opt-in per Wayland app ID, never a global decoration mode.

## Non-negotiable behavior

- Keep `WindowDecorations::Server`; do not implement a second set of caption buttons in GPUI while Mica draws them (see Fallback).
- The compositor owns only the top-right 138×32 logical-pixel strip: three 46×32 buttons.
- The app owns all other input in its row, especially window movement. Without `Window::start_window_move()`, dragging does not work in hybrid mode.
- Start the move on pointer motion past a small threshold, never directly on the press; otherwise double-click to maximize can get lost on Wayland.
- Every control above the drag area (search, buttons, flyout) calls `.occlude()`. Sibling order alone does not stop the press from reaching the drag area.
- Use a 48 logical-pixel row. A 32 px search pill is vertically centered at `y=8..39`; the SSD strip remains at `y=0..31`.
- Search width is `(window_width - 360).clamp(240, 440)`. With a 6 px gap, the search flyout starts at root `y=46`.
- The hybrid button-cluster background must be transparent so the app row color shows through. Normal SSD windows keep their existing opaque/themed background.
- Never enable hybrid mode for every app. Add only explicit Wayland app IDs after reviewing input, menus, fullscreen, snapping, and security behavior. X11 must not match. An app ID is not a security boundary.

## GPUI integration

1. Adapt `references/gpui-hybrid_chrome.rs` into the app and register the module from `main.rs`.
2. Set the app ID explicitly in `WindowOptions`, keep server decorations, and use the same ID in the compositor's reviewed opt-in rule. See `references/gpui-window-options.rs`.
3. Build the row as a relative 48 px container. Add `drag_area(id, pending)` first, then search and left controls. The drag area spans the whole row and is a sibling below the controls, never their parent. See `references/gpui-row-example.md`.
4. Left press on empty row space remembers the position; motion past 4 px calls `start_window_move()`. Even click counts ≥2 call `zoom_window()`; right release calls `show_window_menu(event.position)`.
5. Place no app controls in the top-right 138×32 pixels; the compositor takes that input. The row below the buttons stays draggable.
6. If changing the row height, recalculate every dependent offset (account, navigation, page padding, flyout). Do not let unrelated content shift accidentally.
7. For the dark reference, the page background is `#202020` and the unfocused search fill is `#2d2d2d`. GPUI quantizes alpha to 8 bits: white alpha `0x0f` over `#202020` produces `#2d2d2d`. The continuous QML alpha `0.061` rounds up to `0x10` in the reference GPUI build and produces `#2e2e2e` instead; verify the actual rendered color in the target toolkit version.

## Transfer to another app

1. Choose the target's exact Wayland app ID and set it in `WindowOptions::app_id`.
2. If the running compositor already has a reviewed hybrid allowlist, add only that ID. If compositor changes are needed, follow `references/compositor-integration.md` and use an isolated build first.
3. Adapt the row example to the target's own search/navigation controls. Preserve hit-test order: drag area first, occluding controls above it.
4. Keep the target's existing content and responsive behavior unless a change is required. Narrow snap layouts are a separate problem.
5. Build and test the target app, then verify dragging, search, menus, minimize, maximize/restore, snap/restore, fullscreen, close, output migration, and scale 1 and 1.25.
6. Restart only the verified target app during iteration. Preserve its geometry and previous focus where practical.

## Fallback outside Mica hybrid mode

`xdg-decoration` only knows client-side and server-side; it has no "buttons only" mode.

- `window.window_decorations()` returns `Decorations::Client`: the compositor draws nothing (for example GNOME). The app must draw its own minimize, maximize and close buttons.
- It returns `Decorations::Server`: the app cannot tell hybrid mode from a full title bar. On a compositor without the opt-in, a system title bar appears above the app row.

This package targets Mica and does not implement the fallback. Running elsewhere needs an extra signal from the compositor.

## Compositor integration

Read `references/compositor-integration.md` before changing C sources, and `references/hybrid-excerpts.md` for just the hybrid-specific code. Required pieces:

- an explicit app-ID predicate and `decoration_buttons_only` state;
- zero title-bar outset in hybrid mode, while normal windows retain 32 px;
- button hit testing only inside the right 138×32 cluster;
- a transparent but hittable cluster background in hybrid mode;
- recoloring on look, activation, and hybrid-mode changes so app-ID transitions cannot leave a stale fill.

Reference snapshot:

- `references/compositor/view.c`
- `references/compositor/view.h`
- `references/compositor/decoration.c`
- `references/compositor/decoration.h`
- `references/tests/test_decorations.py` (`HybridDecoration` and ordinary `Decorations`)

These files are a reference snapshot from a larger, uncommitted worktree, not drop-in replacements. Preserve every unrelated local change and transfer only the reviewed hybrid portions. Do not overwrite a compositor wholesale with these files.

## Verification

For a Rust/GPUI app, run from its directory:

```bash
cargo check --locked
cargo build --locked
cargo test --locked
```

Do not run `cargo fmt` when rustfmt is unavailable for the pinned toolchain.

For compositor work, use an isolated headless build and run at least:

```bash
MICA_BUILD=/path/to/build python3 tests/functional/run.py \
  test_decorations.HybridDecoration test_decorations.Decorations
```

Also verify by hand: double-click maximizes and restores, a click without motion never moves the window, pressing a control never moves it, and the area directly below the SSD buttons drags.

Required coverage: initial frame; transparent hybrid cluster versus colored normal SSD; input outside and inside the cluster; hover/close; minimize/activate; maximize/restore; snap/restore; fullscreen; app-ID changes; output migration; scale 1 and 1.25. On the live own app, also verify dragging and exact geometry restoration, search click/typing/Enter/result click/Clear/Escape, flyout position, and all three SSD buttons.

The original isolated reference result was 10/10 `HybridDecoration` plus 4/4 ordinary `Decorations` tests. This is evidence for that build only, not proof for a different compositor or a productive installation. Re-run the tests in the target environment.

## Safety and known limits

- Do not install or restart the productive compositor/shell without fresh explicit user approval, a restore point, and a rollback plan. Electron/X11 applications may close during such a restart.
- Do not start foreign applications for testing.
- Restart only the verified own app during iterative work. Preserve its previous geometry and the previously focused window where practical.
- Narrow snap layouts are a separate responsive-layout problem; this design does not by itself fix clipped fixed-width content.
- A missing optional shell config and dedicated page-level error reporting are separate issues, not hybrid-window defects.
