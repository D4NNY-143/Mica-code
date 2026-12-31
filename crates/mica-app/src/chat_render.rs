use super::*;
use gpui_kit::base::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use mica_domain::activity::file_activities;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
    input::{Input, Textarea},
    label::Label,
    menu::{ContextMenuExt as _, PopupMenuItem},
    popover::{Popover, PopoverState},
    progress::ProgressCircle,
    slider::Slider,
    switch::Switch,
};
use mica_domain::{
    ContextCategoryKind, format_percent, format_tokens_compact, format_tokens_detail,
};
use mica_domain::usage::estimate_tokens;
#[cfg(not(target_os = "linux"))]
use gpui_kit::component::TitleBar;

fn left_button_content(label: String) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_left()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(label)
}

fn sidebar_icon_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    cx: &App,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .w(px(32.0))
        .h(px(32.0))
        .rounded_full()
        .accessibility_id(id)
        .accessibility_label(label)
        .child(
            Icon::new(icon)
                .size(px(16.0))
                .text_color(cx.theme().muted_foreground),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisualContextKind {
    Messages,
    Thinking,
    Tools,
    Setup(ContextCategoryKind),
    Unassigned,
}

#[derive(Clone)]
struct VisualContextCategory {
    kind: VisualContextKind,
    tokens: u64,
    estimated: bool,
}

impl MicaApp {
    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> Div {
        let sessions = self.sessions.clone();
        let active_id = self.active_session_id;
        let app = cx.entity().downgrade();
        let session_rows: Vec<AnyElement> = sessions
            .iter()
            .map(|session| {
                let id = session.id;
                let active = Some(id) == active_id;
                let mut button = Button::new(format!("session-{id}"))
                    .ghost()
                    .small()
                    .w_full()
                    .h(px(30.0))
                    .justify_start()
                    .px_2()
                    .accessibility_id(format!("session-{id}"))
                    .accessibility_label(session.title.clone())
                    .child(left_button_content(session.title.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_session(id, window, cx);
                    }));
                if active {
                    button = button.bg(cx.theme().secondary);
                }
                let menu_app = app.clone();
                div()
                    .id(format!("session-row-{id}"))
                    .w_full()
                    .context_menu(move |menu, _, _| {
                        let menu_app = menu_app.clone();
                        menu.item(
                            PopupMenuItem::new("Chat löschen")
                                .icon(Icon::new(IconName::Trash))
                                .danger()
                                .on_click(move |_, window, cx| {
                                    if let Err(error) = menu_app.update(cx, |app, app_cx| {
                                        app.delete_session(id, window, app_cx);
                                    }) {
                                        eprintln!("Chat-Löschung konnte nicht ausgelöst werden: {error}");
                                    }
                                }),
                        )
                    })
                    .child(button)
                    .into_any_element()
            })
            .collect();

        v_flex()
            .w(px(236.0))
            .h_full()
            .flex_shrink_0()
            .p_2()
            .pt_3()
            .bg(cx.theme().sidebar)
            .text_color(cx.theme().sidebar_foreground)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        sidebar_icon_button(
                            "sidebar-collapse",
                            IconName::PanelLeft,
                            "Menü schließen",
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                    )
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .pt_4()
                    .pb_2()
                    .child(img("assets/mica-code-256.png").w(px(22.0)).h(px(22.0)))
                    .child(
                        Label::new("Mica-code")
                            .id("sidebar-title")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD),
                    ),
            )
            .child(
                Label::new("Chats")
                    .id("chats-section")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .px_2()
                    .pt_2()
                    .pb_1(),
            )
            .child(
                Button::new("new-chat")
                    .ghost()
                    .small()
                    .accessibility_id("new-chat")
                    .w_full()
                    .h(px(32.0))
                    .justify_start()
                    .gap_2()
                    .px_2()
                    .accessibility_label("Neuer Chat")
                    .child(
                        Icon::new(IconName::SquarePen)
                            .size(px(15.0))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(Label::new("Neuer Chat").text_sm())
                    .on_click(cx.listener(|this, _, _, cx| this.new_chat(cx))),
            )
            .child(
                v_flex()
                    .id("session-list")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap_0()
                    .pt_1()
                    .overflow_y_scroll()
                    .children(session_rows),
            )
            .child(
                Button::new("open-settings")
                    .ghost()
                    .small()
                    .w_full()
                    .h(px(36.0))
                    .justify_start()
                    .gap_2()
                    .px_2()
                    .accessibility_label("Einstellungen")
                    .child(
                        Icon::new(IconName::Settings)
                            .size(px(15.0))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(Label::new("Einstellungen").text_sm())
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            )
    }

    fn context_ring(id: &'static str, occupancy: f64, cx: &App) -> ProgressCircle {
        let percent = (occupancy * 100.0).round().clamp(0.0, 100.0) as f32;
        ProgressCircle::new(id)
            .value(percent)
            .color(cx.theme().muted_foreground)
            .accessibility_id(id)
            .accessibility_label(format!("Kontext: {percent}%"))
    }

    fn extension_row(
        id: &'static str,
        label: &'static str,
        count: String,
        icon: IconName,
        page: SettingsPage,
        app: WeakEntity<MicaApp>,
        popover: WeakEntity<PopoverState>,
        cx: &App,
    ) -> Button {
        Button::new(id)
            .ghost()
            .small()
            .w_full()
            .justify_start()
            .accessibility_label(label)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(icon)
                            .size(px(15.0))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(Label::new(label).id(format!("{id}-label")).text_sm())
                    .child(div().flex_1())
                    .child(
                        Label::new(count)
                            .id(format!("{id}-count"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(13.0))
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .on_click(move |_, window, cx| {
                let _ = popover.update(cx, |state, cx| state.dismiss(window, cx));
                let _ = app.update(cx, |app, cx| {
                    app.open_settings_page(page, cx);
                });
            })
    }

    fn render_header(&mut self, cx: &mut Context<Self>) -> Div {
        let session = self.active_session().cloned();
        let snapshot = self.current_context_snapshot();
        let context_tokens = snapshot.total_tokens();
        let total_estimated = snapshot.total_estimated() && context_tokens > 0;
        let model = self.current_model();
        let context_length = model
            .as_ref()
            .and_then(|model| model.loaded_context_length.or(model.context_window));
        let occupancy = context_length
            .filter(|length| *length > 0)
            .map(|length| context_tokens as f64 / length as f64)
            .unwrap_or(0.0);
        let primary_metric = format!(
            "{}{}",
            if total_estimated { "~" } else { "" },
            format_tokens_compact(context_tokens)
        );

        let cost = self.current_cost_label();
        let trigger_label = cost.as_ref().map_or_else(
            || format!("Kontext öffnen: {primary_metric}"),
            |cost| format!("Kontext öffnen: {primary_metric} · {cost}"),
        );
        let mcp_total = self.config.mcp_servers.len();
        let mcp_enabled = self
            .config
            .mcp_servers
            .iter()
            .filter(|server| server.enabled)
            .count();
        let mcp_count = if mcp_enabled == mcp_total {
            mcp_enabled.to_string()
        } else {
            format!("{mcp_enabled}/{mcp_total}")
        };
        let app = cx.entity().downgrade();
        let mut usage_content = h_flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .child(Self::context_ring("usage-context-ring", occupancy, cx))
            .child(
                Label::new(primary_metric)
                    .id("usage-primary-metric")
                    .text_sm(),
            );
        if let Some(cost) = cost.clone() {
            usage_content = usage_content
                .child(
                    div()
                        .w(px(6.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .child(
                            Label::new("·")
                                .text_sm()
                                .text_color(cx.theme().muted_foreground),
                        ),
                )
                .child(
                    Label::new(cost)
                        .id("usage-header-cost")
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                );
        }

        let mut right = h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("usage-trigger")
                    .ghost()
                    .small()
                    .h(px(28.0))
                    .px(px(6.0))
                    .rounded_md()
                    .accessibility_label(trigger_label)
                    .child(usage_content)
                    .on_click(cx.listener(|this, _, _, cx| this.open_context(cx)))
                    .when(cfg!(target_os = "linux"), |this| this.occlude()),
            )
            .child(
                Popover::new("extensions-popover")
                    .anchor(Anchor::TopRight)
                    .trigger(
                        Button::new("extensions-trigger")
                            .ghost()
                            .small()
                            .accessibility_label("Erweiterungen")
                            .child(
                                Icon::new(IconName::Blocks)
                                    .size(px(16.0))
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .when(cfg!(target_os = "linux"), |this| this.occlude()),
                    )
                    .content(move |_, _, cx| {
                        let popover = cx.entity().downgrade();
                        v_flex()
                            .w(px(280.0))
                            .gap_1()
                            .p_2()
                            .bg(cx.theme().popover)
                            .text_color(cx.theme().popover_foreground)
                            .rounded_md()
                            .child(
                                Label::new("Erweiterungen")
                                    .id("extensions-title")
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(Self::extension_row(
                                "extensions-mcp",
                                "MCP",
                                mcp_count.clone(),
                                IconName::Workflow,
                                SettingsPage::Mcp,
                                app.clone(),
                                popover.clone(),
                                cx,
                            ))
                    }),
            );
        if !self.sidebar_open && !self.show_settings {
            right = right.child(
                Button::new("toggle-sidebar")
                    .ghost()
                    .small()
                    .accessibility_label(if self.sidebar_open { "Menü schließen" } else { "Menü" })
                    .child(
                        Icon::new(IconName::PanelLeft)
                            .size(px(16.0))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                    .when(cfg!(target_os = "linux"), |this| this.occlude()),
            );
        }
        let active_streaming = self
            .streaming
            .as_ref()
            .is_some_and(|stream| Some(stream.session_id) == self.active_session_id);
        if self.streaming.is_some() && (self.show_settings || !active_streaming) {
            right = right.child(
                Button::new("stop-stream")
                    .outline()
                    .small()
                    .label(if active_streaming { "Stopp" } else { "Hintergrund stoppen" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.abort_stream();
                        this.status = Some("Abbruch angefordert.".into());
                        cx.notify();
                    }))
                    .when(cfg!(target_os = "linux"), |this| this.occlude()),
            );
        }
        let left = if self.show_settings {
            h_flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("close-settings")
                        .ghost()
                        .small()
                        .label("Zurück zur App")
                        .on_click(cx.listener(|this, _, _, cx| this.close_settings(cx)))
                        .when(cfg!(target_os = "linux"), |this| this.occlude()),
                )
                .child(
                    Label::new(self.settings_page.title())
                        .id("settings-header-title")
                        .text_sm(),
                )
        } else {
            let title = session
                .as_ref()
                .map(|session| session.title.clone())
                .unwrap_or_else(|| "Neuer Chat".into());
            let mut left = h_flex().items_center().gap_1();
            if !self.sidebar_open {
                left = left
                    .child(
                        Button::new("header-new-chat")
                            .ghost()
                            .small()
                            .label("+ Neu")
                            .on_click(cx.listener(|this, _, _, cx| this.new_chat(cx)))
                            .when(cfg!(target_os = "linux"), |this| this.occlude()),
                    )
                    .child(img("assets/mica-code-256.png").w(px(20.0)).h(px(20.0)));
            }
            left.child(
                Label::new(title)
                    .id("header-session-title")
                    .text_sm()
                    .max_w(px(360.0)),
            )
        };

        h_flex()
            .w_full()
            .h_full()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(left)
            .child(right)
            // Keep controls out of the compositor's top-right 138x32 strip.
            // The remaining 12 px preserve the normal header padding.
            .when(cfg!(target_os = "linux"), |this| this.pr(px(150.0)))
    }

    fn visual_context_id(kind: VisualContextKind) -> &'static str {
        match kind {
            VisualContextKind::Messages => "messages",
            VisualContextKind::Thinking => "thinking",
            VisualContextKind::Tools => "tools",
            VisualContextKind::Setup(kind) => match kind {
                ContextCategoryKind::ToolCatalog => "tool-catalog",
                ContextCategoryKind::Agents => "agents",
                ContextCategoryKind::Skills => "skills",
                ContextCategoryKind::McpInstructions => "mcp-instructions",
                ContextCategoryKind::System => "system",
            },
            VisualContextKind::Unassigned => "unassigned",
        }
    }

    fn visual_context_label(kind: VisualContextKind) -> &'static str {
        match kind {
            VisualContextKind::Messages => "Nachrichten",
            VisualContextKind::Thinking => "Denken",
            VisualContextKind::Tools => "Werkzeuge",
            VisualContextKind::Setup(kind) => kind.label(),
            VisualContextKind::Unassigned => "Nicht zugeordnet",
        }
    }

    fn visual_context_short_label(kind: VisualContextKind) -> &'static str {
        match kind {
            VisualContextKind::Messages => "Chat",
            VisualContextKind::Thinking => "Denken",
            VisualContextKind::Tools => "Tools",
            VisualContextKind::Setup(ContextCategoryKind::ToolCatalog) => "Katalog",
            VisualContextKind::Setup(ContextCategoryKind::Agents) => "Regeln",
            VisualContextKind::Setup(ContextCategoryKind::Skills) => "Skills",
            VisualContextKind::Setup(ContextCategoryKind::McpInstructions) => "MCP",
            VisualContextKind::Setup(ContextCategoryKind::System) => "System",
            VisualContextKind::Unassigned => "Rest",
        }
    }

    fn visual_context_icon(kind: VisualContextKind) -> IconName {
        match kind {
            VisualContextKind::Messages => IconName::MessageSquare,
            VisualContextKind::Thinking => IconName::Sparkles,
            VisualContextKind::Tools => IconName::Workflow,
            VisualContextKind::Setup(ContextCategoryKind::ToolCatalog) => IconName::ListTree,
            VisualContextKind::Setup(ContextCategoryKind::Agents) => IconName::Globe,
            VisualContextKind::Setup(ContextCategoryKind::Skills) => IconName::Sparkles,
            VisualContextKind::Setup(ContextCategoryKind::McpInstructions) => IconName::Workflow,
            VisualContextKind::Setup(ContextCategoryKind::System) => IconName::SlidersHorizontal,
            VisualContextKind::Unassigned => IconName::Blocks,
        }
    }

    fn visual_context_color(kind: VisualContextKind, cx: &App) -> Hsla {
        match kind {
            VisualContextKind::Messages => cx.theme().primary,
            VisualContextKind::Thinking => rgb(0xa855f7).into(),
            VisualContextKind::Tools => rgb(0x22c55e).into(),
            VisualContextKind::Setup(ContextCategoryKind::ToolCatalog) => cx.theme().primary,
            VisualContextKind::Setup(ContextCategoryKind::Agents) => rgb(0xd97706).into(),
            VisualContextKind::Setup(ContextCategoryKind::Skills) => rgb(0xdb2777).into(),
            VisualContextKind::Setup(ContextCategoryKind::McpInstructions) => rgb(0x0891b2).into(),
            VisualContextKind::Setup(ContextCategoryKind::System) => cx.theme().muted_foreground,
            VisualContextKind::Unassigned => cx.theme().muted_foreground,
        }
    }

    fn account_visual_message(
        message: &Message,
        message_tokens: &mut u64,
        thinking_tokens: &mut u64,
        tool_tokens: &mut u64,
    ) {
        if message.role == Role::System {
            return;
        }
        let mut base = estimate_tokens(&message.content);
        if let Some(name) = &message.name {
            base = base.saturating_add(estimate_tokens(name));
        }
        if message.role == Role::Tool {
            *tool_tokens = (*tool_tokens).saturating_add(base);
        } else {
            *message_tokens = (*message_tokens).saturating_add(base);
        }
        if let Some(reasoning) = &message.reasoning {
            *thinking_tokens = (*thinking_tokens).saturating_add(estimate_tokens(reasoning));
        }
        for call in &message.tool_calls {
            let tokens = estimate_tokens(&call.name).saturating_add(estimate_tokens(&call.arguments));
            *tool_tokens = (*tool_tokens).saturating_add(tokens);
        }
    }

    fn visual_context_categories(&self, snapshot: &ContextSnapshot) -> Vec<VisualContextCategory> {
        let mut message_tokens = 0u64;
        let mut thinking_tokens = 0u64;
        let mut tool_tokens = 0u64;
        if let Some(session) = self.active_session() {
            for message in &session.messages {
                Self::account_visual_message(
                    message,
                    &mut message_tokens,
                    &mut thinking_tokens,
                    &mut tool_tokens,
                );
            }
        }
        if let Some(stream) = self
            .streaming
            .as_ref()
            .filter(|stream| Some(stream.session_id) == self.active_session_id)
        {
            for step in &stream.completed_steps {
                Self::account_visual_message(
                    &step.message,
                    &mut message_tokens,
                    &mut thinking_tokens,
                    &mut tool_tokens,
                );
            }
            for tool in &stream.tools {
                if tool.step == stream.current_step {
                    let tokens = estimate_tokens(&tool.call.name)
                        .saturating_add(estimate_tokens(&tool.call.arguments));
                    tool_tokens = tool_tokens.saturating_add(tokens);
                }
                if let Some(output) = &tool.output {
                    tool_tokens = tool_tokens.saturating_add(estimate_tokens(output));
                }
            }
            thinking_tokens = thinking_tokens.saturating_add(estimate_tokens(&stream.reasoning));
            message_tokens = message_tokens.saturating_add(estimate_tokens(&stream.text));
        }

        let mut categories = Vec::new();
        for (kind, tokens) in [
            (VisualContextKind::Messages, message_tokens),
            (VisualContextKind::Thinking, thinking_tokens),
            (VisualContextKind::Tools, tool_tokens),
        ] {
            if tokens > 0 {
                categories.push(VisualContextCategory {
                    kind,
                    tokens,
                    estimated: true,
                });
            }
        }
        categories.extend(snapshot.categories.iter().filter_map(|category| {
            (category.loaded && category.tokens > 0).then_some(VisualContextCategory {
                kind: VisualContextKind::Setup(category.kind),
                tokens: category.tokens,
                estimated: category.estimated,
            })
        }));
        let categorized = categories
            .iter()
            .fold(0u64, |total, category| total.saturating_add(category.tokens));
        let total = snapshot.total_tokens().max(categorized);
        if total > categorized {
            categories.push(VisualContextCategory {
                kind: VisualContextKind::Unassigned,
                tokens: total - categorized,
                estimated: snapshot.total_estimated(),
            });
        }
        categories
    }

    fn context_section_header(
        id: &str,
        title: &str,
        value: Option<String>,
        cx: &App,
    ) -> Div {
        let mut row = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                Label::new(title.to_string())
                    .id(id.to_string())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        if let Some(value) = value {
            row = row.child(
                Label::new(value)
                    .id(format!("{id}-value"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        row
    }

    fn context_category_row(
        category: &VisualContextCategory,
        total: u64,
        cx: &App,
    ) -> Div {
        let id = format!(
            "context-category-{}",
            Self::visual_context_id(category.kind)
        );
        let fraction = if total > 0 {
            category.tokens as f64 / total as f64
        } else {
            0.0
        };
        let color = Self::visual_context_color(category.kind, cx);
        let mut progress = div()
            .w(px(120.0))
            .h(px(3.0))
            .flex_shrink_0()
            .bg(cx.theme().secondary)
            .rounded_full();
        if fraction > 0.0 {
            progress = progress.child(
                div()
                    .w(relative((fraction as f32).clamp(0.0, 1.0)))
                    .h_full()
                    .bg(color)
                    .rounded_full(),
            );
        }

        h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::new(Self::visual_context_icon(category.kind)).size(px(14.0)).text_color(color))
            .child(
                Label::new(Self::visual_context_label(category.kind))
                    .id(format!("{id}-label"))
                    .text_xs(),
            )
            .children(category.estimated.then_some(
                Label::new("~")
                    .id(format!("{id}-estimated"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            ))
            .child(div().flex_1())
            .child(progress)
            .child(
                Label::new(format_tokens_detail(category.tokens))
                    .id(format!("{id}-value"))
                    .w(px(64.0))
                    .text_xs()
                    .text_right(),
            )
            .child(
                Label::new(format_percent(fraction))
                    .id(format!("{id}-percent"))
                    .w(px(56.0))
                    .text_xs()
                    .text_right()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    fn context_segment(category: &VisualContextCategory, total: u64, cx: &App) -> Div {
        let fraction = if total > 0 {
            category.tokens as f64 / total as f64
        } else {
            0.0
        };
        let id = Self::visual_context_id(category.kind);
        let foreground: Hsla = rgb(0xffffff).into();
        let mut segment = v_flex()
            .w(relative((fraction as f32).clamp(0.0, 1.0)))
            .h(px(72.0))
            .p_2()
            .justify_between()
            .bg(Self::visual_context_color(category.kind, cx))
            .border_r_1()
            .border_color(cx.theme().background);
        if fraction >= 0.06 {
            segment = segment
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(Self::visual_context_icon(category.kind)).size(px(12.0)).text_color(foreground))
                        .child(
                            Label::new(Self::visual_context_short_label(category.kind))
                                .id(format!("context-segment-{id}-label"))
                                .text_xs()
                                .whitespace_nowrap()
                                .text_color(foreground),
                        ),
                )
                .child(
                    h_flex()
                        .items_end()
                        .justify_between()
                        .gap_1()
                        .child(
                            Label::new(format_percent(fraction))
                                .id(format!("context-segment-{id}-percent"))
                                .text_sm()
                                .text_color(foreground),
                        )
                        .child(
                            Label::new(format_tokens_compact(category.tokens))
                                .id(format!("context-segment-{id}-tokens"))
                                .text_xs()
                                .text_color(foreground),
                        ),
                );
        }
        segment
    }

    fn context_history_chart(
        history: &[ContextSnapshot],
        tab: ContextTab,
        cx: &App,
    ) -> Div {
        let start = history.len().saturating_sub(24);
        let samples = &history[start..];
        let values = samples
            .iter()
            .enumerate()
            .map(|(offset, snapshot)| match tab {
                ContextTab::Growth => {
                    let index = start + offset;
                    if index == 0 {
                        snapshot.total_tokens()
                    } else {
                        snapshot
                            .total_tokens()
                            .saturating_sub(history[index - 1].total_tokens())
                    }
                }
                ContextTab::Total => snapshot.total_tokens(),
                ContextTab::Cache => snapshot
                    .usage
                    .map(|usage| usage.cached_tokens)
                    .unwrap_or(0),
            })
            .collect::<Vec<_>>();
        let maximum = values.iter().copied().max().unwrap_or(0).max(1);
        let color: Hsla = if tab == ContextTab::Cache {
            rgb(0x0891b2).into()
        } else {
            cx.theme().primary
        };
        let bars = samples
            .iter()
            .zip(values.iter())
            .map(|(_, value)| {
                let height = if *value == 0 {
                    1.0
                } else {
                    (*value as f64 / maximum as f64 * 80.0).max(2.0) as f32
                };
                v_flex()
                    .flex_1()
                    .h_full()
                    .justify_end()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(18.0))
                            .h(px(height))
                            .bg(color)
                            .rounded_md(),
                    )
            })
            .collect::<Vec<_>>();
        let captions = if let (Some(first), Some(last)) = (values.first(), values.last()) {
            h_flex()
                .w_full()
                .justify_between()
                .child(
                    Label::new(format!(
                        "#{} · {}",
                        start + 1,
                        format_tokens_detail(*first)
                    ))
                    .id("context-chart-first")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Label::new(format!(
                        "#{} · {}",
                        start + samples.len(),
                        format_tokens_detail(*last)
                    ))
                    .id("context-chart-last")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
                )
        } else {
            h_flex()
        };

        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .h(px(88.0))
                    .items_end()
                    .gap_1()
                    .children(bars),
            )
            .child(captions)
    }

    fn render_context(&mut self, cx: &mut Context<Self>) -> Div {
        let snapshot = self.current_context_snapshot();
        let history = self.current_context_history();
        let raw = self.current_context_raw(&snapshot, &history);
        let selected_tab = self.context_tab;
        let show_raw = self.show_context_raw;
        let model = self.current_model();
        let context_length = model
            .as_ref()
            .and_then(|model| model.loaded_context_length.or(model.context_window));
        let total = snapshot.total_tokens();
        let setup_total = snapshot.setup_tokens();
        let visual_categories = self.visual_context_categories(&snapshot);
        let visual_total = visual_categories
            .iter()
            .fold(0u64, |sum, category| sum.saturating_add(category.tokens))
            .max(total)
            .max(1);
        let occupancy = context_length
            .filter(|length| *length > 0)
            .map(|length| total as f64 / length as f64)
            .unwrap_or(0.0);
        let estimated_mark = if snapshot.total_estimated() && total > 0 {
            "~"
        } else {
            ""
        };
        let occupancy_summary = if context_length.is_some() {
            format!("{estimated_mark}{}", format_percent(occupancy))
        } else {
            format!("{estimated_mark}{}", format_tokens_compact(total))
        };
        let token_summary = context_length.map(|length| {
            format!(
                "{estimated_mark}{} / {}",
                format_tokens_compact(total),
                format_tokens_compact(length as u64)
            )
        });
        let usage = self.current_usage();
        let cache_summary = usage
            .cache_hit_rate()
            .map(|rate| format!("Cache-Treffer {:.2}%", rate * 100.0).replace('.', ","))
            .unwrap_or_else(|| "Cache-Treffer —".into());
        let tabs = ContextTab::ALL
            .into_iter()
            .enumerate()
            .map(|(index, tab)| {
                let button = Button::new(format!("context-view-tab-{index}"))
                    .small()
                    .label(tab.title());
                let button = if selected_tab == tab {
                    button.primary()
                } else {
                    button.outline()
                };
                button
                    .accessibility_label(tab.title())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_context_tab(tab, cx);
                    }))
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        let rail_total = context_length
            .filter(|length| *length > 0)
            .map(|length| (length as u64).max(total))
            .unwrap_or(visual_total)
            .max(1);
        let compaction_trigger = context_length
            .filter(|length| *length > 0)
            .map(|length| {
                let reserve = 16_000u32.max((length as f64 * 0.15).round() as u32);
                u64::from(length.saturating_sub(reserve).max(1))
            });
        let mut occupancy_bar = h_flex()
            .id("context-occupancy-segments")
            .role(gpui_kit::Role::Group)
            .accessibility_id("context-occupancy-segments")
            .absolute()
            .top(px(2.0))
            .w_full()
            .h(px(4.0))
            .gap(px(1.0))
            .overflow_hidden()
            .rounded_full()
            .bg(cx.theme().secondary);
        for category in &visual_categories {
            let fraction = category.tokens as f64 / rail_total as f64;
            if fraction >= 0.0025 {
                occupancy_bar = occupancy_bar.child(
                    div()
                        .w(relative(fraction as f32))
                        .h_full()
                        .flex_shrink_0()
                        .bg(Self::visual_context_color(category.kind, cx)),
                );
            }
        }
        let mut occupancy_rail = div()
            .id("context-occupancy-rail")
            .role(gpui_kit::Role::Group)
            .accessibility_id("context-occupancy-rail")
            .relative()
            .w_full()
            .h(px(8.0))
            .child(occupancy_bar);
        if let Some(trigger) = compaction_trigger.filter(|trigger| *trigger < rail_total) {
            let fraction = trigger as f64 / rail_total as f64;
            occupancy_rail = occupancy_rail.child(
                h_flex()
                    .id("context-warning-marker")
                    .role(gpui_kit::Role::Group)
                    .accessibility_id("context-warning-marker")
                    .absolute()
                    .inset_0()
                    .items_center()
                    .child(div().w(relative(fraction as f32)).h_full())
                    .child(
                        div()
                            .id("context-warning-marker-tick")
                            .role(gpui_kit::Role::Group)
                            .accessibility_id("context-warning-marker-tick")
                            .w(px(1.5))
                            .h_full()
                            .bg(cx.theme().muted_foreground)
                            .opacity(0.85),
                    )
                    .child(div().flex_1()),
            );
        }

        let mut summary_content = h_flex()
            .items_center()
            .gap_2()
            .child(Self::context_ring("context-summary-ring", occupancy, cx))
            .child(
                Label::new(occupancy_summary)
                    .id("context-summary-percent")
                    .text_base()
                    .font_weight(FontWeight::MEDIUM),
            );
        if let Some(token_summary) = token_summary {
            summary_content = summary_content
                .child(
                    Label::new("·")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Label::new(token_summary)
                        .id("context-summary")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                );
        }
        summary_content = summary_content
            .child(
                Label::new("·")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Label::new(cache_summary)
                    .id("context-cache-hit")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );

        let mut content = v_flex()
            .w_full()
            .gap_4()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(summary_content)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("context-raw-toggle")
                                    .ghost()
                                    .small()
                                    .accessibility_label(if show_raw {
                                        "Rohdaten ausblenden"
                                    } else {
                                        "Rohdaten anzeigen"
                                    })
                                    .label("Rohdaten")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_context_raw(cx);
                                    })),
                            )
                            .child(
                                Button::new("context-raw-export")
                                    .ghost()
                                    .small()
                                    .accessibility_label("Rohdaten exportieren")
                                    .child(
                                        Icon::new(IconName::Download)
                                            .size(px(14.0))
                                            .text_color(cx.theme().muted_foreground),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_context_raw(cx);
                                    })),
                            ),
                    ),
            )
            .child(occupancy_rail)
            .child(Self::context_section_header(
                "context-usage-title",
                "Genutzter Kontext",
                None,
                cx,
            ));

        let mut segments = h_flex().w_full().h(px(72.0)).gap_0().rounded_md();
        if visual_categories.is_empty() {
            segments = segments.child(
                v_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().secondary)
                    .child(
                        Label::new("Noch keine Request-Kategorien geladen")
                            .id("context-segments-empty")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            );
        } else {
            for category in &visual_categories {
                segments = segments.child(Self::context_segment(category, visual_total, cx));
            }
        }
        content = content.child(segments).child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    Label::new("Zuwachs über Zeit")
                        .id("context-history-title")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(h_flex().gap_1().children(tabs)),
        );
        content = content.child(Self::context_history_chart(&history, selected_tab, cx));
        if selected_tab == ContextTab::Cache
            && history.iter().all(|snapshot| snapshot.usage.is_none())
        {
            content = content.child(
                Label::new("Cache-Werte erscheinen nach der ersten Provider-Usage.")
                    .id("context-cache-empty")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        }

        let session_categories = visual_categories
            .iter()
            .filter(|category| {
                matches!(
                    category.kind,
                    VisualContextKind::Messages
                        | VisualContextKind::Thinking
                        | VisualContextKind::Tools
                )
            })
            .collect::<Vec<_>>();
        let session_total = session_categories
            .iter()
            .fold(0u64, |total, category| total.saturating_add(category.tokens));
        content = content
            .child(Self::context_section_header(
                "context-session-title",
                "Sitzung",
                Some(format_tokens_detail(session_total)),
                cx,
            ))
            .child(
                v_flex().w_full().children(
                    session_categories
                        .into_iter()
                        .map(|category| Self::context_category_row(category, visual_total, cx))
                        .collect::<Vec<_>>(),
                ),
            );

        let setup_estimated = setup_total > 0
            && snapshot
                .categories
                .iter()
                .any(|category| category.loaded && category.estimated);
        let setup_categories = visual_categories
            .iter()
            .filter(|category| {
                matches!(
                    category.kind,
                    VisualContextKind::Setup(_) | VisualContextKind::Unassigned
                )
            })
            .collect::<Vec<_>>();
        if !setup_categories.is_empty() {
            content = content
                .child(Self::context_section_header(
                    "context-setup-title",
                    "Setup & Regeln",
                    Some(format!(
                        "{}{}",
                        if setup_estimated { "~" } else { "" },
                        format_tokens_detail(setup_total)
                    )),
                    cx,
                ))
                .child(
                    v_flex().w_full().children(
                        setup_categories
                            .into_iter()
                            .map(|category| Self::context_category_row(category, visual_total, cx))
                            .collect::<Vec<_>>(),
                    ),
                );
        }

        if show_raw {
            let raw_text = serde_json::to_string_pretty(&raw)
                .unwrap_or_else(|error| format!("JSON-Fehler: {error}"));
            content = content
                .child(Self::context_section_header(
                    "context-raw-title",
                    "Rohdaten",
                    Some("JSON".into()),
                    cx,
                ))
                .child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .bg(cx.theme().muted)
                        .rounded_md()
                        .child(
                            Label::new(raw_text)
                                .id("context-raw-data")
                                .w_full()
                                .text_xs()
                                .selectable(true),
                        ),
                )
                .child(
                    Label::new("Enthält Zählwerte und Metadaten, keine Nachrichteninhalte oder Zugangsdaten.")
                        .id("context-raw-privacy")
                        .w_full()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                );
        }
        v_flex()
            .w(relative(0.55))
            .min_w(px(520.0))
            .max_w(px(820.0))
            .flex_shrink_0()
            .min_h_0()
            .h_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                h_flex()
                    .w_full()
                    .h(px(44.0))
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(Label::new("Kontext").id("context-panel-title").text_sm())
                    .child(div().flex_1())
                    .child(
                        Button::new("close-context")
                            .ghost()
                            .small()
                            .accessibility_label("Kontext schließen")
                            .child(
                                Icon::new(IconName::Close)
                                    .size(px(13.0))
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.close_context(cx))),
                    ),
            )
            .child(
                v_flex()
                    .id("context-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        h_flex().w_full().justify_center().child(
                            v_flex().w_full().max_w(px(780.0)).gap_4().p_4().child(content),
                        ),
                    ),
            )
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> Div {
        let content = if self.show_settings {
            self.render_settings(cx)
        } else {
            self.render_chat(cx)
        };
        let mut row = h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_stretch();
        if self.sidebar_open && !self.show_settings {
            row = row.child(self.render_sidebar(cx));
        }
        row = row.child(content);
        if self.show_context && !self.show_settings {
            row = row.child(self.render_context(cx));
        }
        row
    }

    pub(super) fn model_manager_content(
        app: WeakEntity<MicaApp>,
        popover: Option<WeakEntity<PopoverState>>,
        search: Entity<InputState>,
        config: AppConfig,
        models: Vec<ModelInfo>,
        models_loading: bool,
        expanded: HashSet<ProviderKind>,
        id_prefix: String,
        cx: &App,
    ) -> Div {
        let floating = popover.is_some();
        let query = search.read(cx).value().trim().to_lowercase();
        let selected_provider = config.selected_provider;
        let selected_model = config.provider(selected_provider).model;
        let matches = |value: &str| {
            query.is_empty() || value.to_lowercase().contains(&query)
        };
        let mut provider_sections: Vec<AnyElement> = Vec::new();

        for kind in ProviderKind::ALL {
            let provider_match = matches(kind.display_name());
            let provider_models = if kind == selected_provider {
                models
                    .iter()
                    .filter(|model| {
                        provider_match || matches(&model.name) || matches(&model.id)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            if !query.is_empty()
                && !provider_match
                && provider_models.is_empty()
                && !(kind == selected_provider && models_loading)
            {
                continue;
            }
            let is_expanded = expanded.contains(&kind)
                || (!query.is_empty() && (provider_match || !provider_models.is_empty()));
            let provider_icon = match kind {
                ProviderKind::LmStudio => IconName::Cuboid,
                ProviderKind::Mistral => IconName::Sparkles,
                ProviderKind::OpenRouter => IconName::Globe,
                ProviderKind::ClinePass => IconName::Workflow,
            };
            let header_app = app.clone();
            let header = Button::new(format!("{id_prefix}-provider-{}", kind.as_str()))
                .ghost()
                .small()
                .w_full()
                .justify_start()
                .accessibility_label(format!("Anbieter {}", kind.display_name()))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(if is_expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(13.0))
                            .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            Icon::new(provider_icon)
                                .size(px(15.0))
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            Label::new(kind.display_name())
                                .id(format!("{id_prefix}-provider-{}-label", kind.as_str()))
                                .text_sm(),
                        )
                        .child(div().flex_1())
                        .children((kind == selected_provider).then_some(
                            Label::new("Ausgewählt")
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )),
                )
                .on_click(move |_, window, cx| {
                    let _ = header_app.update(cx, |app, cx| {
                        app.toggle_model_provider(kind, window, cx);
                    });
                });
            let mut section = v_flex().w_full().gap_1().child(header);

            if is_expanded {
                let mut list = v_flex().w_full().px_3().gap_1();
                if kind != selected_provider {
                    let load_app = app.clone();
                    list = list.child(
                        Button::new(format!("{id_prefix}-load-{}", kind.as_str()))
                            .ghost()
                            .small()
                            .w_full()
                            .justify_start()
                            .label("Modelle des Anbieters laden")
                            .on_click(move |_, window, cx| {
                                let _ = load_app.update(cx, |app, cx| {
                                    app.select_provider(kind, window, cx);
                                });
                            }),
                    );
                } else if models_loading && models.is_empty() {
                    list = list.child(
                        Label::new("Modelle werden geladen …")
                            .id(format!("{id_prefix}-loading-{}", kind.as_str()))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    );
                } else if provider_models.is_empty() {
                    list = list.child(
                        Label::new("Keine passenden Modelle gefunden.")
                            .id(format!("{id_prefix}-empty-{}", kind.as_str()))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    );
                }

                for (index, model) in provider_models.iter().enumerate() {
                    let model_id = model.id.clone();
                    let visible = !config.is_model_hidden(kind, &model_id);
                    let selected = model_id == selected_model;
                    let context = model
                        .loaded_context_length
                        .or(model.context_window)
                        .map(|length| format!(" · {}", format_tokens_compact(length as u64)))
                        .unwrap_or_default();
                    let label = if model.name == model.id {
                        format!("{}{}", model.name, context)
                    } else {
                        format!("{} · {}{}", model.name, model.id, context)
                    };
                    let row_app = app.clone();
                    let row_popover = popover.clone();
                    let row_model_id = model_id.clone();
                    let model_button = Button::new(format!(
                        "{id_prefix}-model-{}-{index}",
                        kind.as_str()
                    ))
                    .ghost()
                    .small()
                    .flex_1()
                    .min_w_0()
                    .justify_start()
                    .accessibility_label(label.clone())
                    .child(
                        left_button_content(label)
                            .text_color(if !visible {
                                cx.theme().muted_foreground
                            } else if selected {
                                cx.theme().primary
                            } else {
                                cx.theme().foreground
                            }),
                    )
                    .on_click(move |_, window, cx| {
                        if !visible {
                            return;
                        }
                        let _ = row_app.update(cx, |app, cx| {
                            app.select_model(kind, row_model_id.clone(), window, cx);
                        });
                        if let Some(popover) = &row_popover {
                            let _ = popover.update(cx, |state, cx| {
                                state.dismiss(window, cx);
                            });
                        }
                    });
                    let toggle_app = app.clone();
                    let toggle_model_id = model_id.clone();
                    let toggle = Switch::new(format!(
                        "{id_prefix}-visibility-{}-{index}",
                        kind.as_str()
                    ))
                    .small()
                    .accessibility_label(format!("{} sichtbar", model.name))
                    .checked(visible)
                    .on_change(move |requested: &bool, window, cx| {
                        let _ = toggle_app.update(cx, |app, cx| {
                            app.set_model_visible(
                                kind,
                                toggle_model_id.clone(),
                                *requested,
                                window,
                                cx,
                            );
                        });
                    });
                    list = list.child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .py_1()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(model_button)
                            .child(toggle),
                    );
                }
                section = section.child(list);
            }
            provider_sections.push(section.into_any_element());
        }

        let refresh_app = app.clone();
        let refresh = Button::new(format!("{id_prefix}-refresh"))
            .ghost()
            .small()
            .accessibility_label("Modelle aktualisieren")
            .child(Icon::new(IconName::RefreshCw).size(px(14.0)))
            .on_click(move |_, _, cx| {
                let _ = refresh_app.update(cx, |app, cx| app.refresh_models(cx));
            });
        let mut list = v_flex()
            .id(format!("{id_prefix}-providers"))
            .w_full()
            .gap_1()
            .children(provider_sections);
        if floating {
            list = list.max_h(px(420.0)).overflow_y_scroll();
        }

        let mut container = v_flex()
            .gap_3()
            .p_3()
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        Label::new("Modelle")
                            .id(format!("{id_prefix}-title"))
                            .text_lg(),
                    )
                    .child(
                        Label::new("Modelleinstellungen können hier konfiguriert werden.")
                            .id(format!("{id_prefix}-subtitle"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&search)
                                    .small()
                                    .aria_label("Modelle durchsuchen"),
                            ),
                    )
                    .child(refresh),
            )
            .child(list);
        if floating {
            container = container
                .w(px(620.0))
                .bg(cx.theme().popover)
                .text_color(cx.theme().popover_foreground)
                .border_1()
                .border_color(cx.theme().border)
                .rounded_lg();
        } else {
            container = container.w_full();
        }
        container
    }

    fn composer_model_content(
        app: WeakEntity<MicaApp>,
        popover: WeakEntity<PopoverState>,
        config: AppConfig,
        models: Vec<ModelInfo>,
        models_loading: bool,
        streaming: bool,
        effort_slider: Entity<SliderState>,
        cx: &App,
    ) -> Stateful<Div> {
        let kind = config.selected_provider;
        let selected_id = config.provider(kind).model;
        let effort = config.reasoning_effort;
        let selected = models
            .iter()
            .find(|model| model.id == selected_id)
            .cloned()
            .unwrap_or_else(|| {
                ModelInfo::new(
                    selected_id.clone(),
                    if selected_id.is_empty() {
                        "Modell wählen".into()
                    } else {
                        selected_id.clone()
                    },
                )
            });
        let provider_icon = match kind {
            ProviderKind::LmStudio => IconName::Cuboid,
            ProviderKind::Mistral => IconName::Sparkles,
            ProviderKind::OpenRouter => IconName::Globe,
            ProviderKind::ClinePass => IconName::Workflow,
        };
        let mut alternatives = models
            .iter()
            .filter(|model| {
                model.id != selected_id && !config.is_model_hidden(kind, &model.id)
            })
            .cloned()
            .collect::<Vec<_>>();
        alternatives.sort_by_key(|model| !model.loaded);
        alternatives.truncate(3);

        let mut rows = v_flex().w_full().gap_0().flex_shrink_0();
        for (index, model) in alternatives.iter().enumerate() {
            let row_app = app.clone();
            let row_popover = popover.clone();
            let model_id = model.id.clone();
            let description = if model.name == model.id {
                kind.display_name().to_string()
            } else {
                model.id.clone()
            };
            rows = rows.child(
                Button::new(format!("composer-quick-model-{index}"))
                    .ghost()
                    .small()
                    .w_full()
                    .h(px(44.0))
                    .flex_shrink_0()
                    .justify_start()
                    .px_2()
                    .py_1()
                    .accessibility_id(format!("composer-quick-model-{index}"))
                    .accessibility_label(format!("Modell {} wählen", model.name))
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .child(left_button_content(model.name.clone()).text_sm())
                            .child(
                                Label::new(description)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .whitespace_nowrap()
                                    .text_ellipsis(),
                            ),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = row_app.update(cx, |app, cx| {
                            app.select_model(kind, model_id.clone(), window, cx);
                        });
                        let _ = row_popover.update(cx, |state, cx| state.dismiss(window, cx));
                    }),
            );
        }
        for other_kind in ProviderKind::ALL.into_iter().filter(|other| *other != kind) {
            let settings = config.provider(other_kind);
            let row_app = app.clone();
            let row_popover = popover.clone();
            let title = if settings.model.is_empty() {
                other_kind.display_name().to_string()
            } else {
                settings.model.clone()
            };
            let description = if settings.model.is_empty() {
                format!("{} · Modelle laden", other_kind.display_name())
            } else {
                other_kind.display_name().to_string()
            };
            rows = rows.child(
                Button::new(format!("composer-quick-provider-{}", other_kind.as_str()))
                    .ghost()
                    .small()
                    .w_full()
                    .h(px(44.0))
                    .flex_shrink_0()
                    .justify_start()
                    .px_2()
                    .py_1()
                    .accessibility_id(format!("composer-quick-provider-{}", other_kind.as_str()))
                    .accessibility_label(format!("Anbieter {} wählen", other_kind.display_name()))
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .child(left_button_content(title).text_sm())
                            .child(
                                Label::new(description)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .whitespace_nowrap()
                                    .text_ellipsis(),
                            ),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = row_app.update(cx, |app, cx| {
                            app.select_provider(other_kind, window, cx);
                        });
                        let _ = row_popover.update(cx, |state, cx| state.dismiss(window, cx));
                    }),
            );
        }
        if models_loading && models.is_empty() {
            rows = rows.child(
                Label::new("Modelle werden geladen …")
                    .id("composer-models-loading")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .px_2()
                    .py_2(),
            );
        }

        let more_app = app.clone();
        let more_popover = popover.clone();
        v_flex()
            .id("composer-model-picker")
            .w(px(340.0))
            .max_h(px(440.0))
            .overflow_y_scroll()
            .gap_1()
            .p_2()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .child(
                v_flex()
                    .w_full()
                    .flex_shrink_0()
                    .gap_2()
                    .p_2()
                    .bg(cx.theme().secondary)
                    .rounded_md()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(provider_icon).size(px(17.0)))
                            .child(
                                Label::new(selected.name.clone())
                                    .id("composer-selected-model")
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .text_ellipsis(),
                            )
                            .child(div().flex_1())
                            .child(
                                Label::new(effort.display_name())
                                    .id("composer-effort-label")
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                Icon::new(IconName::Check)
                                    .size(px(14.0))
                                    .text_color(cx.theme().primary),
                            ),
                    )
                    .child(
                        Slider::new(&effort_slider)
                            .horizontal()
                            .disabled(streaming)
                            .w_full()
                            .h(px(20.0))
                            .bg(rgb(0xf97316))
                            .text_color(rgb(0xffffff))
                            .accessibility_label("Reasoning Effort")
                            .accessibility_id("composer-effort-slider"),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .child(
                                Label::new("Auto")
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                Label::new("Max")
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(rows)
            .child(
                Button::new("composer-more-models")
                    .ghost()
                    .small()
                    .w_full()
                    .flex_shrink_0()
                    .accessibility_id("composer-more-models")
                    .accessibility_label("Weitere Modelle")
                    .child(
                        Label::new("Weitere Modelle")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = more_popover.update(cx, |state, cx| state.dismiss(window, cx));
                        let _ = more_app.update(cx, |app, cx| {
                            app.open_settings_page(SettingsPage::Models, cx);
                        });
                    }),
            )
    }

    fn render_todos(
        &self,
        session_id: Uuid,
        todos: &[mica_domain::TodoItem],
        cx: &Context<Self>,
    ) -> Div {
        let mut list = v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(
                Label::new("Aufgaben")
                    .id(format!("todo-heading-{session_id}"))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD),
            );
        for (index, todo) in todos.iter().enumerate() {
            let (status, color) = match todo.status {
                mica_domain::TodoStatus::Pending => ("Offen", cx.theme().muted_foreground),
                mica_domain::TodoStatus::InProgress => ("In Arbeit", cx.theme().primary),
                mica_domain::TodoStatus::Completed => ("Erledigt", cx.theme().muted_foreground),
            };
            list = list.child(
                h_flex()
                    .id(format!("todo-item-{session_id}-{index}"))
                    .w_full()
                    .items_start()
                    .gap_2()
                    .child(
                        h_flex()
                            .w(px(18.0))
                            .h(px(18.0))
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .child(if todo.status == mica_domain::TodoStatus::Completed {
                                Icon::new(IconName::Check)
                                    .size(px(14.0))
                                    .text_color(color)
                                    .into_any_element()
                            } else {
                                Label::new(format!("{}.", index + 1))
                                    .id(format!("todo-number-{session_id}-{index}"))
                                    .text_xs()
                                    .text_color(color)
                                    .into_any_element()
                            }),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(
                                Label::new(todo.content.clone())
                                    .id(format!("todo-content-{session_id}-{index}"))
                                    .text_sm()
                                    .whitespace_normal()
                                    .text_color(if todo.status == mica_domain::TodoStatus::Completed {
                                        cx.theme().muted_foreground
                                    } else {
                                        cx.theme().foreground
                                    }),
                            )
                            .child(
                                Label::new(status)
                                    .id(format!("todo-status-{session_id}-{index}"))
                                    .text_xs()
                                    .text_color(color),
                            ),
                    ),
            );
        }
        list
    }

    fn render_presentations(&self, session: &Session, cx: &Context<Self>) -> Div {
        let mut list = v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(
                Label::new("Dateien für dich")
                    .id(format!("presentations-heading-{}", session.id))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD),
            );
        for (index, file) in session.presentations.iter().enumerate() {
            let path = file.path.clone();
            let mut card = v_flex()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(
                    Label::new(file.name.clone())
                        .id(format!("presentation-name-{}-{index}", session.id))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    Label::new(file.path.clone())
                        .id(format!("presentation-path-{}-{index}", session.id))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .whitespace_normal()
                        .selectable(true),
                );
            if let Some(description) = &file.description {
                card = card.child(
                    Label::new(description.clone())
                        .id(format!("presentation-description-{}-{index}", session.id))
                        .text_xs()
                        .whitespace_normal(),
                );
            }
            list = list.child(
                Button::new(format!("presentation-{}-{index}", session.id))
                    .ghost()
                    .small()
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .accessibility_id(format!("presentation-{}-{index}", session.id))
                    .accessibility_label(format!("Datei {} im Datei-Explorer öffnen", file.name))
                    .child(card)
                    .on_click(move |_, _, cx| {
                        cx.reveal_path(Path::new(&path));
                    }),
            );
        }
        list
    }

    fn render_code_project(&mut self, session: &Session, cx: &mut Context<Self>) -> Div {
        let path = session
            .project_root
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "Noch kein Projektordner ausgewählt".into());
        let deno_available = discover_deno(&self.runtime_tools_dir()).is_some();
        let sandbox_ready = deno_available && session.project_root.is_some();
        let busy = self.streaming.is_some() || self.code_run.is_some();
        v_flex()
            .w_full()
            .gap_1()
            .p_3()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::FolderOpen).size(px(15.0)))
                    .child(
                        Label::new(path)
                            .id("code-project-path")
                            .text_xs()
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis(),
                    )
                    .child(
                        Button::new("code-choose-folder")
                            .ghost()
                            .small()
                            .disabled(busy)
                            .accessibility_id("code-choose-folder")
                            .accessibility_label("Projektordner wählen")
                            .child(Icon::new(IconName::FolderOpen).size(px(14.0)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_project_folder(cx);
                            })),
                    )
                    .child(
                        Button::new("code-create-folder")
                            .ghost()
                            .small()
                            .disabled(busy)
                            .accessibility_id("code-create-folder")
                            .accessibility_label("Neuen Projektordner erstellen")
                            .child(Icon::new(IconName::FolderPlus).size(px(14.0)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_project_folder(cx);
                            })),
                    )
                    .child(
                        Button::new("code-console-toggle")
                            .ghost()
                            .small()
                            .accessibility_id("code-console-toggle")
                            .accessibility_label(if self.code_console_open {
                                "Sandbox-Konsole schließen"
                            } else {
                                "Sandbox-Konsole öffnen"
                            })
                            .child(Icon::new(IconName::Terminal).size(px(14.0)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_code_console(cx);
                            })),
                    ),
            )
            .child(
                Label::new(if session.project_root.is_none() {
                    "Wähle einen Projektordner; ohne Ordner wird kein Code ausgeführt."
                } else if deno_available {
                    "Deno-Sandbox: nur Projektordner · Netzwerk, Umgebung, System, Subprozesse und FFI blockiert · Timeout 120 s"
                } else {
                    "Deno-Laufzeit nicht gefunden; Code-Ausführung ist deaktiviert."
                })
                .id("code-sandbox-status")
                .text_xs()
                .text_color(if sandbox_ready {
                    cx.theme().muted_foreground
                } else {
                    cx.theme().danger
                }),
            )
    }

    fn render_chat(&mut self, cx: &mut Context<Self>) -> Div {
        let session = self.active_session().cloned();
        let model_label = self
            .current_model()
            .map(|model| model.name)
            .or_else(|| {
                session
                    .as_ref()
                    .map(|session| session.model.clone())
                    .filter(|model| !model.is_empty())
            })
            .unwrap_or_else(|| "Modell wählen".into());
        let reasoning_effort = session
            .as_ref()
            .map(|session| session.reasoning_effort)
            .unwrap_or(self.config.reasoning_effort);
        let plan_mode = session
            .as_ref()
            .is_some_and(|session| session.plan_mode);
        let code_mode = session
            .as_ref()
            .is_some_and(|session| session.code_mode);
        let console_open = code_mode && self.code_console_open;
        let model_trigger_label = if reasoning_effort.is_auto() {
            model_label.clone()
        } else {
            format!("{model_label} · {}", reasoning_effort.display_name())
        };
        let provider_kind = session
            .as_ref()
            .map(|session| session.provider)
            .unwrap_or(self.config.selected_provider);
        let provider_icon = match provider_kind {
            ProviderKind::LmStudio => IconName::Cuboid,
            ProviderKind::Mistral => IconName::Sparkles,
            ProviderKind::OpenRouter => IconName::Globe,
            ProviderKind::ClinePass => IconName::Workflow,
        };
        let draft_empty = self.draft.read(cx).value().trim().is_empty();
        let code_draft_empty = self.code_draft.read(cx).value().trim().is_empty();
        let code_running = self
            .code_run
            .as_ref()
            .is_some_and(|run| Some(run.session_id) == self.active_session_id);
        let code_available = discover_deno(&self.runtime_tools_dir()).is_some();
        let code_project_missing = code_mode
            && session
                .as_ref()
                .is_some_and(|session| session.project_root.is_none());
        let streaming = self.streaming.as_ref().and_then(|stream| {
            (Some(stream.session_id) == self.active_session_id).then_some(stream)
        });
        let mut messages = v_flex().w_full().gap_5();
        if let Some(session) = &session {
            let staged_todos = streaming.and_then(|stream| {
                let state = stream
                    .interaction_state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.todos()
            });
            let todos = staged_todos.unwrap_or_else(|| session.todos.clone());
            if !todos.is_empty() {
                messages = messages.child(self.render_todos(session.id, &todos, cx));
            }
            if !session.presentations.is_empty() {
                messages = messages.child(self.render_presentations(session, cx));
            }
            for (index, message) in session.messages.iter().enumerate() {
                if message.role == Role::Tool {
                    continue;
                }
                let metric = session
                    .answer_metrics
                    .iter()
                    .find(|metric| metric.message_index == index)
                    .copied();
                messages = messages.child(self.render_message(
                    session.id,
                    index,
                    message,
                    metric,
                    true,
                    &session.messages,
                    cx,
                ));
            }
        }
        if let Some(stream) = streaming {
            for (index, step) in stream.completed_steps.iter().enumerate() {
                messages = messages.child(self.render_step(
                    stream.session_id,
                    index,
                    step,
                    &stream.tools,
                    cx,
                ));
            }
            let step_completed = stream.completed_steps.len() > stream.current_step;
            let current_tools = if step_completed {
                Vec::new()
            } else {
                stream
                    .tools
                    .iter()
                    .filter(|tool| tool.step == stream.current_step)
                    .collect::<Vec<_>>()
            };
            if !stream.reasoning.is_empty() {
                messages = messages.child(self.render_thinking(
                    format!("thinking-{}-live-{}", stream.session_id, stream.current_step),
                    &stream.reasoning,
                    true,
                    cx,
                ));
            }
            if !current_tools.is_empty() {
                let activities = current_tools
                    .iter()
                    .flat_map(|tool| {
                        file_activities(
                            &tool.call.name,
                            &tool.call.arguments,
                            tool.output.as_deref().unwrap_or(""),
                        )
                    })
                    .collect::<Vec<_>>();
                let (reads, writes) = Self::file_counts(&activities);
                let key = format!("activity-{}-step-{}", stream.session_id, stream.current_step);
                let expanded = self.activity_expanded.contains(&key);
                let summary = self.activity_summary(None, current_tools.len(), reads, writes);
                messages = messages.child(self.activity_toggle(key.clone(), summary, cx));
                if expanded {
                    for tool in current_tools {
                        messages = messages.child(self.render_tool_activity(
                            format!("live-tool-{}-{}", stream.session_id, tool.call.id),
                            &tool.call,
                            tool.output.as_deref(),
                            tool.is_error,
                            cx,
                        ));
                    }
                }
            }
            if !stream.text.is_empty() {
                messages = messages.child(self.render_streaming_text(stream, cx));
            }
        }
        if session
            .as_ref()
            .is_some_and(|session| session.messages.is_empty())
            && streaming.is_none()
        {
            messages = messages.child(
                v_flex()
                    .w_full()
                    .items_center()
                    .gap_3()
                    .p_8()
                    .child(img("assets/mica-code-256.png").w(px(48.0)).h(px(48.0)))
                    .child(
                        Label::new(if code_mode { "Woran arbeiten wir im Projekt?" } else { "Womit kann ich helfen?" })
                            .text_xl(),
                    )
                    .child(
                        Label::new(if code_mode {
                            "Chat mit Code-Ausführung, Tests und Werkzeugen im ausgewählten Projektordner."
                        } else {
                            "Lokale Modelle, Mistral, OpenRouter und ClinePass."
                        })
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                    ),
            );
        }

        let status = self.status.clone();
        let error = self.error.clone();
        let app = cx.entity().downgrade();
        let config = self.config.clone();
        let models = self.models.clone();
        let models_loading = self.models_loading;
        let effort_disabled = streaming.is_some();
        let effort_slider = self.effort_slider.clone();
        let run_code_button = {
            let disabled = code_draft_empty
                || code_running
                || streaming.is_some()
                || plan_mode
                || code_project_missing
                || !code_available;
            let mut button = Button::new("run-code").small();
            button = if disabled {
                button.secondary()
            } else {
                button.primary()
            };
            button
                .w(px(32.0))
                .h(px(32.0))
                .rounded_lg()
                .disabled(disabled)
                .accessibility_id("run-code")
                .accessibility_label(if code_running { "Code läuft in der Sandbox" } else { "Code in der Sandbox ausführen" })
                .child(Icon::new(IconName::Play).size(px(15.0)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_code_in_sandbox(cx);
                }))
        };
        let send_button = if streaming.is_some() {
            Button::new("stop-stream-composer")
                .outline()
                .small()
                .w(px(32.0))
                .h(px(32.0))
                .rounded_lg()
                .accessibility_id("stop-stream-composer")
                .accessibility_label("Antwort stoppen")
                .child(Icon::new(IconName::Square).size(px(14.0)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.abort_stream();
                    this.status = Some("Abbruch angefordert.".into());
                    cx.notify();
                }))
        } else {
            let disabled = draft_empty || code_running || code_project_missing;
            let mut button = Button::new("send-message").small();
            button = if disabled {
                button.secondary()
            } else {
                button.primary()
            };
            button
                .w(px(32.0))
                .h(px(32.0))
                .rounded_lg()
                .disabled(disabled)
                .accessibility_id("send-message")
                .accessibility_label("Nachricht senden")
                .child(Icon::new(IconName::ArrowUp).size(px(16.0)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.send(window, cx);
                }))
        };
        let code_project = if code_mode {
            session
                .as_ref()
                .map(|session| self.render_code_project(session, cx))
        } else {
            None
        };
        let code_result = self
            .code_result
            .as_ref()
            .filter(|result| console_open && Some(result.session_id) == self.active_session_id)
            .map(|result| {
                v_flex()
                    .id("code-result")
                    .w_full()
                    .max_h(px(260.0))
                    .overflow_y_scroll()
                    .gap_1()
                    .p_3()
                    .bg(cx.theme().muted)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .child(
                        Label::new(if result.is_error { "Sandbox-Fehler" } else { "Sandbox-Ausgabe" })
                            .text_xs()
                            .text_color(if result.is_error {
                                cx.theme().danger
                            } else {
                                cx.theme().muted_foreground
                            }),
                    )
                    .child(
                        Label::new(result.output.clone())
                            .id("code-result-output")
                            .w_full()
                            .text_xs()
                            .selectable(true),
                    )
            });
        let code_console = if console_open {
            Some(
                v_flex()
                    .id("code-console")
                    .w_full()
                    .gap_2()
                    .p_3()
                    .bg(cx.theme().sidebar)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .child(
                        Label::new("Direkte Sandbox-Tests (optional)")
                            .id("code-console-title")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Textarea::new(&self.code_draft)
                            .small()
                            .appearance(false)
                            .bordered(false)
                            .disabled(code_running)
                            .h(px(160.0))
                            .w_full()
                            .aria_label("Code"),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(
                                Label::new("Der Chat und die Modellauswahl bleiben darunter unverändert.")
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .flex_1(),
                            )
                            .child(run_code_button),
                    )
                    .children(code_result),
            )
        } else {
            None
        };
        let composer = v_flex()
            .w_full()
            .max_w(px(920.0))
            .gap_2()
            .children(code_project)
            .children(code_console)
            .children(status.map(|text| {
                Label::new(text)
                    .id("status-message")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .into_any_element()
            }))
            .children(error.map(|text| {
                Label::new(text)
                    .id("error-message")
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .into_any_element()
            }))
            .child(
                v_flex()
                    .w_full()
                    .min_h(px(104.0))
                    .justify_between()
                    .gap_3()
                    .p_3()
                    .bg(cx.theme().input)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .child(
                        Input::new(&self.draft)
                            .small()
                            .appearance(false)
                            .bordered(false)
                            .cleanable(false)
                            .aria_label("Nachricht"),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("composer-code-mode")
                                    .small()
                                    .ghost()
                                    .accessibility_id("composer-code-mode")
                                    .accessibility_label(if code_mode { "Chat-Modus aktivieren" } else { "Code-Modus aktivieren" })
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .child(Icon::new(if code_mode { IconName::Code } else { IconName::MessageSquare }).size(px(14.0)))
                                            .child(
                                                Label::new(if code_mode { "Code" } else { "Chat" })
                                                    .id("composer-chat-code-mode")
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground),
                                            ),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_code_mode(cx);
                                    })),
                            )
                            .child({
                                let mut button = Button::new("composer-plan-mode")
                                    .small()
                                    .ghost()
                                    .accessibility_id("composer-plan-mode")
                                    .accessibility_label(if plan_mode {
                                        "Plan Mode deaktivieren"
                                    } else {
                                        "Plan Mode aktivieren"
                                    })
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                Icon::new(IconName::Monitor)
                                                    .size(px(14.0))
                                                    .text_color(cx.theme().muted_foreground),
                                            )
                                            .child(
                                                Label::new(if plan_mode { "Plan aktiv" } else { "Plan" })
                                                    .id("composer-mode")
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground),
                                            ),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_plan_mode(cx);
                                    }));
                                if plan_mode {
                                    button = button.secondary();
                                }
                                button
                            })
                            .child(div().flex_1())
                            .child(
                                Popover::new("composer-model-popover")
                                    .anchor(Anchor::BottomRight)
                                    .trigger(
                                        Button::new("composer-model")
                                            .ghost()
                                            .small()
                                            .max_w(px(360.0))
                                            .accessibility_id("composer-model")
                                            .accessibility_label(model_trigger_label)
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(
                                                        Icon::new(provider_icon).size(px(14.0)),
                                                    )
                                                    .child(
                                                        Label::new(model_label)
                                                            .id("composer-model-label")
                                                            .text_xs()
                                                            .max_w(px(220.0))
                                                            .whitespace_nowrap()
                                                            .text_ellipsis(),
                                                    )
                                                    .children((!reasoning_effort.is_auto()).then_some(
                                                        Label::new(reasoning_effort.display_name())
                                                            .id("composer-model-effort")
                                                            .text_xs()
                                                            .text_color(cx.theme().muted_foreground),
                                                    ))
                                                    .child(
                                                        Icon::new(IconName::ChevronUp)
                                                            .size(px(12.0))
                                                            .text_color(cx.theme().muted_foreground),
                                                    ),
                                            ),
                                    )
                                    .content(move |_, _, cx| {
                                        let popover = cx.entity().downgrade();
                                        Self::composer_model_content(
                                            app.clone(),
                                            popover,
                                            config.clone(),
                                            models.clone(),
                                            models_loading,
                                            effort_disabled,
                                            effort_slider.clone(),
                                            cx,
                                        )
                                    }),
                            )
                            .child(send_button),
                    ),
            );

        v_flex()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                v_flex()
                    .id("transcript")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .child(
                        h_flex().w_full().justify_center().child(
                            v_flex().w_full().max_w(px(720.0)).gap_5().p_4().child(messages),
                        ),
                    ),
            )
            .child(v_flex().w_full().items_center().px_4().pb_4().child(composer))
    }

    fn render_message(
        &self,
        session_id: Uuid,
        index: usize,
        message: &Message,
        metric: Option<AnswerMetric>,
        allow_charts: bool,
        session_messages: &[Message],
        cx: &Context<Self>,
    ) -> Div {
        if message.role == Role::Tool {
            return v_flex().w_full();
        }
        if message.role == Role::System && message.origin != MessageOrigin::Human {
            let label = match message.origin {
                MessageOrigin::GoalContinuation => "Automatische Ziel-Fortsetzung",
                MessageOrigin::Scheduled => "Geplanter Auftrag",
                MessageOrigin::Human => unreachable!(),
            };
            return v_flex()
                .w_full()
                .gap_1()
                .p_3()
                .bg(cx.theme().sidebar)
                .border_1()
                .border_color(cx.theme().border)
                .rounded_md()
                .child(
                    Label::new(label)
                        .id(format!("message-origin-{session_id}-{index}"))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Label::new(message.content.clone())
                        .id(format!("message-origin-text-{session_id}-{index}"))
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .whitespace_normal()
                        .selectable(true),
                );
        }
        let is_user = message.role == Role::User;
        let content = self.render_markdown(
            session_id,
            index,
            &message.content,
            allow_charts && !is_user,
            cx,
        );
        let mut row = h_flex().w_full();
        if is_user {
            row = row.justify_end();
        }
        let bubble = if is_user {
            v_flex()
                .max_w(px(560.0))
                .p_3()
                .bg(cx.theme().secondary)
                .text_color(cx.theme().secondary_foreground)
                .rounded_lg()
                .child(content)
        } else {
            v_flex().w_full().px_2().child(content)
        };

        let tool_results = if is_user {
            Vec::new()
        } else {
            message
                .tool_calls
                .iter()
                .map(|call| {
                    let result = session_messages.iter().find(|candidate| {
                        candidate.role == Role::Tool
                            && candidate.tool_call_id.as_deref() == Some(call.id.as_str())
                    });
                    (call, result)
                })
                .collect::<Vec<_>>()
        };
        let activities = tool_results
            .iter()
            .copied()
            .flat_map(|(call, result)| {
                file_activities(
                    &call.name,
                    &call.arguments,
                    result.map(|message| message.content.as_str()).unwrap_or(""),
                )
            })
            .collect::<Vec<_>>();
        let (reads, writes) = Self::file_counts(&activities);
        let details_key = format!("activity-{session_id}-{index}");
        let has_details = !is_user && (message.reasoning.is_some() || !tool_results.is_empty());
        let expanded = self.activity_expanded.contains(&details_key);
        let mut container = v_flex().w_full().gap_2();
        if has_details {
            let summary = self.activity_summary(
                metric.map(|metric| metric.duration_ms),
                tool_results.len(),
                reads,
                writes,
            );
            container = container.child(self.activity_toggle(details_key.clone(), summary, cx));
        }
        if has_details && expanded {
            if let Some(reasoning) = message.reasoning.as_deref() {
                container = container.child(self.render_thinking(
                    format!("thinking-{session_id}-{index}"),
                    reasoning,
                    false,
                    cx,
                ));
            }
            for (call, result) in tool_results.iter().copied() {
                let output = result.map(|message| message.content.as_str());
                let is_error = output.is_some_and(|output| output.starts_with("Tool error:"));
                container = container.child(self.render_tool_activity(
                    format!("tool-{session_id}-{index}-{}", call.id),
                    call,
                    output,
                    is_error,
                    cx,
                ));
            }
        }
        container = container
            .child(row.child(bubble))
            .children((!is_user).then_some(metric).flatten().map(|metric| {
                h_flex().w_full().px_2().child(
                    Label::new(format!("{:.1} Tok/s", metric.tokens_per_second()))
                        .id(format!("answer-metric-{index}"))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
            }));
        container
    }

    fn render_step(
        &self,
        session_id: Uuid,
        index: usize,
        step: &StepView,
        tools: &[ToolView],
        cx: &Context<Self>,
    ) -> Div {
        let content = self.render_markdown(
            session_id,
            usize::MAX - index - 1,
            &step.message.content,
            false,
            cx,
        );
        let step_tools = tools
            .iter()
            .filter(|tool| tool.step == index)
            .collect::<Vec<_>>();
        let activities = step_tools
            .iter()
            .flat_map(|tool| {
                file_activities(
                    &tool.call.name,
                    &tool.call.arguments,
                    tool.output.as_deref().unwrap_or(""),
                )
            })
            .collect::<Vec<_>>();
        let (reads, writes) = Self::file_counts(&activities);
        let details_key = format!("activity-{session_id}-step-{index}");
        let has_details = step.message.reasoning.is_some() || !step_tools.is_empty();
        let expanded = self.activity_expanded.contains(&details_key);
        let mut container = v_flex().w_full().gap_2();
        if has_details {
            let summary = self.activity_summary(
                Some(step.duration_ms),
                step_tools.len(),
                reads,
                writes,
            );
            container = container.child(self.activity_toggle(details_key.clone(), summary, cx));
        }
        if has_details && expanded {
            if let Some(reasoning) = step.message.reasoning.as_deref() {
                container = container.child(self.render_thinking(
                    format!("thinking-{session_id}-step-{index}"),
                    reasoning,
                    false,
                    cx,
                ));
            }
            for tool in step_tools {
                container = container.child(self.render_tool_activity(
                    format!("live-tool-{}-{}", session_id, tool.call.id),
                    &tool.call,
                    tool.output.as_deref(),
                    tool.is_error,
                    cx,
                ));
            }
        }
        container
            .child(v_flex().w_full().px_2().child(content))
            .child(h_flex().w_full().px_2().child(
                Label::new(format!("{:.1} Tok/s", step.tokens_per_second()))
                    .id(format!("step-metric-{index}"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            ))
    }

    fn render_streaming_text(&self, stream: &StreamingView, cx: &Context<Self>) -> Div {
        let content = self.render_markdown(
            stream.session_id,
            usize::MAX,
            &stream.text,
            false,
            cx,
        );
        v_flex()
            .w_full()
            .gap_1()
            .child(v_flex().w_full().px_2().child(content))
            .child(h_flex().w_full().px_2().child(
                Label::new(format!("{:.1} Tok/s", stream.current_tps))
                    .id("live-answer-metric")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            ))
    }

    fn render_markdown(
        &self,
        session_id: Uuid,
        message_index: usize,
        content: &str,
        allow_charts: bool,
        cx: &Context<Self>,
    ) -> Div {
        let blocks = parse_markdown(content);
        v_flex().w_full().gap_2().children(
            blocks
                .into_iter()
                .enumerate()
                .map(|(block_position, block)| match block {
                    MarkdownBlock::Text(text) => v_flex().w_full().child(
                        Label::new(text)
                            .id(format!("text-{message_index}-{block_position}"))
                            .w_full()
                            .text_sm()
                            .selectable(true),
                    ),
                    MarkdownBlock::Code(code) => {
                        let key = ChartKey {
                            session_id,
                            message_index,
                            block_index: code.index,
                        };
                        let chart = (allow_charts && code.closed)
                            .then_some(code.chart_kind)
                            .flatten()
                            .and_then(|_| self.charts.get(&key));
                        match chart {
                            Some(ChartViewState::Ready(chart)) => {
                                self.render_chart(key, chart, cx)
                            }
                            Some(ChartViewState::Loading) => self
                                .render_code_block(
                                    message_index,
                                    code.index,
                                    &code.language,
                                    &code.code,
                                    cx,
                                )
                                .child(
                                    Label::new("Diagramm wird gerendert …")
                                        .id(format!(
                                            "chart-loading-{message_index}-{}",
                                            code.index
                                        ))
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            Some(ChartViewState::Error(error)) => self
                                .render_code_block(
                                    message_index,
                                    code.index,
                                    &code.language,
                                    &code.code,
                                    cx,
                                )
                                .child(
                                    Label::new(error.clone())
                                        .id(format!(
                                            "chart-error-{message_index}-{}",
                                            code.index
                                        ))
                                        .text_xs()
                                        .text_color(cx.theme().danger),
                                ),
                            None => self.render_code_block(
                                message_index,
                                code.index,
                                &code.language,
                                &code.code,
                                cx,
                            ),
                        }
                    }
                }),
        )
    }

    fn render_code_block(
        &self,
        message_index: usize,
        block_index: usize,
        language: &str,
        code: &str,
        cx: &Context<Self>,
    ) -> Div {
        v_flex()
            .w_full()
            .gap_1()
            .p_3()
            .bg(cx.theme().muted)
            .rounded_md()
            .child(
                Label::new(if language.is_empty() {
                    "Code".into()
                } else {
                    language.to_string()
                })
                .id(format!("code-language-{message_index}-{block_index}"))
                .text_xs()
                .text_color(cx.theme().muted_foreground),
            )
            .child(
                Label::new(code.to_string())
                    .id(format!("code-content-{message_index}-{block_index}"))
                    .w_full()
                    .text_xs()
                    .selectable(true),
            )
    }

    fn render_chart(&self, key: ChartKey, chart: &Arc<RenderedChart>, cx: &Context<Self>) -> Div {
        let scale = (680.0 / chart.width)
            .min(420.0 / chart.height)
            .min(1.0)
            .max(0.05);
        let width = (chart.width * scale) as f32;
        let height = (chart.height * scale) as f32;
        // svg() is a monochrome icon mask; charts need the full-color image decoder.
        let image = Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            chart.svg.as_bytes().to_vec(),
        ));
        v_flex()
            .w_full()
            .items_center()
            .gap_2()
            .p_2()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(img(image).w(px(width)).h(px(height)))
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new(format!(
                        "export-chart-{}-{}-{}",
                        key.message_index, key.block_index, key.session_id
                    ))
                    .ghost()
                    .small()
                    .label("SVG exportieren")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_chart(key, cx);
                    })),
                ),
            )
    }
}

