---
name: chart-design
description: Visual design guidance for charts and diagrams in the chat. Use when deciding colours, typography, labels, layout or interactivity for a Mermaid diagram or a Vega/Vega-Lite chart, so the result reads as a deliberate choice for this subject instead of a templated default.
license: Adapted from the "frontend-design" skill; terms in that skill's LICENSE.txt.
---

# Chart design

Treat a chart as visual design, not as data plumbing. Design for the subject:
name the subject and its audience first, and derive every choice from that
subject's own world — its materials, instruments, vocabulary. A chart that could
have been produced for any similar request has not been designed.

## Make the templated looks a conscious choice, never a default

Three looks dominate generated design right now:

1. a warm cream background (near `#F4F1EA`) with a high-contrast serif display
   face and a terracotta or warm-clay accent (near `#D97757`);
2. a near-black background with a single bright acid-green or vermilion accent;
3. a broadsheet layout: hairline rules, zero border-radius, dense columns.

Each is legitimate for some subject. None is a decision. If the request pins down
a direction, follow it exactly — the request's own words always win, including
when it asks for one of these. Where an axis is free, do not spend that freedom
on one of these three.

## Decide four things before writing the spec

- **Palette** — 4 to 6 named hex values, and say what each one means. One accent
  carries the point; the rest stay quiet. Colour must encode something true
  (a category, a threshold, a direction), not decorate the chart.
- **Type roles** — a display treatment used with restraint, a body face, and a
  utility face for axis labels, legends and tooltips. Keep type sizes in a clear
  scale and keep axis text readable at the width the reader actually has.
- **Layout** — where the eye lands first, and what the reader compares. Use prose
  and a rough sketch before the spec.
- **Signature** — the one element this chart is remembered by. Spend all
  boldness there and remove one accessory before shipping.

## Structure carries information

Numbered markers (`01`, `02`, `03`) are only right when the content genuinely is
a sequence whose order the reader needs. A legend, a divider, an eyebrow or a
label must encode something true about the data; otherwise delete it. Prefer
direct labelling over a legend when the chart has few series.

## Motion and interaction

Interaction should serve the reading: tooltips that answer the obvious question,
a selection that isolates what the reader compares, a zoom when the data is
denser than the frame. Do not add interaction that has no reader-facing job —
extra motion is one of the clearest signs of generated design. Respect
`prefers-reduced-motion` when animation is unavoidable.

## Write for the reader

Label from the reader's side of the screen: name what they recognise, never the
system's internal vocabulary. Active voice, sentence case, no filler. An axis
title states the quantity and its unit. A failure message says what went wrong
and how to fix it, in the interface's voice. Each element does exactly one job: a
label labels, an example demonstrates.

## Quality floor, without announcing it

Legible at the real display width, readable in both light and dark themes,
keyboard-reachable controls, no reliance on colour alone to carry meaning. Never
state these as achievements; just meet them.
