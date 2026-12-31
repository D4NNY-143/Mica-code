/**
 * The chart design system: one palette, one Vega-Lite config, one Mermaid init.
 *
 * Everything here is *defaults*. Vega-Lite merges the specification's own `config` over the config
 * passed to `vegaEmbed`, and a specification can always set its own mark colours; Mermaid keeps its
 * own `%%{init: …}%%` directives. So a chart author stays in charge, while a chart that says nothing
 * still looks like it belongs to this conversation.
 *
 * The colours are the Okabe–Ito set, which stays distinguishable for the three common types of colour
 * blindness (deuteranopia, protanopia, tritanopia). The dark variant is the same hue family lifted in
 * lightness so it holds contrast on `#18181b`; the light variant is the published set on white.
 */

export type ChartAppearance = "light" | "dark"

const OKABE_ITO_LIGHT = [
  "#0072B2",
  "#E69F00",
  "#009E73",
  "#CC79A7",
  "#56B4E9",
  "#D55E00",
  "#8C6D31",
  "#6B7280",
] as const

const OKABE_ITO_DARK = [
  "#4C9BE8",
  "#F0A83C",
  "#2FBF8F",
  "#E08CBB",
  "#7CC7F2",
  "#E8763A",
  "#C8A45C",
  "#A1A1AA",
] as const

/** The eight category colours of an appearance. */
export function categoryPalette(appearance: ChartAppearance): readonly string[] {
  return appearance === "dark" ? OKABE_ITO_DARK : OKABE_ITO_LIGHT
}

interface Ink {
  readonly ink: string
  readonly muted: string
  readonly grid: string
  readonly surface: string
}

function ink(appearance: ChartAppearance): Ink {
  return appearance === "dark"
    ? { ink: "#E4E4E7", muted: "#A1A1AA", grid: "#3F3F46", surface: "#18181B" }
    : { ink: "#18181B", muted: "#52525B", grid: "#E4E4E7", surface: "#FFFFFF" }
}

/**
 * The Vega-Lite config for the conversation surface.
 *
 * Rounded bars, quiet dashed grid lines without axis rules, a soft hierarchy in the type, and a
 * transparent background so the chart sits on the card instead of painting a second one.
 */
export function vegaConfig(appearance: ChartAppearance, fontFamily?: string): Record<string, unknown> {
  const { ink: strong, muted, grid, surface } = ink(appearance)
  return {
    background: "transparent",
    font: fontFamily ?? "Inter, system-ui, -apple-system, Segoe UI, sans-serif",
    view: { stroke: "transparent" },
    title: {
      color: strong,
      subtitleColor: muted,
      fontSize: 15,
      subtitleFontSize: 12,
      fontWeight: 600,
      subtitleFontWeight: 400,
      anchor: "start",
      offset: 10,
      subtitlePadding: 4,
    },
    axis: {
      grid: true,
      gridColor: grid,
      gridOpacity: 0.55,
      gridDash: [2, 3],
      domain: false,
      ticks: false,
      labelColor: muted,
      labelFontSize: 11,
      labelPadding: 6,
      titleColor: muted,
      titleFontSize: 11,
      titleFontWeight: 500,
      titlePadding: 8,
    },
    legend: {
      labelColor: muted,
      titleColor: muted,
      labelFontSize: 11,
      titleFontSize: 11,
      symbolType: "circle",
      symbolSize: 90,
      orient: "bottom",
      direction: "horizontal",
      columns: 4,
      offset: 8,
      labelLimit: 180,
    },
    range: { category: categoryPalette(appearance) },
    // Rounded value ends; a stacked bar keeps its inner edges straight.
    bar: { cornerRadiusEnd: 4, opacity: 1 },
    line: { strokeCap: "round", strokeJoin: "round", strokeWidth: 2.5 },
    trail: { strokeCap: "round" },
    area: { line: true, opacity: 0.35 },
    point: { filled: true, opacity: 0.95, size: 70, stroke: surface, strokeWidth: 1.5 },
    circle: { size: 70 },
    arc: { cornerRadius: 3, padAngle: 0.02 },
    rect: { cornerRadius: 3 },
    rule: { color: muted, strokeDash: [4, 4] },
    text: { fill: muted, fontSize: 11 },
    tooltip: { content: "data" },
  }
}

