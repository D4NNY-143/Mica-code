/**
 * Pinned versions of every chart library the plugin ships or validates with.
 *
 * `specs.md` records when and where each version was verified against the npm registry.
 * `scripts/selfcheck.mjs` fails when these constants, `package.json` and the packages that are
 * actually installed disagree with each other.
 */
export const VERSIONS = {
  mermaid: "12.3.0",
  vega: "6.4.0",
  vegaLite: "6.5.0",
  vegaEmbed: "7.3.0",
  opencodePlugin: "2.3.0",
} as const

/** The day the pinned versions above were checked against the npm registry. */
export const VERSIONS_CHECKED_AT = "2026-11-16"
