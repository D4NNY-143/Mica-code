use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
    label::Label,
};
use mica_domain::activity::{
    DiffLineKind, FileActivity, FileOperation, file_activities, parse_diff, pretty_json,
    tool_display_name,
};

impl MicaApp {
    pub(super) fn activity_toggle(
        &self,
        key: String,
        label: String,
        cx: &Context<Self>,
    ) -> Div {
        let expanded = self.activity_expanded.contains(&key);
        let toggle_key = key.clone();
        let icon = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        h_flex().w_full().child(
            Button::new(format!("activity-toggle-{key}"))
                .ghost()
                .small()
                .w_full()
                .justify_start()
                .accessibility_label(label.clone())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(icon)
                                .size(px(12.0))
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            Label::new(label)
                                .id(format!("activity-label-{key}"))
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_activity(toggle_key.clone(), cx);
                })),
        )
    }

    fn activity_text_panel(&self, id: String, text: String, cx: &Context<Self>) -> Div {
        v_flex()
            .w_full()
            .p_3()
            .bg(cx.theme().muted)
            .rounded_md()
            .child(
                Label::new(text)
                    .id(id)
                    .w_full()
                    .text_xs()
                    .selectable(true),
            )
    }

    pub(super) fn render_thinking(
        &self,
        key: String,
        reasoning: &str,
        active: bool,
        cx: &Context<Self>,
    ) -> Div {
        if reasoning.trim().is_empty() {
            return v_flex().w_full();
        }
        if active {
            return v_flex()
                .w_full()
                .gap_1()
                .child(
                    Label::new("Nachdenken ...")
                        .id(format!("thinking-label-{key}"))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(self.activity_text_panel(
                    format!("thinking-content-{key}"),
                    reasoning.to_string(),
                    cx,
                ));
        }

        let expanded = self.activity_expanded.contains(&key);
        v_flex()
            .w_full()
            .gap_1()
            .child(self.activity_toggle(key.clone(), "Nachdenken abgeschlossen".into(), cx))
            .children(expanded.then_some(self.activity_text_panel(
                format!("thinking-content-{key}"),
                reasoning.to_string(),
                cx,
            )))
    }

    pub(super) fn render_tool_activity(
        &self,
        key: String,
        call: &ToolCall,
        output: Option<&str>,
        is_error: bool,
        cx: &Context<Self>,
    ) -> Div {
        let status = if output.is_none() {
            "läuft"
        } else if is_error {
            "Fehler"
        } else {
            "abgeschlossen"
        };
        let title = format!("{} · {status}", tool_display_name(&call.name));
        let expanded = self.activity_expanded.contains(&key);
        let activities = file_activities(&call.name, &call.arguments, output.unwrap_or(""));
        let mut card = v_flex()
            .w_full()
            .gap_2()
            .p_2()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(self.activity_toggle(key.clone(), title, cx));

        if expanded {
            card = card
                .child(
                    Label::new("Anfrage")
                        .id(format!("tool-request-label-{key}"))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(self.activity_text_panel(
                    format!("tool-request-{key}"),
                    pretty_json(&call.arguments),
                    cx,
                ))
                .child(
                    Label::new("Antwort")
                        .id(format!("tool-response-label-{key}"))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(self.activity_text_panel(
                    format!("tool-response-{key}"),
                    output
                        .filter(|output| !output.is_empty())
                        .unwrap_or("Das Tool läuft noch oder hat kein Text-Ergebnis geliefert.")
                        .to_string(),
                    cx,
                ));
            if !activities.is_empty() {
                card = card.child(self.render_file_activities(key, &activities, cx));
            }
        }
        card
    }

    fn render_file_activities(
        &self,
        key: String,
        activities: &[FileActivity],
        cx: &Context<Self>,
    ) -> Div {
        let has_writes = activities
            .iter()
            .any(|activity| activity.operation == FileOperation::Write);
        let mut content = v_flex().w_full().gap_2().child(
            Label::new(if has_writes {
                "Bearbeitete Dateien"
            } else {
                "Gelesene Dateien"
            })
            .id(format!("files-label-{key}"))
            .text_xs()
            .text_color(cx.theme().muted_foreground),
        );

        for (index, activity) in activities.iter().enumerate() {
            let file_key = format!("{key}-file-{index}");
            let expanded = self.activity_expanded.contains(&file_key);
            let label = match activity.operation {
                FileOperation::Read => format!("{} · Gelesen", activity.path),
                FileOperation::Write => format!(
                    "{}   +{} -{}",
                    activity.path, activity.additions, activity.deletions
                ),
            };
            let mut row = v_flex()
                .w_full()
                .gap_1()
                .child(self.activity_toggle(file_key.clone(), label, cx));
            if expanded {
                if let Some(diff) = &activity.diff {
                    row = row.child(self.render_diff(file_key.clone(), diff, cx));
                } else {
                    row = row.child(
                        Label::new("Keine Diff-Details vom Tool gemeldet.")
                            .id(format!("file-empty-{file_key}"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    );
                }
            }
            content = content.child(row);
        }
        content
    }

    fn render_diff(&self, key: String, diff: &str, cx: &Context<Self>) -> Stateful<Div> {
        let dark = cx.theme().is_dark();
        let background_color: Hsla = if dark {
            rgb(0x101010).into()
        } else {
            rgb(0xf6f8fa).into()
        };
        let rows = parse_diff(diff)
            .into_iter()
            .enumerate()
            .map(|(line_index, line)| {
                let row_key = format!("{key}-line-{line_index}");
                let (background, foreground): (Hsla, Hsla) = match line.kind {
                    DiffLineKind::Addition => (
                        rgb(if dark { 0x123524 } else { 0xdff5e4 }).into(),
                        rgb(if dark { 0x7ee2a8 } else { 0x166534 }).into(),
                    ),
                    DiffLineKind::Deletion => (
                        rgb(if dark { 0x3d1d23 } else { 0xfde8e8 }).into(),
                        rgb(if dark { 0xf3a4ad } else { 0x991b1b }).into(),
                    ),
                    DiffLineKind::Header => (
                        cx.theme().muted,
                        cx.theme().muted_foreground,
                    ),
                    DiffLineKind::Context => {
                        (cx.theme().background, cx.theme().foreground)
                    }
                };
                h_flex()
                    .id(row_key.clone())
                    .w_full()
                    .items_start()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .bg(background)
                    .text_color(foreground)
                    .child(
                        Label::new(
                            line.old_line
                                .map(|line| line.to_string())
                                .unwrap_or_default(),
                        )
                        .id(format!("{row_key}-old"))
                        .w(px(30.0))
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(
                            line.new_line
                                .map(|line| line.to_string())
                                .unwrap_or_default(),
                        )
                        .id(format!("{row_key}-new"))
                        .w(px(30.0))
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(line.text)
                            .id(format!("{row_key}-text"))
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .selectable(true),
                    )
            })
            .collect::<Vec<_>>();
        v_flex()
            .id(format!("diff-scroll-{key}"))
            .w_full()
            .max_h(px(420.0))
            .overflow_y_scroll()
            .p_2()
            .bg(background_color)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .children(rows)
    }

    pub(super) fn file_counts(activities: &[FileActivity]) -> (usize, usize) {
        activities.iter().fold((0, 0), |(reads, writes), activity| {
            match activity.operation {
                FileOperation::Read => (reads + 1, writes),
                FileOperation::Write => (reads, writes + 1),
            }
        })
    }

    pub(super) fn activity_summary(
        &self,
        duration_ms: Option<u64>,
        tools: usize,
        reads: usize,
        writes: usize,
    ) -> String {
        let mut parts = Vec::new();
        if let Some(duration_ms) = duration_ms {
            let seconds = duration_ms / 1000;
            if seconds == 0 {
                parts.push("<1 Sek. gearbeitet".to_string());
            } else if seconds >= 60 {
                parts.push(format!("{} Min., {} Sek. gearbeitet", seconds / 60, seconds % 60));
            } else {
                parts.push(format!("{seconds} Sek. gearbeitet"));
            }
        }
        if tools > 0 {
            parts.push(if tools == 1 {
                "1 Tool aufgerufen".into()
            } else {
                format!("{tools} Tools aufgerufen")
            });
        }
        if reads > 0 {
            parts.push(if reads == 1 {
                "1 Datei gelesen".into()
            } else {
                format!("{reads} Dateien gelesen")
            });
        }
        if writes > 0 {
            parts.push(if writes == 1 {
                "1 Datei bearbeitet".into()
            } else {
                format!("{writes} Dateien bearbeitet")
            });
        }
        if parts.is_empty() {
            "Aktivitäten".into()
        } else {
            parts.join(" · ")
        }
    }
}
