// Inline-Charts MCP-Server — stdio, JSON-RPC (newline-delimited), keine Abhaengigkeiten.
// Stellt zwei Tools mit MCP-App-UI (SEP-1865) bereit:
//   chart_vega     -> ui://inline-charts/vega    (interaktives Vega-Lite-Chart)
//   chart_mermaid  -> ui://inline-charts/mermaid (interaktives Mermaid-Diagramm)
// Die View-HTMLs werden beim Start aus view/ zusammengebaut (alles inline, kein Netz).

import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const VIEW = path.join(ROOT, "view");

const MIME = "text/html;profile=mcp-app";
const SUPPORTED_VERSIONS = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
const SERVER_INFO = { name: "inline-charts", version: "1.0.0", title: "Inline-Charts" };

const URI_VEGA = "ui://inline-charts/vega";
const URI_MERMAID = "ui://inline-charts/mermaid";
const URI_BARS = "ui://inline-charts/bars";

function readView(name) {
  return fs.readFileSync(path.join(VIEW, name), "utf8");
}

function fill(tpl, token, value) {
  return tpl.split(token).join(value);
}

const LIBS = { vega: "vega.iife.js", mermaid: "mermaid.min.js", bars: null };
const APPS = { vega: "app.js", mermaid: "app.js", bars: "app-bars.js" };

function buildHtml(kind) {
  let html = readView("template.html");
  html = fill(html, "/*__STYLE__*/", readView("style.css"));
  html = fill(html, "/*__EXTAPPS__*/", readView("extapps.iife.js"));
  html = fill(html, "/*__LIBS__*/", LIBS[kind] ? readView(LIBS[kind]) : "");
  html = fill(html, "/*__APP__*/", readView(APPS[kind]));
  html = fill(html, "__CHART_KIND__", kind);
  return html;
}

let HTML = {};
try {
  HTML = { vega: buildHtml("vega"), mermaid: buildHtml("mermaid"), bars: buildHtml("bars") };
  process.stderr.write(`inline-charts: View-HTML gebaut (vega ${HTML.vega.length}, mermaid ${HTML.mermaid.length}, bars ${HTML.bars.length} Zeichen)\n`);
} catch (err) {
  process.stderr.write(`inline-charts: View-HTML konnte nicht gebaut werden: ${err.message}\n`);
}

