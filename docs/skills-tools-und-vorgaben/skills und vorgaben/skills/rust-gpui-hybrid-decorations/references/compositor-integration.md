# Compositor integration for hybrid SSD

Use the canonical four files listed in `SKILL.md` as the reference implementation. Do not replace the whole compositor with these snippets; preserve all unrelated worktree changes.

## 1. Explicit Wayland app-ID opt-in

`view.c` currently uses this visual compatibility rule:

```c
static bool hybrid_settings_app(const struct mica_view *view)
{
    // A client-controlled app id selects only this visual compatibility mode;
    // it is not a trust decision or a security boundary. X11 never matches.
    return view->xdg && strcmp(mica_view_app_id(view), "mica-settings-gpui") == 0;
}
```

For another app, add its exact ID deliberately or replace this with a reviewed allowlist. Do not make every decorated view hybrid. An app ID is not a security boundary.

`update_decoration_buttons_only()` must run before map placement and whenever the app ID changes. If the mode changes after map, keep the outer frame stable and reconfigure the client for the new outset.

## 2. Full client frame in hybrid mode

The visible button strip remains 32 units high, but hybrid mode reserves no separate title-bar outset:

```c
int mica_view_title_bar_outset(const struct mica_view *view)
{
    return view->decoration && !view->fullscreen && !view->decoration_buttons_only
        ? MICA_DECORATION_HEIGHT : 0;
}
```

Consequences to preserve in geometry, maximize, snap, fullscreen, and output-migration code:

- normal SSD: 32 units above the client;
- hybrid SSD: buttons overlay the client's top 32 units and the client receives the full frame height;
- fullscreen hides the complete decoration tree.

Add `bool decoration_buttons_only` to `struct mica_view`, initialize it to `false`, and pass it as `buttons_only` in `struct mica_decoration_state`.

## 3. Cluster-only layout and hit testing

In `mica_decoration_update()`, size and position the background only over the right three buttons in hybrid mode:

```c
int cluster = mica_max(0, mica_min(width, 3 * BUTTON_WIDTH));
int background_width = buttons_only ? cluster : width;
mica_rect_node_set_size(decoration->background, background_width, HEIGHT);
mica_node_set_position(&decoration->background->node, buttons_only ? width - cluster : 0, 0);
```

`mica_decoration_part_at()` returns `MICA_DECORATION_NONE` outside the cluster in hybrid mode. Inside it, return Minimize, Maximize, or Close for the three 46-unit regions. This lets the client receive every other press, including the press that later calls `start_window_move()`.

Clear the compositor title and icon in hybrid mode; the app draws those itself.

## 4. Transparent but hittable hybrid background

Use a zero fill only in hybrid mode. Keep the rect hittable so the compositor still receives the button input and hover:

```c
if (relooked || reactivated || mode_changed) {
    struct wlr_render_color background = { 0 };
    if (!buttons_only) {
        background = background_color(server, active);
    }
    mica_rect_node_set_color(decoration->background, &background);
}
```

`mode_changed` is required: without it, an app-ID transition can leave the previous mode's opaque color behind. Normal SSD must continue to use `background_color(server, active)`.

Do not make the whole decoration tree transparent or non-hittable. Only the background fill is transparent; glyphs, hover rectangles, and button hit regions remain active.

## 5. Functional proof

`HybridDecoration` in `tests/functional/test_decorations.py` of the Mica source tree (snapshot: `references/tests/`) covers the mode. The transparent-color regression test sets a distinctive shell color with:

```py
mica.command("mica #102030 #405060")
```

It then proves that hybrid cluster corners equal `pattern_pixel(dx, dy)` from the client, while an ordinary decorated window still shows `(0x10, 0x20, 0x30)`. Keep that test: a transparent implementation that accidentally disables input can pass pixel checks but fail the existing button, hover, and client-input tests.

Last isolated result for this design: 10/10 `HybridDecoration` tests and 4/4 ordinary `Decorations` tests passed. This is not proof that a productive compositor was restarted or that a new binary was installed.