impl MicaApp {
    fn render_question(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let request_id = self.pending_question.as_ref()?.request.id();
        let question_count = self.pending_question.as_ref()?.request.questions().len();
        while self.question_custom_inputs.len() < question_count {
            self.question_custom_inputs.push(cx.new(|cx| {
                InputState::new(window, cx).placeholder("Eigene Antwort (optional)")
            }));
        }
        if self.question_inputs_request != Some(request_id) {
            for input in self.question_custom_inputs.clone() {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            self.question_inputs_request = Some(request_id);
        }
        let (request, selected) = {
            let pending = self.pending_question.as_ref()?;
            (pending.request.clone(), pending.selected.clone())
        };
        let mut content = v_flex()
            .w(px(640.0))
            .max_h(px(760.0))
            .id("question-scroll")
            .overflow_y_scroll()
            .p_5()
            .gap_4()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .shadow_lg()
            .child(
                Label::new("Rückfrage")
                    .id("question-title")
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD),
            );
        for (question_index, question) in request.questions().iter().enumerate() {
            let mut block = v_flex()
                .w_full()
                .gap_2()
                .child(
                    Label::new(question.header.clone())
                        .id(format!("question-header-{request_id}-{question_index}"))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    Label::new(question.question.clone())
                        .id(format!("question-text-{request_id}-{question_index}"))
                        .text_sm()
                        .whitespace_normal()
                        .selectable(true),
                );
            for (option_index, option) in question.options.iter().enumerate() {
                let is_selected = selected
                    .get(&question.id)
                    .is_some_and(|selected| selected.contains(&option_index));
                let button = Button::new(format!(
                    "question-option-{request_id}-{question_index}-{option_index}"
                ))
                .small()
                .w_full()
                .p_2()
                .rounded_md()
                .accessibility_id(format!(
                    "question-option-{request_id}-{question_index}-{option_index}"
                ))
                .accessibility_label(option.label.clone())
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .w(px(18.0))
                                .h(px(18.0))
                                .items_center()
                                .justify_center()
                                .flex_none()
                                .children(if is_selected {
                                    Some(Icon::new(IconName::Check).size(px(14.0)))
                                } else {
                                    None
                                }),
                        )
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .items_start()
                                .gap_1()
                                .child(Label::new(option.label.clone()).text_sm())
                                .children(if option.description.is_empty() {
                                    None
                                } else {
                                    Some(
                                        Label::new(option.description.clone())
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .whitespace_normal(),
                                    )
                                }),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_question_option(question_index, option_index, cx);
                }));
                let button = if is_selected {
                    button.primary()
                } else {
                    button.ghost()
                };
                block = block.child(button);
            }
            if let Some(input) = self.question_custom_inputs.get(question_index).cloned() {
                block = block.child(
                    Input::new(&input)
                        .small()
                        .aria_label(format!("Eigene Antwort für {}", question.header)),
                );
            }
            content = content.child(block);
        }
        content = content
            .child(
                Label::new(
                    "Leere Auswahl ohne eigenen Text bedeutet Überspringen, nicht Ablehnung oder Erlaubnis. Die Frage wird in diesem Turn nicht erneut gestellt.",
                )
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .whitespace_normal(),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("question-skip")
                            .secondary()
                            .label("Alles überspringen")
                            .accessibility_id("question-skip")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.respond_question(true, window, cx);
                            })),
                    )
                    .child(
                        Button::new("question-submit")
                            .primary()
                            .label("Antworten")
                            .accessibility_id("question-submit")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.respond_question(false, window, cx);
                            })),
                    ),
            );
        Some(
            h_flex()
                .absolute()
                .inset_0()
                .occlude()
                .items_center()
                .justify_center()
                .bg(cx.theme().overlay)
                .child(content),
        )
    }

    fn render_approval(&self, cx: &mut Context<Self>) -> Option<Div> {
        let request = self.pending_approval.as_ref()?;
        if request.kind() == ApprovalKind::Question {
            return None;
        }
        let title = request.title().to_string();
        let detail = request.detail().to_string();
        let kind = request.kind().as_str();
        Some(
            h_flex()
                .absolute()
                .inset_0()
                .occlude()
                .items_center()
                .justify_center()
                .bg(cx.theme().overlay)
                .child(
                    v_flex()
                        .w(px(560.0))
                        .p_5()
                        .gap_3()
                        .bg(cx.theme().popover)
                        .text_color(cx.theme().popover_foreground)
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded_lg()
                        .shadow_lg()
                        .child(
                            Label::new("Desktop-Freigabe")
                                .id("approval-title")
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            Label::new(format!("{kind}: {title}"))
                                .id("approval-action")
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(
                            Label::new(detail)
                                .id("approval-detail")
                                .text_sm()
                                .whitespace_normal()
                                .selectable(true),
                        )
                        .child(
                            Label::new(
                                "Gilt nur für diese eine Aktion. Bei Ablehnen, Schließen oder Timeout wird nichts ausgeführt.",
                            )
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .whitespace_normal(),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("approval-deny")
                                        .secondary()
                                        .label("Ablehnen")
                                        .accessibility_id("approval-deny")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.respond_approval(false, cx);
                                        })),
                                )
                                .child(
                                    Button::new("approval-allow")
                                        .primary()
                                        .label("Einmalig erlauben")
                                        .accessibility_id("approval-allow")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.respond_approval(true, cx);
                                        })),
                                ),
                        ),
                ),
        )
    }
}

#[cfg(not(target_os = "linux"))]
impl Render for MicaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(cx);
        let body = self.render_body(cx);
        let approval = self.render_approval(cx);
        let question = self.render_question(window, cx);
        v_flex()
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .bg(cx.theme().background)
                    .border_color(cx.theme().background),
            )
            .child(div().w_full().h(px(44.0)).flex_none().child(header))
            .child(body)
            .children(approval)
            .children(question)
    }
}

#[cfg(target_os = "linux")]
impl Render for MicaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(cx);
        let body = self.render_body(cx);
        let approval = self.render_approval(cx);
        let question = self.render_question(window, cx);
        v_flex()
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                crate::hybrid_chrome::row()
                    .bg(cx.theme().background)
                    .child(crate::hybrid_chrome::drag_area(
                        "mica-drag-area",
                        self.pending_drag.clone(),
                    ))
                    .child(header),
            )
            .child(body)
            .children(approval)
            .children(question)
    }
}