const TOOLS = [
  {
    name: "chart_vega",
    title: "Interaktives Datenchart (Vega-Lite)",
    description: "Oeffnet ein interaktives Vega-Lite-Datenchart als MCP-App inline im Chat (Balken, Linie, Punkt, Heatmap, Anteile). Hover zeigt Tooltips (automatisch aktiviert); Zoom/Pan ueber spec.params mit select interval und bind scales. Daten muessen inline als data.values vorliegen — data.url wird abgelehnt, die Sandbox hat kein Netz. Nur echte Daten verwenden, nichts erfinden.",
    inputSchema: {
      type: "object",
      properties: {
        spec: {
          type: "object",
          description: "Vega-Lite-Spec als Objekt. Daten immer inline als data.values einbetten (data.url ist in der Sandbox nicht erlaubt). Hover-Tooltips werden automatisch aktiviert; fuer Zoom/Pan ein params-Element mit select interval und bind scales ergaenzen."
        },
        title: { type: "string", description: "Optionaler Titel; trug die Aussage, wenn das Chart einen Punkt hat." }
      },
      required: ["spec"]
    },
    _meta: { ui: { resourceUri: URI_VEGA, visibility: ["model", "app"] } }
  },
  {
    name: "chart_mermaid",
    title: "Interaktives Mermaid-Diagramm",
    description: "Oeffnet ein Mermaid-Diagramm als MCP-App inline im Chat. Interaktiv: Mausrad zoomt, Ziehen verschiebt, Doppelklick setzt zurueck. Argument code: Mermaid-Quelltext (klein halten, max. ~15 Knoten, Satzzeichen in Knoten-Texten in Anfuehrungszeichen). Optional title.",
    inputSchema: {
      type: "object",
      properties: {
        code: { type: "string", description: "Mermaid-Quelltext, z. B. flowchart LR A[Anfrage] --> B{Cache?}" },
        title: { type: "string", description: "Optionaler Titel." }
      },
      required: ["code"]
    },
    _meta: { ui: { resourceUri: URI_MERMAID, visibility: ["model", "app"] } }
  },
  {
    name: "chart_bars",
    title: "Interaktives Balkenchart mit Detail-Panel",
    description: "Oeffnet ein horizontales Balkenchart (Ranking) als MCP-App inline im Chat. Interaktionsmodell: Hover oder Tastatur-Fokus zeigt eine Vorschau im Detail-Panel (andere Balken dimmen), Klick fixiert die Auswahl, optionale Zusatzinfos je Balken (z. B. Beispiel-Schlagzeile), Werte-Tabelle ein-/ausblendbar. Argumente: bars (Pflicht) = Array von {label, value, focus?, detail?{label?, text?}} in Anzeige-Reihenfolge (Ranking absteigend sortieren, sinnvoll bis ~9 Balken); optional title (These im Titel), subtitle (Einheit/Datenbasis), unit (Einheit der Werte), total (Gesamtsumme fuer Anteilsangaben), tableCaption. Nur echte Daten verwenden, nichts erfinden. Fuer generische Vega-Lite-Specs stattdessen chart_vega verwenden.",
    inputSchema: {
      type: "object",
      properties: {
        title: { type: "string", description: "Titel des Charts; traegt die Aussage, wenn das Chart einen Punkt hat." },
        subtitle: { type: "string", description: "Untertitel: Einheit und Datenbasis, z. B. 'Meldungen, 30. Dezember 2026'." },
        unit: { type: "string", description: "Einheit der Werte fuer das Detail-Panel, z. B. 'Meldungen'." },
        total: { type: "number", description: "Optionale Gesamtsumme; ermoeglicht Anteilsangaben und eine Gesamt-Zeile in der Tabelle." },
        bars: {
          type: "array",
          items: {
            type: "object",
            properties: {
              label: { type: "string", description: "Kategorientext links am Balken." },
              value: { type: "number", description: "Wert des Balkens (>= 0)." },
              focus: { type: "boolean", description: "true = Akzentfarbe (Signaturelement), sonst grau." },
              detail: {
                type: "object",
                properties: {
                  label: { type: "string", description: "Kleiner Label-Text im Detail-Panel, z. B. 'Beispielmeldung'." },
                  text: { type: "string", description: "Zusatzinfo im Detail-Panel, z. B. eine Beispiel-Schlagzeile." }
                }
              }
            },
            required: ["label", "value"]
          },
          description: "Balken in Anzeige-Reihenfolge. Mindestens 1 Eintrag."
        },
        tableCaption: { type: "string", description: "Optionale Tabellen-Ueberschrift." }
      },
      required: ["bars"]
    },
    _meta: { ui: { resourceUri: URI_BARS, visibility: ["model", "app"] } }
  }
];

function send(obj) {
  process.stdout.write(JSON.stringify(obj) + "\n");
}
function result(id, res) {
  send({ jsonrpc: "2.0", id, result: res });
}
function rpcError(id, code, message) {
  send({ jsonrpc: "2.0", id, error: { code, message } });
}
function toolError(id, message) {
  result(id, { content: [{ type: "text", text: message }], isError: true });
}

