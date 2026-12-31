# Portable Rules, Skills, and System Prompt Package

## Purpose

This package bundles strict, harness-independent rules for agents: general working rules (system prompt), design and office rules, and seven skills with their references and scripts. It is written so it can be imported into OpenCode, DeepSeek Harness, Cline, and comparable systems.

The rules are the strict foundation. The `frontend-design` variant supplements them only; its supplementary hints are incorporated into the skill `skills/frontend-design/SKILL.md` without changing the strict rules.

## Import

- **System prompt or general rule:** Import `AGENTS.md` as system prompt, global instruction, or project file (`AGENTS.md`) or copy it into the Custom Instructions.
- **Rule files:** `harness-vorgaben.md`, `design-vorgaben.md`, `office-vorgaben.md` (referenced relative to this folder or passed along).
- **Skills:** The seven skills are located as `skills/<name>/SKILL.md`. For harnesses with a skill folder, copy the respective skill folder there (e.g. OpenCode: `~/.config/opencode/skills/<name>/SKILL.md`; Cline and DeepSeek Harness: into the configured skills/rules folder). Take the path of this folder into the instruction file.
- **Without functions:** Harnesses without artifact, publish, connector, or MCP functions use the neutral replacement paths named in the rules (local files, path passing, reporting missing tools). No non-existent tools are invented.

## Contents

```text
skills und vorgaben/
├── AGENTS.md                  System prompt / general rule (import entry)
├── README.md                  this index
├── design-vorgaben.md         Design rules for HTML, charts, design systems
├── harness-vorgaben.md        Working method, tools, MCP, skills, trust boundaries
├── office-vorgaben.md         PDF/office rules and visual QA
├── manifest.json              SHA-256 and size manifest (all files except itself)
├── mcp/
│   └── tool-schema-summary.json
├── raw/
│   ├── charts/
│   │   ├── 01-choosing-a-form.md
│   │   ├── 02-anti-patterns.md
│   │   ├── 03-marks-and-anatomy.md
│   │   ├── 04-interaction.md
│   │   └── 05-components.md
│   └── artifacts/
│       ├── thumbnail.md
│       └── artifact-fragments.txt
└── skills/
    ├── manifest.json
    ├── docx/
    ├── draft-design-system/
    ├── frontend-design/
    ├── pdf/
    ├── pdf-reading/
    ├── pptx/
    └── xlsx/
```

## Recommended Reading Order

1. `AGENTS.md` as entry and system prompt.
2. `harness-vorgaben.md` for working method, tools, MCP, skills, and trust boundaries.
3. `design-vorgaben.md` for design minimum requirements.
4. `office-vorgaben.md` for DOCX/PPTX/XLSX/PDF and mandatory rendering check.
5. For details, look in `raw/` and `skills/` first.

## Validity

- The rules are strict rules; the concrete user request takes precedence only if it expressly deviates from them.
- Functions a harness does not offer are not recreated; the named neutral replacement rule applies.
- The skills are authoritative for their tasks and file formats; routing rules are in `harness-vorgaben.md` §4.3.

## Integrity

`manifest.json` contains the SHA-256 hash and byte size for every file except itself. After changes it must be regenerated so it checks the current state of this folder.

## Sources and Limits

- This package is standalone and self-contained; references to external templates are not carried along.
- `raw/artifacts/artifact-fragments.txt` remains a fragment collection with partly truncated numbers; missing size information must not be invented from it.
- A passing validator is no proof of correct rendering or technical correctness.
- External tools and Python/npm packages named by the skills must be available separately in the target harness. Check availability before each run and report missing dependencies; nothing is presented as executed or checked that could not be executed.
