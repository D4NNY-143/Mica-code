use std::fs;
use std::io::Write;
use std::num::NonZeroU64;
use std::path::{Component, Path, PathBuf};

use mermaid_rs_renderer::{LayoutConfig, RenderOptions, Theme, render_with_options};
use mica_domain::charts::{
    ChartError, ChartKind, ChartSettings, validate_mermaid, validate_vega,
};
use roxmltree::Document;
use vl_convert_rs::{
    BaseUrlSetting, SvgOpts, VlConverter, VlOpts, VlcConfig, VgOpts,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RenderedChart {
    pub kind: ChartKind,
    pub svg: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone)]
pub struct ChartRenderer {
    settings: ChartSettings,
    converter: VlConverter,
}

impl ChartRenderer {
    pub fn new(settings: ChartSettings) -> Result<Self, ChartError> {
        settings.validate().map_err(ChartError)?;
        let converter = VlConverter::with_config(VlcConfig {
            num_workers: NonZeroU64::new(1).expect("one worker is non-zero"),
            base_url: BaseUrlSetting::Disabled,
            allowed_base_urls: settings.allow_external_data.clone(),
            auto_google_fonts: false,
            embed_local_fonts: false,
            google_fonts: Vec::new(),
            max_v8_heap_size_mb: NonZeroU64::new(512),
            max_v8_execution_time_secs: NonZeroU64::new(15),
            vega_plugins: Vec::new(),
            plugin_import_domains: Vec::new(),
            allow_per_request_plugins: false,
            allow_google_fonts: false,
            per_request_plugin_import_domains: Vec::new(),
            ..VlcConfig::default()
        })
        .map_err(|error| ChartError(format!("could not initialize Vega renderer: {error}")))?;
        Ok(Self {
            settings,
            converter,
        })
    }

    pub async fn render(
        &self,
        kind: ChartKind,
        source: &str,
    ) -> Result<RenderedChart, ChartError> {
        match kind {
            ChartKind::Mermaid => {
                validate_mermaid(source, &self.settings)?;
                let source = source.to_string();
                let settings = self.settings.clone();
                tokio::task::spawn_blocking(move || render_mermaid(&source, &settings))
                    .await
                    .map_err(|error| ChartError(format!("Mermaid renderer failed: {error}")))?
            }
            ChartKind::Vega | ChartKind::VegaLite => {
                let validated = validate_vega(source, &self.settings)?;
                if validated.format != kind {
                    return Err(ChartError(format!(
                        "fence language '{}' does not match the detected {} spec",
                        kind.as_str(),
                        validated.format.as_str()
                    )));
                }
                let output = match kind {
                    ChartKind::Vega => {
                        self.converter
                            .vega_to_svg(
                                validated.spec,
                                VgOpts::default(),
                                SvgOpts { bundle: true },
                            )
                            .await
                    }
                    ChartKind::VegaLite => {
                        self.converter
                            .vegalite_to_svg(
                                validated.spec,
                                VlOpts::default(),
                                SvgOpts { bundle: true },
                            )
                            .await
                    }
                    ChartKind::Mermaid => unreachable!(),
                }
                .map_err(|error| ChartError(format!("Vega renderer failed: {error}")))?;
                finish_svg(kind, output.svg, &self.settings)
            }
        }
    }

    pub fn export_svg(
        &self,
        workspace: &Path,
        chart: &RenderedChart,
        file_name: &str,
    ) -> Result<PathBuf, ChartError> {
        export_svg_with_settings(&self.settings, workspace, chart, file_name)
    }
}

fn export_svg_with_settings(
    settings: &ChartSettings,
    workspace: &Path,
    chart: &RenderedChart,
    file_name: &str,
) -> Result<PathBuf, ChartError> {
    settings.validate().map_err(ChartError)?;
    validate_svg(&chart.svg, settings)?;
    validate_file_name(file_name)?;
    let directory = prepare_output_directory(workspace, &settings.output_dir)?;
    let path = directory.join(file_name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| {
            ChartError(format!(
                "could not create chart export '{}': {error}",
                path.display()
            ))
        })?;
    if let Err(error) = file.write_all(chart.svg.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(ChartError(format!("could not write chart export: {error}")));
    }
    Ok(path)
}

