# GPUI row example

This is the reference app's row structure, reduced to the hybrid-specific parts. `search_box()` and `history_buttons()` are target-specific controls; keep them as siblings above the drag area in hit-test order.

```rust
fn top_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
    div()
        .relative()
        .h(px(hybrid_chrome::ROW_HEIGHT)) // 48 px
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(BG) // #202020 in the dark reference
        // First child: below interactive controls in hit-test order.
        // `pending_drag: hybrid_chrome::PendingDrag` is a field of the view
        // (initialise with `Default::default()`).
        .child(hybrid_chrome::drag_area("top-bar-drag", self.pending_drag.clone()))
        // Every control calls `.occlude()`, here or inside its builder.
        .child(self.search_box(window, cx).occlude())
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(180.))
                .h_full()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                // Only the buttons occlude; the title text stays draggable.
                .child(self.history_buttons(cx).occlude())
                .child(div().text_size(px(13.)).text_color(TEXT).child("Einstellungen")),
        )
        // No spacer: keep controls out of the top-right 138×32 pixels.
}
```

The search pill uses these metrics:

```rust
div()
    .occlude() // a press here must not reach the drag area
    .flex_none()
    .h(px(hybrid_chrome::SEARCH_HEIGHT)) // 32 px; centered by the 48 px row
    .w(px(self.search_width(window)))   // (width - 360).clamp(240, 440)
    .pl(px(12.))
    .pr(px(14.))
    .flex()
    .items_center()
    .gap(px(8.))
    .rounded(px(16.))
    .border_1()
    .bg(if focused { CONTROL_HOVER } else { CONTROL })
    .border_color(if focused { ACCENT } else { CONTROL_BORDER })
    // search icon, input, and optional clear button follow here
```

For the reference dark colors, `CONTROL` is white with alpha `0x0f` over `BG = #202020`, producing `#2d2d2d` in the reference GPUI build. Measure the target toolkit rather than assuming identical alpha quantization.

The search flyout is absolutely positioned at root `y=46`, centered, and has the same width as the pill:

```rust
div()
    .absolute()
    .top(px(46.))
    .left(px(0.))
    .right(px(0.))
    .flex()
    .justify_center()
    .child(
        div()
            .occlude()
            .w(px(self.search_width(window)))
            .max_h(px(328.))
            .overflow_y_scroll()
            // flyout background, border, and results
    )
```

## Offset checklist

- Row: 48 px; search: 32 px at `y=8..39`; SSD buttons: 32 px at `y=0..31`.
- SSD area: top-right 138×32 px, three 46 px buttons; place no controls there.
- Search flyout: root `y=46`.
- In the reference sidebar, the account block starts 16 px below the row and the navigation list 96 px below the row. These are app-specific offsets, not compositor rules.
- If the row height changes, recalculate all of these offsets and retest dragging and hit testing.
