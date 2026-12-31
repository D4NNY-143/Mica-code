//! Shared metrics and client input for Mica's hybrid server-decoration row.
//!
//! The compositor draws only the three SSD buttons in the top-right 32 px
//! strip. The app owns the remaining input, including window movement.

use std::{cell::Cell, rc::Rc};

use gpui::{
    ElementId, InteractiveElement as _, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Styled as _, Window, div, px,
};

pub const ROW_HEIGHT: f32 = 48.0;
pub const SEARCH_HEIGHT: f32 = 32.0;
pub const SSD_STRIP_HEIGHT: f32 = 32.0;
pub const SSD_BUTTON_WIDTH: f32 = 46.0;
pub const SSD_CLUSTER_WIDTH: f32 = 3.0 * SSD_BUTTON_WIDTH;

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

/// The app-owned row behind all controls, over its full width and height.
///
/// Add it as the first child of the row. The compositor takes the input on its
/// own 138x32 buttons, so no inset is needed for them. Every control above this
/// area must call `.occlude()`, otherwise a press on it also reaches this area.
///
/// The move starts on pointer motion, not on the press, so that the second
/// click of a double-click still reaches the app.
pub fn drag_area(id: impl Into<ElementId>, pending: PendingDrag) -> gpui::Stateful<gpui::Div> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_width_matches_the_reference_clamps() {
        assert_eq!(search_width(500.0), 240.0);
        assert_eq!(search_width(700.0), 340.0);
        assert_eq!(search_width(1114.0), 440.0);
        assert_eq!(search_width(1600.0), 440.0);
    }

    #[test]
    fn ssd_cluster_is_three_46_pixel_buttons() {
        assert_eq!(SSD_BUTTON_WIDTH * 3.0, 138.0);
        assert_eq!(SSD_CLUSTER_WIDTH, 138.0);
        assert_eq!(SSD_STRIP_HEIGHT, 32.0);
        assert_eq!(ROW_HEIGHT - SEARCH_HEIGHT, 16.0);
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
}