fn render_mermaid(source: &str, settings: &ChartSettings) -> Result<RenderedChart, ChartError> {
    let options = RenderOptions {
        theme: Theme::modern(),
        layout: LayoutConfig {
            fast_text_metrics: true,
            ..LayoutConfig::default()
        },
    };
    let svg = render_with_options(source, options)
        .map_err(|error| ChartError(format!("Mermaid renderer failed: {error}")))?;
    finish_svg(ChartKind::Mermaid, svg, settings)
}

fn finish_svg(
    kind: ChartKind,
    svg: String,
    settings: &ChartSettings,
) -> Result<RenderedChart, ChartError> {
    validate_svg(&svg, settings)?;
    let size = svg_size(&svg)
        .ok_or_else(|| ChartError("rendered SVG has no usable width, height or viewBox".into()))?;
    Ok(RenderedChart {
        kind,
        svg,
        width: size.0,
        height: size.1,
    })
}

fn svg_size(svg: &str) -> Option<(f64, f64)> {
    let document = Document::parse(svg).ok()?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }
    let view_box = root.attribute("viewBox").and_then(|value| {
        let parts: Option<Vec<f64>> = value
            .split(|character: char| character.is_whitespace() || character == ',')
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<f64>().ok())
            .collect();
        let parts = parts?;
        (parts.len() == 4 && parts[2] > 0.0 && parts[3] > 0.0)
            .then(|| [parts[0], parts[1], parts[2], parts[3]])
    });
    let length = |name| {
        root.attribute(name).and_then(|value| {
            value
                .trim()
                .strip_suffix("px")
                .unwrap_or(value.trim())
                .parse::<f64>()
                .ok()
        })
        .filter(|value| value.is_finite() && *value > 0.0)
    };
    let width = length("width");
    let height = length("height");
    match (width, height, view_box) {
        (Some(width), Some(height), _) => Some((width, height)),
        (Some(width), None, Some(view_box)) => {
            Some((width, width * view_box[3] / view_box[2]))
        }
        (None, Some(height), Some(view_box)) => {
            Some((height * view_box[2] / view_box[3], height))
        }
        (None, None, Some(view_box)) => Some((view_box[2], view_box[3])),
        _ => None,
    }
    .filter(|(width, height)| {
        width.is_finite()
            && height.is_finite()
            && *width > 0.0
            && *height > 0.0
            && *width <= 1_000_000.0
            && *height <= 1_000_000.0
    })
}

