// Misst, welche Diagramm-Schlüsselwörter das gepinnte Mermaid wirklich erkennt.
//
// Aufruf:  npm run mermaid:types
//
// Verfahren: Mermaid meldet für einen unbekannten Typ "No diagram type detected matching given
// configuration". Jedes andere Ergebnis — ein erfolgreicher Parse oder ein Syntaxfehler im Rumpf —
// beweist, dass der Typ existiert. Die Liste in `references/mermaid-typen.md` des Skills stammt aus
// diesem Lauf; nach einem Mermaid-Update einfach neu erzeugen.
import { readdir } from "node:fs/promises"

const mermaid = (await import("mermaid")).default

const CANDIDATES = [
  // Kern-Typen
  "flowchart", "graph", "sequenceDiagram", "classDiagram", "classDiagram-v2", "stateDiagram",
  "stateDiagram-v2", "erDiagram", "journey", "gantt", "pie", "quadrantChart", "requirementDiagram",
  "gitGraph", "info",
  // C4
  "C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment",
  // weitere stabile Typen
  "mindmap", "timeline", "zenuml",
  // Beta-Typen der 12er-Reihe
  "sankey-beta", "xychart-beta", "block-beta", "packet-beta", "kanban", "architecture-beta",
  "radar-beta", "treemap-beta", "venn-beta", "wardley-beta", "cynefin-beta",
  // Kandidaten aus den internen Modulordnern
  "ishikawa", "eventmodeling", "treeView", "usecase", "swimlanes", "agentflow", "railroad",
  "railroad-ebnf", "railroad-abnf", "railroad-peg",
]

const recognized = []
const unknown = []

for (const keyword of CANDIDATES) {
  // Ein Rumpf, der den Typ erkennt, aber nicht zwingend gültig ist: genau das reicht als Test.
  const source = `${keyword}\n  a\n`
  try {
    await mermaid.parse(source)
    recognized.push(keyword)
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    if (/no diagram type detected/i.test(message)) unknown.push(keyword)
    else recognized.push(keyword)
  }
}

// Gegenprobe aus den mitgelieferten Modulordnern, damit die Liste vollständig bleibt.
const folders = await readdir("node_modules/mermaid/dist/diagrams", { withFileTypes: true })
console.log("Anerkannt (%d):\n  %s\n", recognized.length, recognized.join(", "))
console.log("Nicht anerkannt (%d):\n  %s\n", unknown.length, unknown.join(", ") || "—")
console.log("Mermaid-Module im Paket (%d):\n  %s", folders.length, folders.map((entry) => entry.name).sort().join(", "))
