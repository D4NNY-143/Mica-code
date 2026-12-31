use super::*;
use mica_domain::koboldcpp::{KoboldCppField, koboldcpp_api_base_url};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex, v_flex,
    input::{Input, Textarea},
    label::Label,
    menu::{DropdownMenu as _, PopupMenuItem},
    slider::Slider,
    switch::Switch,
};

fn left_button_content(label: String) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_left()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(label)
}

impl MicaApp {
    fn settings_nav_button(&self, page: SettingsPage, cx: &Context<Self>) -> AnyElement {
        let button = Button::new(format!("settings-nav-{}", page.as_str()))
            .small()
            .w_full()
            .justify_start();
        let button = if self.settings_page == page {
            button.primary()
        } else {
            button.ghost()
        };
        button
            .accessibility_label(page.title())
            .child(left_button_content(page.title().to_string()))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_settings_page(page, window, cx);
            }))
            .into_any_element()
    }

    fn settings_nav_section(title: &'static str, id: &'static str, cx: &App) -> Div {
        v_flex()
            .w_full()
            .px_2()
            .pt_3()
            .pb_1()
            .child(
                Label::new(title)
                    .id(id)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    fn settings_page_header(title: String, subtitle: String, cx: &App) -> Div {
        v_flex()
            .w_full()
            .gap_1()
            .child(Label::new(title).id("settings-page-title").text_xl())
            .child(
                Label::new(subtitle)
                    .id("settings-page-subtitle")
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    fn settings_card(cx: &App) -> Div {
        v_flex()
            .w_full()
            .gap_3()
            .p_4()
            .bg(cx.theme().muted)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
    }

    pub(super) fn render_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let status = self.status.clone();
        let error = self.error.clone();
        let navigation = v_flex()
            .w(px(230.0))
            .h_full()
            .flex_shrink_0()
            .gap_1()
            .p_3()
            .bg(cx.theme().sidebar)
            .text_color(cx.theme().sidebar_foreground)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(Self::settings_nav_section("App", "settings-nav-app", cx))
            .child(self.settings_nav_button(SettingsPage::Appearance, cx))
            .child(Self::settings_nav_section(
                "Integrationen",
                "settings-nav-integrations",
                cx,
            ))
            .child(self.settings_nav_button(SettingsPage::Providers, cx))
            .child(self.settings_nav_button(SettingsPage::Mcp, cx))
            .child(Self::settings_nav_section(
                "Lokale Modelle",
                "settings-nav-local-models",
                cx,
            ))
            .child(self.settings_nav_button(SettingsPage::Models, cx))
            .child(self.settings_nav_button(SettingsPage::ModelDefaults, cx))
            .child(self.settings_nav_button(SettingsPage::KoboldCpp, cx))
            .child(Self::settings_nav_section(
                "System",
                "settings-nav-system",
                cx,
            ))
            .child(self.settings_nav_button(SettingsPage::Charts, cx))
            .child(div().flex_1())
            .child(
                Label::new("Mica-code")
                    .id("settings-nav-footer")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .px_2(),
            );

        let content = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                v_flex()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll_handle)
                    .child(
                        h_flex().w_full().justify_center().child(
                            v_flex()
                                .w(px(760.0))
                                .gap_4()
                                .p_5()
                                .child(self.render_settings_page(cx))
                                .children(status.map(|text| {
                                    Label::new(text)
                                        .id("settings-status")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .into_any_element()
                                }))
                                .children(error.map(|text| {
                                    Label::new(text)
                                        .id("settings-error")
                                        .text_xs()
                                        .text_color(cx.theme().danger)
                                        .into_any_element()
                                })),
                        ),
                    ),
            );

        h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_stretch()
            .child(navigation)
            .child(content)
    }

    fn render_settings_page(&mut self, cx: &mut Context<Self>) -> Div {
        match self.settings_page {
            SettingsPage::Appearance => self.render_appearance_settings(cx),
            SettingsPage::Models => self.render_model_settings(cx),
            SettingsPage::ModelDefaults => self.render_model_defaults(cx),
            SettingsPage::KoboldCpp => self.render_koboldcpp_settings(cx),
            SettingsPage::Providers => self.render_provider_settings(cx),
            SettingsPage::Mcp => self.render_mcp_settings(cx),
            SettingsPage::Charts => self.render_chart_settings(cx),
        }
    }

    fn render_appearance_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let selected_theme = self.config.theme;
        let theme_buttons: Vec<AnyElement> = ThemePreference::ALL
            .into_iter()
            .map(|preference| {
                let button = Button::new(format!("theme-{}", preference.as_str()))
                    .small()
                    .flex_1()
                    .label(preference.display_name());
                let button = if preference == selected_theme {
                    button.primary()
                } else {
                    button.outline()
                };
                button
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_theme(preference, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        v_flex()
            .w_full()
            .gap_4()
            .child(Self::settings_page_header(
                "Erscheinungsbild".into(),
                "Hell, Dunkel oder wie im Betriebssystem.".into(),
                cx,
            ))
            .child(
                Self::settings_card(cx)
                    .child(
                        Label::new("Farbschema")
                            .id("appearance-theme-label")
                            .text_sm(),
                    )
                    .child(h_flex().w_full().gap_2().children(theme_buttons))
                    .child(
                        Label::new("System folgt der Darstellung des Betriebssystems.")
                            .id("appearance-system-note")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
    }

    fn render_model_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let search = self.model_search.clone();
        let app = cx.entity().downgrade();
        let selected = self.config.selected_provider;
        let mut content = Self::model_manager_content(
            app,
            None,
            search,
            self.config.clone(),
            self.models.clone(),
            self.models_loading,
            self.expanded_model_providers.clone(),
            "library".into(),
            cx,
        );
        if selected == ProviderKind::LmStudio {
            content = content.child(
                Button::new("reset-cache")
                    .ghost()
                    .small()
                    .label("LM-Studio-Cache zurücksetzen")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reset_lm_studio_cache(cx);
                    })),
            );
        }
        content
    }

    fn model_defaults_section_title(section: &ModelSettingSection, cx: &App) -> Div {
        v_flex()
            .w_full()
            .gap_1()
            .child(
                Label::new(section.title)
                    .id(format!("model-section-{}-title", section.id))
                    .text_sm(),
            )
            .child(
                Label::new(section.description)
                    .id(format!("model-section-{}-description", section.id))
                    .w_full()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    fn model_argument_row(argument: &ModelArgument, cx: &App) -> Div {
        let id = argument.flag.trim_start_matches('-').replace('_', "-");
        h_flex()
            .w_full()
            .items_center()
            .gap_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Label::new(argument.flag.clone())
                    .id(format!("model-arg-{id}-flag"))
                    .w(px(230.0))
                    .flex_shrink_0()
                    .text_xs(),
            )
            .child(
                Label::new(if argument.value.is_empty() {
                    "—".into()
                } else {
                    argument.value.clone()
                })
                .id(format!("model-arg-{id}-value"))
                .flex_1()
                .min_w_0()
                .text_xs()
                .selectable(true),
            )
    }

    fn render_model_defaults(&mut self, cx: &mut Context<Self>) -> Div {
        let (kind, model) = self.model_defaults_key.clone();
        let provider = self.config.provider(kind);
        let header = h_flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        Label::new("Standardkonfiguration des Modells")
                            .id("model-defaults-title")
                            .text_xl(),
                    )
                    .child(
                        Label::new(if model.is_empty() {
                            "Kein Modell ausgewählt".into()
                        } else {
                            model.clone()
                        })
                        .id("model-defaults-model")
                        .w_full()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(
                Button::new("model-defaults-back")
                    .outline()
                    .small()
                    .label("Zurück zur Bibliothek")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.select_settings_page(SettingsPage::Models, window, cx);
                    })),
            );
        let actions = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(
                Button::new("save-model-defaults")
                    .primary()
                    .small()
                    .label("Standardwerte speichern")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_model_defaults(window, cx);
                    })),
            )
            .child(
                Button::new("reset-model-defaults")
                    .outline()
                    .small()
                    .label("Änderungen verwerfen")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_model_defaults(window, cx);
                    })),
            );
        let sections = MODEL_SETTING_SECTIONS
            .iter()
            .map(|section| {
                self.render_model_defaults_section(section, &model, &provider.base_url, cx)
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        v_flex()
            .w_full()
            .gap_4()
            .child(header)
            .child(actions)
            .child(
                Label::new(format!(
                    "Pro Modell unter {} gespeichert. Laufende Instanzen und ChatRequests werden derzeit nicht verändert.",
                    kind.display_name()
                ))
                .id("model-defaults-prepared-note")
                .w_full()
                .text_xs()
                .text_color(cx.theme().muted_foreground),
            )
            .children(sections)
    }

    fn render_model_defaults_section(
        &self,
        section: &ModelSettingSection,
        model: &str,
        base_url: &str,
        cx: &Context<Self>,
    ) -> Div {
        if section.id == "arguments" {
            return self.render_model_arguments_section(section, model, base_url, cx);
        }
        let fields = MODEL_SETTING_FIELDS
            .iter()
            .filter(|field| field.section == section.id)
            .map(|field| self.render_model_default_field(field, cx).into_any_element())
            .collect::<Vec<_>>();
        Self::settings_card(cx)
            .child(Self::model_defaults_section_title(section, cx))
            .child(v_flex().w_full().gap_3().children(fields))
    }

    fn render_model_arguments_section(
        &self,
        section: &ModelSettingSection,
        model: &str,
        base_url: &str,
        cx: &Context<Self>,
    ) -> Div {
        let arguments = model_argument_preview(&self.model_defaults_draft, model, base_url);
        let required = arguments
            .iter()
            .filter(|argument| argument.required)
            .map(|argument| Self::model_argument_row(argument, cx))
            .collect::<Vec<_>>();
        let engine = arguments
            .iter()
            .filter(|argument| {
                !argument.required
                    && !matches!(
                        argument.flag.as_str(),
                        "--verbosity" | "--no-webui" | "--jinja" | "--mmproj"
                    )
            })
            .map(|argument| Self::model_argument_row(argument, cx))
            .collect::<Vec<_>>();
        let exclude = MODEL_SETTING_FIELDS
            .iter()
            .find(|field| field.id == "exclude_engine_arguments")
            .expect("exclude_engine_arguments field must exist");
        let additional = MODEL_SETTING_FIELDS
            .iter()
            .find(|field| field.id == "additional_args")
            .expect("additional_args field must exist");
        let argument_fields = ["verbosity", "no_webui", "jinja", "mmproj_path"]
            .into_iter()
            .filter_map(|id| {
                MODEL_SETTING_FIELDS
                    .iter()
                    .find(|field| field.id == id)
            })
            .map(|field| self.render_model_default_field(field, cx).into_any_element())
            .collect::<Vec<_>>();
        let mut card = Self::settings_card(cx)
            .child(Self::model_defaults_section_title(section, cx))
            .child(
                Label::new("FÜR ENGINE ERFORDERLICH")
                    .id("model-args-required-title")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(v_flex().w_full().children(required))
            .child(self.render_model_default_field(exclude, cx))
            .child(
                Label::new("ENGINE-EINSTELLUNGEN · VORSCHAU OHNE PROZESSSTART")
                    .id("model-args-engine-title")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(v_flex().w_full().gap_3().children(argument_fields));
        if engine.is_empty() {
            card = card.child(
                Label::new("Keine optionalen Engine-Argumente aktiviert.")
                    .id("model-args-empty")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        } else {
            card = card.child(v_flex().w_full().children(engine));
        }
        card.child(self.render_model_default_field(additional, cx))
            .child(
                Label::new("Diese Liste wird nur angezeigt. Mica-code startet damit keinen Prozess und überträgt keine Zugangsdaten.")
                    .id("model-args-privacy")
                    .w_full()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
    }

    fn render_model_default_field(
        &self,
        field: &'static ModelSettingField,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = self.model_defaults_draft.is_enabled(field);
        let value = self.model_defaults_draft.value(field).to_string();
        let optional = field.optional.then(|| {
            Checkbox::new(format!("model-default-optional-{}", field.id))
                .small()
                .accessibility_label(format!("{} überschreiben", field.label))
                .checked(enabled)
                .on_change(cx.listener(move |this, requested: &bool, _, cx| {
                    this.set_model_default_enabled(field.id, *requested, cx);
                }))
                .into_any_element()
        });
        let label = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .children(optional)
            .child(
                Label::new(field.label)
                    .id(format!("model-default-label-{}", field.id))
                    .text_xs()
                    .text_color(if enabled {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    }),
            )
            .children(field.badge.map(|badge| {
                Label::new(badge)
                    .id(format!("model-default-badge-{}", field.id))
                    .text_xs()
                    .text_color(cx.theme().primary)
            }));

        let control: AnyElement = match field.kind {
            ModelSettingKind::Text | ModelSettingKind::Integer | ModelSettingKind::Float => {
                let Some(input) = self.model_defaults_inputs.get(field.id).cloned() else {
                    return h_flex();
                };
                let ModelDefaultInput::Single(input) = input else {
                    return h_flex();
                };
                let input_view = Input::new(&input)
                    .small()
                    .disabled(!enabled)
                    .aria_label(format!("Modellstandard {}", field.label));
                if let Some(slider) = self.model_default_sliders.get(field.id).cloned() {
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Slider::new(&slider)
                                        .horizontal()
                                        .w_full()
                                        .disabled(!enabled)
                                        .accessibility_label(field.label),
                                ),
                        )
                        .child(div().w(px(96.0)).flex_shrink_0().child(input_view))
                        .into_any_element()
                } else {
                    div().w_full().child(input_view).into_any_element()
                }
            }
            ModelSettingKind::Multiline => {
                let Some(input) = self.model_defaults_inputs.get(field.id).cloned() else {
                    return h_flex();
                };
                let ModelDefaultInput::Multi(input) = input else {
                    return h_flex();
                };
                Textarea::new(&input)
                    .small()
                    .h(px(144.0))
                    .w_full()
                    .disabled(!enabled)
                    .aria_label(format!("Modellstandard {}", field.label))
                    .into_any_element()
            }
            ModelSettingKind::Boolean => {
                let checked = value == "true";
                h_flex()
                    .w_full()
                    .justify_end()
                    .child(
                        Switch::new(format!("model-default-toggle-{}", field.id))
                            .small()
                            .accessibility_label(field.label)
                            .checked(checked)
                            .disabled(!enabled)
                            .on_change(cx.listener(move |this, requested: &bool, _, cx| {
                                this.set_model_default_value(
                                    field.id,
                                    requested.to_string(),
                                    cx,
                                );
                            })),
                    )
                    .into_any_element()
            }
            ModelSettingKind::Choice => {
                let selected_label = field
                    .choices
                    .iter()
                    .find(|(choice, _)| *choice == value)
                    .map(|(_, label)| *label)
                    .unwrap_or(field.default)
                    .to_string();
                let app = cx.entity().downgrade();
                let id = field.id;
                let choices = field.choices;
                Button::new(format!("model-default-choice-{}", field.id))
                    .outline()
                    .small()
                    .w_full()
                    .accessibility_label(format!("Modellstandard {}", field.label))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                Label::new(selected_label)
                                    .id(format!("model-default-value-{}", field.id))
                                    .text_xs(),
                            )
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(px(12.0))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .disabled(!enabled)
                    .dropdown_menu(move |menu, _, _| {
                        let mut menu = menu;
                        for &(choice, label) in choices {
                            let app = app.clone();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .checked(value == choice)
                                    .on_click(move |_, _, cx| {
                                        let _ = app.update(cx, |app, cx| {
                                            app.set_model_default_value(
                                                id,
                                                choice.to_string(),
                                                cx,
                                            );
                                        });
                                    }),
                            );
                        }
                        menu
                    })
                    .into_any_element()
            }
        };

        let row = if field.kind == ModelSettingKind::Multiline {
            v_flex()
                .w_full()
                .gap_2()
                .child(label)
                .child(control)
        } else {
            h_flex()
                .w_full()
                .items_center()
                .gap_3()
                .child(div().w(px(310.0)).flex_shrink_0().child(label))
                .child(div().flex_1().min_w_0().child(control))
        };
        if field.description.is_empty() {
            row
        } else {
            v_flex()
                .w_full()
                .gap_1()
                .child(row)
                .child(
                    Label::new(field.description)
                        .id(format!("model-default-description-{}", field.id))
                        .w_full()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
        }
    }

    fn render_provider_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let selected = self.config.selected_provider;
        let provider_rows = ProviderKind::ALL
            .into_iter()
            .map(|kind| {
                let settings = self.config.provider(kind);
                let configured = kind == ProviderKind::LmStudio
                    || self.credential_configured.contains(kind.credential_env());
                let icon = match kind {
                    ProviderKind::LmStudio => IconName::Cuboid,
                    ProviderKind::Mistral => IconName::Sparkles,
                    ProviderKind::OpenRouter => IconName::Globe,
                    ProviderKind::ClinePass => IconName::Workflow,
                };
                let select = Button::new(format!("provider-{}", kind.as_str()))
                    .ghost()
                    .small()
                    .h(px(44.0))
                    .flex_1()
                    .min_w_0()
                    .justify_start()
                    .accessibility_label(kind.display_name())
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_3()
                            .child(Icon::new(icon).size(px(17.0)))
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                Label::new(kind.display_name())
                                                    .id(format!("provider-{}-name", kind.as_str()))
                                                    .text_sm(),
                                            )
                                            .child(
                                                Label::new(if kind == ProviderKind::LmStudio {
                                                    "Umgebung"
                                                } else {
                                                    "API-Schlüssel"
                                                })
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .px_2()
                                                .py_1()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .rounded_md(),
                                            ),
                                    )
                                    .child(
                                        Label::new(if configured {
                                            "Konfiguriert"
                                        } else {
                                            "Nicht konfiguriert"
                                        })
                                        .id(format!("provider-{}-state", kind.as_str()))
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                    ),
                            )
                            .child(div().flex_1()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_provider(kind, window, cx);
                    }));
                let toggle = Switch::new(format!("provider-enabled-{}", kind.as_str()))
                    .small()
                    .accessibility_label(format!("{} aktiviert", kind.display_name()))
                    .checked(settings.enabled)
                    .on_change(cx.listener(move |this, requested: &bool, _, cx| {
                        this.set_provider_enabled(kind, *requested, cx);
                    }));
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_3()
                    .py_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(select)
                    .child(toggle)
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let settings = self.config.provider(selected);
        let note = match selected {
            ProviderKind::LmStudio => {
                "Modelliste und geladene Kontextlänge werden alle fünf Sekunden aktualisiert."
            }
            ProviderKind::Mistral => {
                "Mistral Pro nutzt das separate API-Kontingent, nicht das Vibe-Kontingent."
            }
            ProviderKind::OpenRouter => {
                "Preise werden aus der Modelliste übernommen, sofern der Anbieter sie bereitstellt."
            }
            ProviderKind::ClinePass => {
                "ClinePass wird laut Anbieter nur bis 15. Januar 2027 unterstützt."
            }
        };

        v_flex()
            .w_full()
            .gap_4()
            .child(Self::settings_page_header(
                "Anbieter".into(),
                "Anbietereinstellungen können hier konfiguriert werden.".into(),
                cx,
            ))
            .child(
                Label::new("Verbundene Anbieter")
                    .id("connected-providers-title")
                    .text_sm(),
            )
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .bg(cx.theme().muted)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .children(provider_rows),
            )
            .child(
                Self::settings_card(cx)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                Label::new(selected.display_name())
                                    .id("provider-name")
                                    .text_lg(),
                            )
                            .child(
                                Label::new(if settings.enabled { "Aktiv" } else { "Inaktiv" })
                                    .id("provider-state")
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(
                        Label::new(settings.base_url)
                            .id("provider-url")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(self.credential_editor(selected.credential_env(), cx))
                    .child(
                        Label::new(note)
                            .id("provider-note")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
    }

    fn render_koboldcpp_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let api_base = koboldcpp_api_base_url(&self.config.koboldcpp);
        let actions = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(
                Button::new("save-koboldcpp")
                    .primary()
                    .small()
                    .label("Einstellungen speichern")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_koboldcpp_settings(cx);
                    })),
            )
            .child(
                Button::new("reset-koboldcpp")
                    .outline()
                    .small()
                    .label("Änderungen verwerfen")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_koboldcpp_settings(window, cx);
                    })),
            )
            .child(div().flex_1())
            .child(
                Label::new("Nur Abweichungen werden in config.json gespeichert.")
                    .id("koboldcpp-compact-note")
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
        let sections = [
            ("start", "Start", "Programm, Modell und zusätzliche Argumente."),
            ("vulkan", "Vulkan und Leistung", "GPU, CPU, Batch-Größen und Speicher."),
            ("context", "Kontext", "Kontextgröße, KV-Cache und RoPE."),
            ("chat", "Chat und Modelle", "Templates, Draft-Modelle, LoRA und Vision."),
            ("network", "Netzwerk", "Host, Port, Timeouts und TLS."),
        ];
        let section_cards = sections
            .into_iter()
            .map(|(id, title, description)| {
                let fields = KOBOLDCPP_FIELDS
                    .iter()
                    .filter(|field| field.section == id)
                    .map(|field| self.render_koboldcpp_field(field, cx).into_any_element())
                    .collect::<Vec<_>>();
                Self::settings_card(cx)
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1()
                            .child(
                                Label::new(title)
                                    .id(format!("koboldcpp-section-{id}-title"))
                                    .text_sm(),
                            )
                            .child(
                                Label::new(description)
                                    .id(format!("koboldcpp-section-{id}-description"))
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(v_flex().w_full().gap_4().children(fields))
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        v_flex()
            .w_full()
            .gap_4()
            .child(Self::settings_page_header(
                "KoboldCpp Vulkan".into(),
                "Alle vorbereiteten Einstellungen untereinander.".into(),
                cx,
            ))
            .child(
                Self::settings_card(cx)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                Label::new("Backend-Status")
                                    .id("koboldcpp-status-label")
                                    .text_sm(),
                            )
                            .child(
                                Label::new("In Vorbereitung")
                                    .id("koboldcpp-status")
                                    .text_xs()
                                    .text_color(cx.theme().primary),
                            ),
                    )
                    .child(
                        Label::new(
                            "Die Werte werden gespeichert, aber KoboldCpp wird noch nicht gestartet und ist nicht als Chat-Provider wählbar.",
                        )
                        .id("koboldcpp-planned-note")
                        .w_full()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(format!("Gespeicherte API-Basis-URL: {api_base}"))
                            .id("koboldcpp-api-url")
                            .w_full()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(actions)
            .children(section_cards)
            .child(
                Self::settings_card(cx)
                    .child(
                        Label::new("Zugangsdaten")
                            .id("koboldcpp-credentials-title")
                            .text_sm(),
                    )
                    .child(self.credential_editor_with_label(
                        "KCPP_PASSWORD",
                        "API-Passwort",
                        cx,
                    ))
                    .child(self.credential_editor_with_label(
                        "KCPP_ADMIN_PASSWORD",
                        "Admin-Passwort",
                        cx,
                    ))
                    .child(
                        Label::new(
                            "Die Zugangsdaten werden sicher gespeichert, aber bis zur Backend-Anbindung nicht verwendet.",
                        )
                        .id("koboldcpp-credentials-note")
                        .w_full()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(
                Label::new(
                    "Defaults und Flags: KoboldCpp 1.122.1 · koboldcpp.net/docs/reference/flags/",
                )
                .id("koboldcpp-docs-note")
                .w_full()
                .text_xs()
                .text_color(cx.theme().muted_foreground),
            )
    }

    fn render_koboldcpp_field(
        &self,
        field: &'static KoboldCppField,
        cx: &Context<Self>,
    ) -> Div {
        let control: AnyElement = match field.kind {
            KoboldCppFieldKind::Text
            | KoboldCppFieldKind::Integer
            | KoboldCppFieldKind::Float => {
                let Some(input) = self.koboldcpp_inputs.get(field.id).cloned() else {
                    return h_flex();
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Input::new(&input)
                            .small()
                            .aria_label(format!("KoboldCpp {}", field.label)),
                    )
                    .into_any_element()
            }
            KoboldCppFieldKind::Boolean => {
                let enabled = self
                    .koboldcpp_draft
                    .get(field.id)
                    .map(String::as_str)
                    .unwrap_or(field.default)
                    == "true";
                h_flex()
                    .w_full()
                    .justify_end()
                    .child(
                        Switch::new(format!("koboldcpp-toggle-{}", field.id))
                            .small()
                            .accessibility_label(field.label)
                            .checked(enabled)
                            .on_change(cx.listener(move |this, requested: &bool, _, cx| {
                                this.set_koboldcpp_value(
                                    field.id,
                                    requested.to_string(),
                                    cx,
                                );
                            })),
                    )
                    .into_any_element()
            }
            KoboldCppFieldKind::Choice => {
                let selected = self
                    .koboldcpp_draft
                    .get(field.id)
                    .cloned()
                    .unwrap_or_else(|| field.default.to_string());
                let app = cx.entity().downgrade();
                let id = field.id;
                let choices = field.choices;
                Button::new(format!("koboldcpp-choice-{}", field.id))
                    .outline()
                    .small()
                    .w_full()
                    .accessibility_label(format!("KoboldCpp {}", field.label))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                Label::new(selected.clone())
                                    .id(format!("koboldcpp-value-{}", field.id))
                                    .text_xs(),
                            )
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(px(12.0))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .dropdown_menu(move |menu, _, _| {
                        let mut menu = menu;
                        for &choice in choices {
                            let app = app.clone();
                            menu = menu.item(
                                PopupMenuItem::new(choice)
                                    .checked(selected == choice)
                                    .on_click(move |_, _, cx| {
                                        let _ = app.update(cx, |app, cx| {
                                            app.set_koboldcpp_value(
                                                id,
                                                choice.to_string(),
                                                cx,
                                            );
                                        });
                                    }),
                            );
                        }
                        menu
                    })
                    .into_any_element()
            }
        };

        h_flex()
            .w_full()
            .items_center()
            .gap_3()
            .child(
                v_flex()
                    .w(px(290.0))
                    .flex_shrink_0()
                    .gap_1()
                    .child(
                        Label::new(field.label)
                            .id(format!("koboldcpp-label-{}", field.id))
                            .w_full()
                            .text_xs(),
                    )
                    .child(
                        Label::new(field.flag)
                            .id(format!("koboldcpp-flag-{}", field.id))
                            .w_full()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(div().flex_1().min_w_0().child(control))
    }

    fn render_mcp_settings(&mut self, cx: &mut Context<Self>) -> Div {
        let servers = self.config.mcp_servers.clone();
        let server_rows: Vec<Div> = servers
            .iter()
            .enumerate()
            .map(|(index, server)| {
                let environment = server.auth.credential_env().unwrap_or("").to_string();
                let toggle = Switch::new(format!("mcp-toggle-{index}"))
                    .small()
                    .accessibility_label(server.name.clone())
                    .checked(server.enabled)
                    .on_change(cx.listener(move |this, requested: &bool, _, cx| {
                        this.toggle_mcp(index, *requested, cx);
                    }));
                let mut row = Self::settings_card(cx)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(
                                        Label::new(server.name.clone())
                                            .id(format!("mcp-name-{index}"))
                                            .text_sm(),
                                    )
                                    .child(
                                        Label::new(server.url.clone())
                                            .id(format!("mcp-url-{index}"))
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground),
                                    ),
                            )
                            .child(toggle),
                    );
                if !environment.is_empty() {
                    row = row.child(self.credential_editor(&environment, cx));
                }
                row
            })
            .collect();

        v_flex()
            .w_full()
            .gap_4()
            .child(Self::settings_page_header(
                "MCP Connectoren".into(),
                "Feste gehostete Streamable-HTTP-Connectoren; freie eigene Einträge sind nicht vorgesehen.".into(),
                cx,
            ))
            .children(server_rows)
    }

    fn render_chart_settings(&mut self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .w_full()
            .gap_4()
            .child(Self::settings_page_header(
                "Diagramme und Daten".into(),
                "Lokales Rendering und Export.".into(),
                cx,
            ))
            .child(
                Self::settings_card(cx)
                    .child(
                        Label::new(
                            "Mermaid, Vega und Vega-Lite werden lokal als SVG gerendert.",
                        )
                        .id("charts-rendering")
                        .text_sm(),
                    )
                    .child(
                        Label::new(
                            "Externe Daten, Plugins und Google Fonts sind standardmäßig blockiert.",
                        )
                        .id("charts-security")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(format!(
                            "Export-Verzeichnis: {}",
                            self.workspace.join(&self.config.charts.output_dir).display()
                        ))
                            .id("chart-workspace")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
    }

    fn credential_editor(&self, environment: &str, cx: &Context<Self>) -> Div {
        self.credential_editor_with_label(environment, "API-Schlüssel", cx)
    }

    fn credential_editor_with_label(
        &self,
        environment: &str,
        label: &str,
        cx: &Context<Self>,
    ) -> Div {
        let environment = environment.to_string();
        let Some(input) = self.credential_inputs.get(&environment).cloned() else {
            return h_flex();
        };
        let configured = self.credential_configured.contains(&environment);
        let save_environment = environment.clone();
        let delete_environment = environment.clone();
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new(label.to_string())
                            .id(format!("credential-label-{environment}"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Label::new(if configured {
                            "Konfiguriert"
                        } else {
                            "Nicht konfiguriert"
                        })
                        .id(format!("credential-state-{environment}"))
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
                        div().flex_1().child(
                            Input::new(&input)
                                .small()
                                .mask_toggle()
                                .aria_label(format!("Credential {environment}")),
                        ),
                    )
                    .child(
                        Button::new(format!("save-{environment}"))
                            .outline()
                            .small()
                            .label("Speichern")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save_credential(&save_environment, window, cx);
                            })),
                    )
                    .child(
                        Button::new(format!("delete-{environment}"))
                            .ghost()
                            .small()
                            .label("Löschen")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.delete_credential(&delete_environment, window, cx);
                            })),
                    ),
            )
    }
}