// Design-Vorgaben, die sich vor dem Zeichnen pruefen lassen.
function vegaViolation(spec) {
  const units = [];
  (function walk(s) {
    units.push(s);
    for (const k of ["layer", "hconcat", "vconcat", "concat"]) if (Array.isArray(s[k])) s[k].forEach(walk);
    if (s.spec) walk(s.spec);
  })(spec);
  for (const u of units) {
    const mark = typeof u.mark === "string" ? u.mark : u.mark && u.mark.type;
    if (mark === "arc" && !(spec.usermeta && spec.usermeta.allowPie)) {
      return "Kreis-/Donutdiagramme sind zurueckgestellt: sortierte horizontale Balken verwenden. Nur auf ausdruecklichen Nutzerwunsch usermeta.allowPie=true setzen.";
    }
    const scale = u.resolve && u.resolve.scale;
    if (u.layer && scale && (scale.y === "independent" || scale.x === "independent")) {
      return "Zwei Achsen (independent scale) sind nicht erlaubt: zwei Charts oder auf eine gemeinsame Basis normieren.";
    }
    const color = u.encoding && u.encoding.color;
    const data = (u.data && u.data.values) || (spec.data && spec.data.values);
    if (color && color.field && color.type !== "quantitative" && color.type !== "temporal" && Array.isArray(data)) {
      if (new Set(data.map((d) => d && d[color.field])).size > 8) {
        return "Mehr als 8 Serienfarben: Rest in 'Sonstige' zusammenfassen oder Small Multiples verwenden.";
      }
    }
  }
  return null;
}

