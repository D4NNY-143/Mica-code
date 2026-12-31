//! App-side hybrid server-side decorations (SSD) for mica-code on Linux/Wayland.
//!
//! The compositor draws only Minimize, Maximize/Restore and Close in the
//! top-right 138x32 logical-pixel strip. The app owns the complete 48 px row,
//! including window movement. This module follows the current
//! Rust-GPUI-HybridDecorations reference: dragging starts after pointer travel,
//! controls occlude the drag area, and no additional SSD spacer is rendered.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Stateful, Styled as _, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div, px, size,
};

/// The exact Wayland app ID of mica-code.
///
/// Must match the compositor's reviewed hybrid allowlist entry. Hybrid mode is
/// an explicit per-app-ID opt-in, never a global mode, and X11 must not match.
pub const APP_ID: &str = "mica-code";

/// Height of the app-owned title row in logical pixels.
pub const ROW_HEIGHT: f32 = 48.0;
/// Height of the centered search pill in logical pixels.
pub const SEARCH_HEIGHT: f32 = 32.0;
/// Height of the compositor-owned SSD strip.
pub const SSD_STRIP_HEIGHT: f32 = 32.0;
/// Width of one compositor-drawn SSD button.
pub const SSD_BUTTON_WIDTH: f32 = 46.0;
/// Width of the three-button cluster: 3 * 46 = 138 logical pixels.
pub const SSD_CLUSTER_WIDTH: f32 = 3.0 * SSD_BUTTON_WIDTH;

pub const DEFAULT_WINDOW_WIDTH: f32 = 1100.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 760.0;
pub const MIN_WINDOW_WIDTH: f32 = 760.0;
pub const MIN_WINDOW_HEIGHT: f32 = 500.0;

/// Pointer travel before a press on the row turns into a window move.
const DRAG_SLOP: f32 = 4.0;

/// Position of a left press that may still become a window move.
/// Store one in the view struct and pass a clone to `drag_area` on each render.
pub type PendingDrag = Rc<Cell<Option<Point<Pixels>>>>;

pub fn search_width(window_width: f32) -> f32 {
    (window_width - 360.0).clamp(240.0, 440.0)
}

fn is_double_click(count: usize) -> bool {
    count >= 2 && count.is_multiple_of(2)
}

fn exceeds_slop(dx: f32, dy: f32) -> bool {
    dx.abs() > DRAG_SLOP || dy.abs() > DRAG_SLOP
}

/// The 48 px app-owned title row container.
///
/// Add [`drag_area`] as the first child and interactive controls above it.
/// Every control must call `.occlude()`. Keep all controls out of the
/// top-right 138x32 pixel strip; do not add an SSD spacer.
pub fn row() -> Div {
    div()
        .relative()
        .h(px(ROW_HEIGHT))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
}

/// The app-owned drag area behind all controls, over the full row.
///
/// A left press only records its position. Movement greater than 4 px starts
/// `Window::start_window_move()`, so double-click still reaches the app. Even
/// click counts >= 2 zoom the window; right release opens the window menu.
pub fn drag_area(id: impl Into<ElementId>, pending: PendingDrag) -> Stateful<Div> {
    let on_down = pending.clone();
    let on_move = pending.clone();
    let on_up = pending.clone();
    let on_down_out = pending;

    div()
        .id(id)
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window: &mut Window, cx| {
                cx.stop_propagation();
                if is_double_click(event.click_count) {
                    on_down.set(None);
                    window.zoom_window();
                } else {
                    on_down.set(Some(event.position));
                }
            },
        )
        .on_mouse_move(move |event: &MouseMoveEvent, window: &mut Window, _cx| {
            let Some(start) = on_move.get() else {
                return;
            };
            if event.pressed_button != Some(MouseButton::Left) {
                on_move.set(None);
                return;
            }
            let dx = f32::from(event.position.x - start.x);
            let dy = f32::from(event.position.y - start.y);
            if exceeds_slop(dx, dy) {
                on_move.set(None);
                window.start_window_move();
            }
        })
        .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _window, _cx| {
            on_up.set(None);
        })
        .on_mouse_down_out(move |_: &MouseDownEvent, _window, _cx| {
            on_down_out.set(None);
        })
        .on_mouse_up(
            MouseButton::Right,
            |event: &MouseUpEvent, window: &mut Window, cx| {
                cx.stop_propagation();
                window.show_window_menu(event.position);
            },
        )
}

/// Window options for mica-code's main window in hybrid mode.
///
/// `WindowDecorations::Server` is required: in the reviewed hybrid mode the
/// compositor, not GPUI, owns Minimize/Maximize/Close.
pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            None,
            size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
            cx,
        )),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_ID.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: true,
        app_id: Some(APP_ID.into()),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        window_decorations: Some(WindowDecorations::Server),
        window_background: WindowBackgroundAppearance::Opaque,
        ..Default::default()
    }
}

#[cfg(test)]
fn ssd_cluster_left(window_width: f32) -> f32 {
    window_width - SSD_CLUSTER_WIDTH
}

#[cfg(test)]
fn in_ssd_cluster(x: f32, y: f32, window_width: f32) -> bool {
    x >= ssd_cluster_left(window_width) && x < window_width && y >= 0.0 && y < SSD_STRIP_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_is_the_reviewed_wayland_id() {
        assert_eq!(APP_ID, "mica-code");
    }

    #[test]
    fn row_search_and_ssd_metrics_match_the_reference() {
        assert_eq!(ROW_HEIGHT, 48.0);
        assert_eq!(SEARCH_HEIGHT, 32.0);
        assert_eq!(SSD_STRIP_HEIGHT, 32.0);
        assert_eq!(SSD_BUTTON_WIDTH, 46.0);
        assert_eq!(SSD_CLUSTER_WIDTH, 138.0);
        assert_eq!(ROW_HEIGHT - SEARCH_HEIGHT, 16.0);
    }

    #[test]
    fn search_width_matches_the_reference_clamps() {
        assert_eq!(search_width(500.0), 240.0);
        assert_eq!(search_width(700.0), 340.0);
        assert_eq!(search_width(1114.0), 440.0);
        assert_eq!(search_width(1600.0), 440.0);
    }

    #[test]
    fn small_jitter_does_not_start_a_move() {
        assert!(!exceeds_slop(0.0, 0.0));
        assert!(!exceeds_slop(4.0, -4.0));
        assert!(exceeds_slop(4.1, 0.0));
        assert!(exceeds_slop(0.0, -5.0));
    }

    #[test]
    fn double_click_uses_even_click_counts() {
        assert!(!is_double_click(0));
        assert!(!is_double_click(1));
        assert!(is_double_click(2));
        assert!(!is_double_click(3));
        assert!(is_double_click(4));
    }

    #[test]
    fn ssd_cluster_hit_test_covers_only_the_top_right_strip() {
        let width = 1000.0;
        assert!(in_ssd_cluster(862.0, 0.0, width));
        assert!(in_ssd_cluster(999.0, 31.0, width));
        assert!(!in_ssd_cluster(861.0, 0.0, width));
        assert!(!in_ssd_cluster(0.0, 16.0, width));
        assert!(!in_ssd_cluster(999.0, 32.0, width));
        assert!(!in_ssd_cluster(999.0, ROW_HEIGHT - 1.0, width));
        assert!(!in_ssd_cluster(1000.0, 0.0, width));
        assert!(!in_ssd_cluster(900.0, -1.0, width));
    }
}
