# Hybrid code excerpts

Verbatim copies from the snapshot. Not a patch: there is no unmodified base to diff against. `mica_decoration_update()` and the test class `HybridDecoration` are long; read them in the source files.

### `references/compositor/view.c`, from line 134

```c
static bool hybrid_settings_app(const struct mica_view *view)
{
    // A client-controlled app id selects only this visual compatibility mode;
    // it is not a trust decision or a security boundary. X11 never matches.
    return view->xdg && strcmp(mica_view_app_id(view), "mica-settings-gpui") == 0;
}
```

### `references/compositor/view.c`, from line 630

```c
static void update_decoration_buttons_only(struct mica_view *view)
{
    bool buttons_only = hybrid_settings_app(view);
    if (view->decoration_buttons_only == buttons_only) {
        return;
    }
    struct wlr_box frame = mica_view_frame_box(view);
    int outset = mica_view_title_bar_outset(view);
    view->decoration_buttons_only = buttons_only;
    if (!view->mapped || !view->decoration) {
        return;
    }
    if (outset != mica_view_title_bar_outset(view) && frame.width > 0 && frame.height > 0) {
        // An app id can change after map. Keep the outer frame stable while
        // the client gives up or takes over the 32 units of title row.
        struct wlr_box geometry = mica_view_geometry(view);
        mica_node_set_position(&view->tree->node, frame.x - geometry.x, frame.y - geometry.y);
        mica_view_configure_size(view, frame.width, frame.height);
    }
    mica_view_refresh_decoration(view);
}
```

### `references/compositor/decoration.c`, from line 586

```c
enum mica_decoration_part mica_decoration_part_at(const struct mica_decoration *decoration, double lx, double ly)
{
    double ox = 0.0;
    double oy = 0.0;
    mica_node_coords(&decoration->tree->node, &ox, &oy);
    double x = lx - ox;
    double y = ly - oy;
    int width = decoration->width;
    if (y < 0 || y >= HEIGHT || x < 0 || x >= width) {
        return MICA_DECORATION_NONE;
    }
    if (decoration->buttons_only && x < width - 3 * BUTTON_WIDTH) {
        return MICA_DECORATION_NONE; // the client's row, not a title drag/menu
    }
    if (x >= width - BUTTON_WIDTH) {
        return MICA_DECORATION_CLOSE;
    }
    if (x >= width - 2 * BUTTON_WIDTH) {
        return MICA_DECORATION_MAXIMIZE;
    }
    if (x >= width - 3 * BUTTON_WIDTH) {
        return MICA_DECORATION_MINIMIZE;
    }
    if (decoration->has_icon && x >= MICA_DECORATION_ICON_X - 6
        && x < MICA_DECORATION_ICON_X + MICA_DECORATION_ICON_SIZE + 6) {
        return MICA_DECORATION_ICON;
    }
    return MICA_DECORATION_TITLE;
}
```
