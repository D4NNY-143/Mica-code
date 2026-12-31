// Reference excerpt: window options for the hybrid SSD design.
// Replace "mica-settings-gpui" with the target's exact Wayland app ID and
// add that same ID to the compositor's reviewed hybrid allowlist.

use gpui::{
    App, AppContext as _, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px, size,
};

fn window_options(cx: &mut App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            None,
            size(px(1100.0), px(760.0)),
            cx,
        )),
        titlebar: Some(TitlebarOptions {
            title: Some("Einstellungen".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: true,
        app_id: Some("mica-settings-gpui".into()),
        window_min_size: Some(size(px(760.0), px(500.0))),
        // Required: the compositor, not GPUI, owns Minimize/Maximize/Close.
        window_decorations: Some(WindowDecorations::Server),
        window_background: gpui::WindowBackgroundAppearance::Opaque,
        ..Default::default()
    }
}