function handleMessage(msg) {
  if (!msg || typeof msg !== "object") return;
  const { id, method, params } = msg;
  const isRequest = id !== undefined && id !== null;

  if (method === "initialize") {
    const offered = params && typeof params.protocolVersion === "string" ? params.protocolVersion : null;
    const version = offered && SUPPORTED_VERSIONS.includes(offered) ? offered : "2025-11-25";
    if (isRequest) result(id, {
      protocolVersion: version,
      capabilities: { tools: { listChanged: false }, resources: { subscribe: false, listChanged: false } },
      serverInfo: SERVER_INFO
    });
    return;
  }
  if (method === "notifications/initialized" || method === "notifications/cancelled") return;
  if (method === "ping") { if (isRequest) result(id, {}); return; }
  if (method === "logging/setLevel") { if (isRequest) result(id, {}); return; }

  if (method === "tools/list") {
    if (isRequest) result(id, { tools: TOOLS });
    return;
  }

  if (method === "tools/call") {
    if (!isRequest) return;
    const name = params && params.name;
    const args = (params && params.arguments) || {};
    if (name === "chart_vega") {
      let spec = args.spec;
      if (typeof spec === "string") {
        try { spec = JSON.parse(spec); }
        catch { return toolError(id, "spec ist kein gueltiges JSON."); }
      }
      if (!spec || typeof spec !== "object" || Array.isArray(spec)) return toolError(id, "spec fehlt oder ist kein Objekt.");
      if (spec.data && typeof spec.data.url === "string") {
        return toolError(id, "data.url ist in der Sandbox nicht erlaubt — bitte data.values mit inline Daten verwenden.");
      }
      const violation = vegaViolation(spec);
      if (violation) return toolError(id, violation);
      return result(id, {
        content: [{ type: "text", text: "Chart-App geoeffnet" + (args.title ? `: ${args.title}` : "") + ". Das interaktive Chart (Hover-Tooltips, ggf. Zoom) erscheint inline in der Konversation." }]
      });
    }
    if (name === "chart_mermaid") {
      if (typeof args.code !== "string" || !args.code.trim()) return toolError(id, "code fehlt oder ist leer.");
      if (/^\s*pie\b/m.test(args.code) && !args.code.includes("%% allow-pie")) {
        return toolError(id, "Kreisdiagramme sind zurueckgestellt: chart_bars verwenden. Nur auf ausdruecklichen Nutzerwunsch die Zeile %% allow-pie ergaenzen.");
      }
      return result(id, {
        content: [{ type: "text", text: "Diagramm-App geoeffnet" + (args.title ? `: ${args.title}` : "") + ". Das interaktive Diagramm (Mausrad-Zoom, Ziehen, Doppelklick-Reset) erscheint inline in der Konversation." }]
      });
    }
    if (name === "chart_bars") {
      const bars = args.bars;
      if (!Array.isArray(bars) || bars.length === 0) return toolError(id, "bars fehlt oder ist leer.");
      for (let i = 0; i < bars.length; i++) {
        const b = bars[i];
        if (!b || typeof b !== "object") return toolError(id, `bars[${i}] ist kein Objekt.`);
        if (typeof b.label !== "string" || !b.label.trim()) return toolError(id, `bars[${i}].label fehlt.`);
        if (typeof b.value !== "number" || !isFinite(b.value) || b.value < 0) return toolError(id, `bars[${i}].value muss eine Zahl >= 0 sein.`);
        if (b.focus !== undefined && typeof b.focus !== "boolean") return toolError(id, `bars[${i}].focus muss boolean sein.`);
        if (b.detail !== undefined) {
          if (typeof b.detail !== "object" || b.detail === null) return toolError(id, `bars[${i}].detail muss ein Objekt sein.`);
          if (b.detail.label !== undefined && typeof b.detail.label !== "string") return toolError(id, `bars[${i}].detail.label muss ein String sein.`);
          if (b.detail.text !== undefined && typeof b.detail.text !== "string") return toolError(id, `bars[${i}].detail.text muss ein String sein.`);
        }
      }
      if (args.total !== undefined && (typeof args.total !== "number" || !isFinite(args.total) || args.total <= 0)) {
        return toolError(id, "total muss eine positive Zahl sein.");
      }
      return result(id, {
        content: [{ type: "text", text: `Balkenchart-App geoeffnet (${bars.length} Balken${args.title ? `, "${args.title}"` : ""}). Hover zeigt die Vorschau im Detail-Panel, Klick fixiert die Auswahl, die Werte-Tabelle ist aufklappbar — inline in der Konversation.` }]
      });
    }
    return rpcError(id, -32602, `Unbekanntes Tool: ${String(name)}`);
  }

  if (method === "resources/list") {
    if (isRequest) result(id, {
      resources: [
        { uri: URI_VEGA, name: "Inline-Charts: Vega-Lite", description: "Interaktives Datenchart (Vega-Lite)", mimeType: MIME },
        { uri: URI_MERMAID, name: "Inline-Charts: Mermaid", description: "Interaktives Diagramm (Mermaid)", mimeType: MIME },
        { uri: URI_BARS, name: "Inline-Charts: Balken mit Detail-Panel", description: "Interaktives Balkenchart (Hover-Vorschau, Klick fixiert, Tabelle)", mimeType: MIME }
      ]
    });
    return;
  }
  if (method === "resources/templates/list") {
    if (isRequest) result(id, { resourceTemplates: [] });
    return;
  }
  if (method === "resources/read") {
    if (!isRequest) return;
    const uri = params && params.uri;
    const kind = uri === URI_VEGA ? "vega" : uri === URI_MERMAID ? "mermaid" : uri === URI_BARS ? "bars" : null;
    if (!kind) return rpcError(id, -32002, `Unbekannte Ressource: ${String(uri)}`);
    if (!HTML[kind]) return rpcError(id, -32603, "View-HTML wurde nicht gebaut (siehe stderr).");
    return result(id, { contents: [{ uri, mimeType: MIME, text: HTML[kind] }] });
  }

  if (isRequest) rpcError(id, -32601, `Methode nicht gefunden: ${String(method)}`);
}

const rl = readline.createInterface({ input: process.stdin, terminal: false });
rl.on("line", (line) => {
  const trimmed = line.replace(/\r$/, "").trim();
  if (!trimmed) return;
  let msg;
  try {
    msg = JSON.parse(trimmed);
  } catch {
    process.stderr.write("inline-charts: unparsbare Zeile verworfen\n");
    return;
  }
  try {
    handleMessage(msg);
  } catch (err) {
    process.stderr.write(`inline-charts: Fehler bei ${msg && msg.method}: ${err.message}\n`);
    if (msg && msg.id !== undefined && msg.id !== null) rpcError(msg.id, -32603, String(err && err.message ? err.message : err));
  }
});
process.stderr.write("inline-charts: Server bereit\n");
