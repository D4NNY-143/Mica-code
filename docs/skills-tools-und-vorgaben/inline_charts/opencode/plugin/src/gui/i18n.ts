import type { Catalog } from "@opencode/plugin/gui"

/**
 * Copy for the desktop windows. Every key exists in English, which is also the fallback for any
 * locale a key is missing from.
 */
export const messages: Catalog = {
  en: {
    "chart.rendering": "Rendering chart…",
    "chart.failed": "This chart could not be rendered",
    "chart.reasoning": "Charts are drawn in the answer, not in the reasoning.",
    "chart.controls": "Controls",
    "chart.showSource": "Show source",
    "chart.zoomHint": "Ctrl/Cmd + wheel zooms · double click resets",
    "chart.zoomReset": "Zoom {{percent}} % — reset",
    "chart.unsafeConfig":
      "This source tries to change Mermaid's securityLevel. The inline renderer keeps securityLevel on strict, so the chart was not drawn.",
    "action.saveSvg": "Save as SVG",
    "action.savePng": "Save as PNG",
    "action.store": "Store in the workspace",
    "action.showFolder": "Show folder",
    "action.saveCopy": "Save a copy…",
    "command.showFolder": "Show the chart folder",
    "toast.saved.title": "Chart written",
    "toast.stored.title": "Chart stored in the workspace",
    "toast.saved.description": "{{files}} in {{directory}}",
    "toast.saved.failed": "The chart files could not be written",
    "toast.save.title": "Chart saved",
    "toast.save.cancelled": "Saving was cancelled",
    "toast.save.failed": "The chart could not be saved",
  },
  de: {
    "chart.rendering": "Diagramm wird gezeichnet…",
    "chart.failed": "Dieses Diagramm konnte nicht gezeichnet werden",
    "chart.reasoning": "Diagramme werden in der Antwort gezeichnet, nicht im Reasoning.",
    "chart.controls": "Steuerung",
    "chart.showSource": "Quelle anzeigen",
    "chart.zoomHint": "Strg/Cmd + Mausrad zoomt · Doppelklick setzt zurück",
    "chart.zoomReset": "Zoom {{percent}} % — zurücksetzen",
    "chart.unsafeConfig":
      "Diese Quelle versucht, Mermaids securityLevel zu ändern. Der Inline-Renderer hält securityLevel auf strict, deshalb wurde das Diagramm nicht gezeichnet.",
    "action.saveSvg": "Als SVG speichern",
    "action.savePng": "Als PNG speichern",
    "action.store": "Im Workspace ablegen",
    "action.showFolder": "Ordner zeigen",
    "action.saveCopy": "Kopie speichern…",
    "command.showFolder": "Chart-Ordner zeigen",
    "toast.saved.title": "Chart geschrieben",
    "toast.stored.title": "Chart im Workspace abgelegt",
    "toast.saved.description": "{{files}} in {{directory}}",
    "toast.saved.failed": "Die Chart-Dateien konnten nicht geschrieben werden",
    "toast.save.title": "Chart gespeichert",
    "toast.save.cancelled": "Speichern wurde abgebrochen",
    "toast.save.failed": "Das Chart konnte nicht gespeichert werden",
  },
}
