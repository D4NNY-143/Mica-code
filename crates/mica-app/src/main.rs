#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

mod chat;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod hybrid_chrome;

use std::borrow::Cow;

#[cfg(not(target_os = "linux"))]
use gpui_kit::component::TitleBar;
use gpui_kit::*;

struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let own: Option<&'static [u8]> = match path {
            "assets/mica-code.png" => Some(include_bytes!("../../../assets/mica-code.png")),
            "assets/mica-code-256.png" => {
                Some(include_bytes!("../../../assets/mica-code-256.png"))
            }
            _ => None,
        };
        if let Some(bytes) = own {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
}

fn app_icon() -> std::sync::Arc<image::RgbaImage> {
    std::sync::Arc::new(
        image::load_from_memory(include_bytes!("../../../assets/mica-code-256.png"))
            .expect("embedded Mica-code icon must be valid")
            .to_rgba8(),
    )
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
            #[cfg(not(target_os = "linux"))]
            let mut options = {
                let mut options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1100.0), px(640.0))),
                    app_id: Some("mica-code".into()),
                    ..TitleBar::window_options()
                };
                options.icon = Some(app_icon());
                options
            };
            #[cfg(target_os = "linux")]
            let mut options = {
                let mut options = hybrid_chrome::window_options(cx);
                options.window_bounds = Some(WindowBounds::Windowed(bounds));
                options.window_min_size = Some(size(px(1100.0), px(640.0)));
                options.icon = Some(app_icon());
                options
            };
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some("Mica-code".into());
            }
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| chat::MicaApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