/**
 * Mermaid's `base` theme is the only one whose variables can be replaced, so it is the theme both
 * appearances are built from. `themeCSS` is the escape hatch for the parts Mermaid has no variable
 * for: node corners, rounded line joins, a soft shadow, and the cluster background.
 */
export function mermaidInit(appearance: ChartAppearance, fontFamily?: string): Record<string, unknown> {
  const dark = appearance === "dark"
  const { ink: strong, muted, grid, surface } = ink(appearance)

  const themeVariables = {
    darkMode: dark,
    background: "transparent",
    fontFamily: fontFamily ?? "Inter, system-ui, -apple-system, Segoe UI, sans-serif",
    fontSize: "15px",
    primaryColor: dark ? "#1F2937" : "#F4F4F5",
    primaryTextColor: dark ? "#E5E7EB" : "#18181B",
    primaryBorderColor: dark ? "#3F4653" : "#D4D4D8",
    secondaryColor: dark ? "#111827" : "#E4E4E7",
    tertiaryColor: dark ? "#0B0F14" : "#FAFAFA",
    lineColor: dark ? "#6B8FBF" : "#4C78A8",
    textColor: dark ? "#D4D4D8" : "#3F3F46",
    edgeLabelBackground: surface,
    clusterBkg: "transparent",
    clusterBorder: grid,
    nodeBorder: dark ? "#3F4653" : "#D4D4D8",
    mainBkg: dark ? "#1F2937" : "#F4F4F5",
    titleColor: strong,
    attributeBackgroundColorOdd: dark ? "#111827" : "#F4F4F5",
    attributeBackgroundColorEven: dark ? "#0B0F14" : "#FAFAFA",
    actorBkg: dark ? "#1F2937" : "#F4F4F5",
    actorBorder: dark ? "#3F4653" : "#D4D4D8",
    actorTextColor: dark ? "#E5E7EB" : "#18181B",
    signalColor: muted,
    signalTextColor: muted,
    labelBoxBkgColor: dark ? "#1F2937" : "#F4F4F5",
    labelBoxBorderColor: dark ? "#3F4653" : "#D4D4D8",
    labelTextColor: dark ? "#E5E7EB" : "#18181B",
  }

  const themeCSS = `
    .node rect, .node circle, .node ellipse, .node polygon, .node path {
      rx: 9px; ry: 9px;
      stroke-width: 1px;
      filter: drop-shadow(0 1px 2px rgba(0, 0, 0, ${dark ? "0.35" : "0.10"}));
    }
    .nodeLabel, .label, .edgeLabel { font-weight: 500; }
    .edgePath path, .flowchart-link, .messageLine0, .messageLine1 {
      stroke-linecap: round;
      stroke-linejoin: round;
      stroke-width: 1.4px;
    }
    .marker, .arrowheadPath { stroke-linejoin: round; }
    .cluster rect { rx: 14px; ry: 14px; stroke-dasharray: 3 4; }
    .edgeLabel foreignObject div { border-radius: 6px; padding: 1px 5px; }
    .edgeLabel rect { rx: 6px; ry: 6px; opacity: 0.9; }
    .sectionTitle, .titleText { font-weight: 600; }
  `

  return {
    startOnLoad: false,
    securityLevel: "strict",
    suppressErrorRendering: true,
    theme: "base",
    themeVariables,
    themeCSS,
    fontFamily: fontFamily ?? "Inter, system-ui, -apple-system, Segoe UI, sans-serif",
    flowchart: {
      curve: "basis",
      nodeSpacing: 42,
      rankSpacing: 56,
      padding: 12,
      useMaxWidth: true,
      // SVG labels instead of `foreignObject` + HTML. Mermaid measures HTML labels with `getBBox`
      // while it draws; inside a virtualised timeline that was measured before the row had its
      // width, which collapsed the labels and left empty node boxes. SVG text is laid out by the
      // renderer itself and does not depend on the block being measured first.
      htmlLabels: false,
    },
    sequence: { useMaxWidth: true, actorMargin: 46, messageMargin: 34, mirrorActors: false },
    gantt: { useMaxWidth: true, barHeight: 22, barGap: 6 },
  }
}