fn validate_svg(svg: &str, settings: &ChartSettings) -> Result<(), ChartError> {
    let document = Document::parse(svg)
        .map_err(|error| ChartError(format!("rendered SVG is not valid XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err(ChartError("rendered chart root is not an SVG element".into()));
    }
    for element in document.descendants() {
        if element.is_pi() {
            return Err(ChartError(
                "rendered SVG contains a processing instruction".into(),
            ));
        }
        if !element.is_element() {
            continue;
        }
        let element_name = element.tag_name().name().to_ascii_lowercase();
        if matches!(
            element_name.as_str(),
            "script"
                | "foreignobject"
                | "iframe"
                | "object"
                | "embed"
                | "portal"
                | "fencedframe"
                | "animate"
                | "animatemotion"
                | "animatetransform"
                | "set"
                | "discard"
                | "handler"
                | "listener"
                | "meta"
        ) {
            return Err(ChartError(format!(
                "rendered SVG contains a blocked <{}> element",
                element.tag_name().name()
            )));
        }
        if element_name == "style" {
            let css = element
                .children()
                .filter_map(|node| node.text())
                .collect::<String>();
            if !css_is_safe(&css, settings) {
                return Err(ChartError(
                    "rendered SVG contains an unsafe stylesheet".into(),
                ));
            }
        }
        for attribute in element.attributes() {
            let name = attribute.name().to_ascii_lowercase();
            let value = attribute.value();
            if name.starts_with("on") {
                return Err(ChartError(format!(
                    "rendered SVG contains event handler '{name}'"
                )));
            }
            if name == "style" && !css_is_safe(value, settings) {
                return Err(ChartError(
                    "rendered SVG contains an unsafe style attribute".into(),
                ));
            }
            if name == "base"
                || (value.to_ascii_lowercase().contains("url(")
                    && !css_is_safe(value, settings))
            {
                return Err(ChartError(format!(
                    "rendered SVG attribute '{name}' contains a blocked reference"
                )));
            }
            if contains_active_content(value) {
                return Err(ChartError(format!(
                    "rendered SVG attribute '{name}' contains active content"
                )));
            }
            if matches!(name.as_str(), "href" | "src" | "xlink:href")
                && !reference_is_safe(value, settings)
            {
                return Err(ChartError(format!(
                    "rendered SVG attribute '{name}' contains a blocked reference"
                )));
            }
        }
    }
    Ok(())
}

fn css_is_safe(css: &str, settings: &ChartSettings) -> bool {
    let lower = css.to_ascii_lowercase();
    if lower.contains("@import")
        || lower.contains("@font-face")
        || lower.contains("expression(")
        || lower.contains("-moz-binding")
        || lower.contains("behavior:")
        || contains_active_content(css)
    {
        return false;
    }
    let mut remainder = lower.as_str();
    while let Some(start) = remainder.find("url(") {
        let after = &remainder[start + 4..];
        let Some(end) = after.find(')') else {
            return false;
        };
        let reference = after[..end].trim().trim_matches(['\'', '"']);
        if !reference_is_safe(reference, settings) {
            return false;
        }
        remainder = &after[end + 1..];
    }
    true
}

fn contains_active_content(value: &str) -> bool {
    let compact: String = value
        .chars()
        .filter(|character| !character.is_whitespace() && !character.is_control())
        .flat_map(char::to_lowercase)
        .collect();
    compact.contains("javascript:")
        || compact.contains("vbscript:")
        || compact.contains("data:text/html")
        || compact.contains("data:application/xhtml")
        || compact.contains("data:image/svg+xml")
}

fn reference_is_safe(reference: &str, settings: &ChartSettings) -> bool {
    let reference = reference.trim();
    if reference.starts_with('#') && reference.len() > 1 {
        return true;
    }
    let lower = reference.to_ascii_lowercase();
    if [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    {
        return true;
    }
    let Ok(url) = url::Url::parse(reference) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let origin = url.origin().ascii_serialization();
    settings
        .allow_external_data
        .iter()
        .any(|allowed| allowed == &origin)
}

fn validate_file_name(file_name: &str) -> Result<(), ChartError> {
    let path = Path::new(file_name);
    let valid = !file_name.is_empty()
        && file_name.len() <= 128
        && file_name.ends_with(".svg")
        && file_name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
        && path.components().count() == 1
        && matches!(path.components().next(), Some(Component::Normal(_)));
    if !valid {
        return Err(ChartError(
            "chart export name must be one plain ASCII .svg file name".into(),
        ));
    }
    Ok(())
}

fn prepare_output_directory(workspace: &Path, relative: &Path) -> Result<PathBuf, ChartError> {
    let workspace = fs::canonicalize(workspace).map_err(|error| {
        ChartError(format!("session workspace is not accessible: {error}"))
    })?;
    if relative.is_absolute()
        || relative.components().any(|component| {
            !matches!(component, Component::Normal(_) | Component::CurDir)
        })
    {
        return Err(ChartError(
            "chart output directory must stay relative to the session workspace".into(),
        ));
    }
    let desired = workspace.join(relative);
    let mut ancestor = desired.as_path();
    while !ancestor.exists() {
        ancestor = ancestor.parent().ok_or_else(|| {
            ChartError("could not find an existing chart output ancestor".into())
        })?;
    }
    let canonical_ancestor = fs::canonicalize(ancestor).map_err(|error| {
        ChartError(format!("could not resolve chart output directory: {error}"))
    })?;
    if !canonical_ancestor.starts_with(&workspace) {
        return Err(ChartError(
            "chart output directory escapes the session workspace".into(),
        ));
    }
    fs::create_dir_all(&desired).map_err(|error| {
        ChartError(format!("could not create chart output directory: {error}"))
    })?;
    let canonical = fs::canonicalize(&desired).map_err(|error| {
        ChartError(format!("could not resolve chart output directory: {error}"))
    })?;
    if !canonical.starts_with(&workspace) {
        return Err(ChartError(
            "chart output directory escapes the session workspace".into(),
        ));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_dimensions_use_view_box_when_percentages_are_present() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" viewBox="0 0 800 400"><path d="M0 0"/></svg>"#;
        assert_eq!(svg_size(svg), Some((800.0, 400.0)));
    }

    #[test]
    fn svg_sanitizer_rejects_active_content_and_external_references() {
        let settings = ChartSettings::default();
        assert!(validate_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
            &settings,
        )
        .is_err());
        assert!(validate_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect onclick="alert(1)"/></svg>"#,
            &settings,
        )
        .is_err());
        assert!(validate_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>"#,
            &settings,
        )
        .is_err());
        assert!(validate_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>@import "https://example.com/x.css";</style></svg>"#,
            &settings,
        )
        .is_err());
    }

    #[test]
    fn svg_sanitizer_accepts_local_fragments_and_safe_embedded_images() {
        let settings = ChartSettings::default();
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><path id="p" d="M0 0L1 1"/></defs><use href="#p"/><image href="data:image/png;base64,AA=="/><style>.a{fill:url(#gradient)}</style></svg>"##;
        assert!(validate_svg(svg, &settings).is_ok());
    }

    #[test]
    fn export_names_cannot_contain_paths() {
        assert!(validate_file_name("chart-1.svg").is_ok());
        assert!(validate_file_name("../chart.svg").is_err());
        assert!(validate_file_name("chart.png").is_err());
        assert!(validate_file_name("dir/chart.svg").is_err());
    }

    #[test]
    fn export_stays_in_the_workspace_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("mica-chart-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let chart = RenderedChart {
            kind: ChartKind::Mermaid,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10"><path d="M0 0L10 10"/></svg>"#.into(),
            width: 10.0,
            height: 10.0,
        };
        let settings = ChartSettings::default();
        let path = export_svg_with_settings(&settings, &root, &chart, "chart.svg").unwrap();
        assert!(path.starts_with(fs::canonicalize(&root).unwrap()));
        assert!(path.exists());
        assert!(export_svg_with_settings(&settings, &root, &chart, "chart.svg").is_err());

        let mut escaping = settings.clone();
        escaping.output_dir = PathBuf::from("../outside");
        assert!(export_svg_with_settings(&escaping, &root, &chart, "other.svg").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn native_renderers_work_offline_with_locked_down_config() {
        let renderer = ChartRenderer::new(ChartSettings::default()).unwrap();
        let config = renderer.converter.config().clone();
        assert!(config.allowed_base_urls.is_empty());
        assert!(matches!(config.base_url, BaseUrlSetting::Disabled));
        assert!(!config.auto_google_fonts);
        assert!(!config.allow_per_request_plugins);
        assert!(config.vega_plugins.is_empty());

        let mermaid = renderer
            .render(ChartKind::Mermaid, "flowchart LR\n A-->B")
            .await
            .unwrap();
        assert!(mermaid.svg.contains("<svg"));
        assert!(mermaid.width > 0.0 && mermaid.height > 0.0);
        assert!(!mermaid.svg.contains("<script"));
        assert!(!mermaid.svg.contains("foreignObject"));

        let vega = renderer
            .render(
                ChartKind::VegaLite,
                r#"{"$schema":"https://vega.github.io/schema/vega-lite/v6.json","data":{"values":[{"x":"A","y":2},{"x":"B","y":5}]},"mark":"bar","encoding":{"x":{"field":"x","type":"nominal"},"y":{"field":"y","type":"quantitative"}}}"#,
            )
            .await
            .unwrap();
        assert!(vega.svg.contains("<svg"));
        assert!(vega.width > 0.0 && vega.height > 0.0);
        assert!(!vega.svg.contains("<script"));
        assert!(!vega.svg.contains("foreignObject"));
    }
}
