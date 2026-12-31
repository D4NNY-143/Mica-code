/* Inline-Charts View — laeuft in der MCP-App-Sandbox (alles inline, kein Netz). */
(function () {
  "use strict";

  var KIND = document.body.getAttribute("data-chart-kind") || "vega";
  var statusEl = document.getElementById("status");
  var chartEl = document.getElementById("chart");
  var hintEl = document.getElementById("hint");
  var app = null;
  var lastArgs = null;

  function showStatus(msg, isError) {
    statusEl.textContent = msg;
    statusEl.className = isError ? "error" : "";
    statusEl.style.display = "block";
  }
  function clearStatus() { statusEl.style.display = "none"; }

  function hostTheme() {
    try {
      var ctx = app && app.getHostContext ? app.getHostContext() : null;
      return ctx && ctx.theme === "dark" ? "dark" : "light";
    } catch (e) { return "light"; }
  }
  function applyTheme() {
    document.body.setAttribute("data-theme", hostTheme());
  }

  /* ---------- Design-Vorgaben (design-vorgaben.md, Abschnitt 4) ---------- */
  var PALETTE = {
    light: { series: ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"],
             surface: "#ffffff", ink: "#191919", muted: "#666666", hair: "#e6e6e6" },
    dark: { series: ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"],
            surface: "#191919", ink: "#efefef", muted: "#9c9c9c", hair: "#333333" }
  };
  var DE = { decimal: ",", thousands: ".", grouping: [3], currency: ["", "\u00a0€"] };
  var DE_TIME = {
    dateTime: "%A, %e. %B %Y, %X", date: "%d.%m.%Y", time: "%H:%M:%S", periods: ["AM", "PM"],
    days: ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
    shortDays: ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
    months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    shortMonths: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"]
  };

  function markType(s) { return typeof s.mark === "string" ? s.mark : s.mark && s.mark.type; }

  /* Jede Einzel-Ansicht (auch in layer/concat/facet) anpassen. */
  function styleUnits(s) {
    ["layer", "hconcat", "vconcat", "concat"].forEach(function (k) { if (s[k]) s[k].forEach(styleUnits); });
    if (s.spec) styleUnits(s.spec);
    if (!s.mark) return;
    var m = typeof s.mark === "string" ? { type: s.mark } : s.mark;
    var e = s.encoding || {};
    if (m.tooltip === undefined && !e.tooltip) m.tooltip = true;
    if (m.type === "bar") {
      if (!e.xOffset && !e.yOffset) m.size = Math.min(typeof m.size === "number" ? m.size : 24, 24);
      if (m.cornerRadiusEnd === undefined) m.cornerRadiusEnd = 4;
    }
    s.mark = m;
  }

  /* Einfaches Liniendiagramm: Crosshair, gemeinsamer Tooltip, Endlabels bei 2–4 Serien. */
  function addCrosshair(s) {
    var e = s.encoding || {}, x = e.x, y = e.y, c = e.color;
    if (s.layer || markType(s) !== "line" || !x || !y || !x.field || !y.field || x.aggregate || y.aggregate || s.transform) return s;
    var data = (s.data && s.data.values) || [];
    var series = c && c.field ? data.map(function (d) { return d[c.field]; }).filter(function (v, i, a) { return a.indexOf(v) === i; }) : [];
    var line = { mark: s.mark, encoding: e };
    if (s.params) line.params = s.params;
    var hover = { name: "hover", select: { type: "point", fields: [x.field], nearest: true, on: "pointerover", clear: "pointerout" } };
    var show = { condition: { param: "hover", empty: false, value: 1 }, value: 0 };
    var tip = [{ field: x.field, type: x.type, title: x.title || x.field }];
    var rule = { mark: { type: "rule", strokeWidth: 1 }, params: [hover], encoding: { x: x, opacity: show, tooltip: tip } };
    if (series.length) {
      rule.transform = [{ pivot: c.field, value: y.field, groupby: [x.field] }];
      series.forEach(function (name) { tip.push({ field: String(name), type: "quantitative" }); });
    } else tip.push({ field: y.field, type: "quantitative", title: y.title || y.field });
    var points = { mark: { type: "point", filled: true, size: 64 }, encoding: { x: x, y: y, opacity: show } };
    if (c) points.encoding.color = c;
    var layers = [line, rule, points];
    if (series.length >= 2 && series.length <= 4) {
      layers.push({
        transform: [{ window: [{ op: "row_number", as: "_r" }], groupby: [c.field], sort: [{ field: x.field, order: "descending" }] },
                    { filter: "datum._r === 1" }],
        mark: { type: "text", align: "left", dx: 6 },
        encoding: { x: x, y: y, text: { field: c.field } }
      });
    }
    var out = Object.assign({}, s, { layer: layers });
    /* Legende oben, damit sie die Endlabels nicht verdeckt. */
    if (c && !c.legend && c.legend !== null) line.encoding = Object.assign({}, e, { color: Object.assign({ legend: { orient: "top" } }, c) });
    delete out.mark; delete out.encoding; delete out.params;
    return out;
  }

  /* Einfaches Balkendiagramm mit wenigen Werten: Wert an der Spitze. */
  function addBarLabels(s) {
    var e = s.encoding || {}, x = e.x, y = e.y;
    var n = ((s.data && s.data.values) || []).length;
    if (s.layer || markType(s) !== "bar" || !x || !y || !n || n > 8 || e.color || e.xOffset || e.yOffset || s.transform || s.params) return s;
    var h = x.type === "quantitative", q = h ? x : y;
    if (q.type !== "quantitative" || !q.field || q.aggregate) return s;
    var label = { type: "text", align: h ? "left" : "center", baseline: h ? "middle" : "bottom" };
    if (h) label.dx = 6; else label.dy = -4;
    var out = Object.assign({}, s, { layer: [
      { mark: s.mark, encoding: e },
      { mark: label, encoding: { x: x, y: y, text: { field: q.field, type: "quantitative", format: ",.2~f" } } }
    ] });
    delete out.mark; delete out.encoding;
    return out;
  }

  function applyDesign(spec, theme) {
    var p = PALETTE[theme];
    var composed = spec.facet || spec.repeat || spec.hconcat || spec.vconcat || spec.concat ||
      (spec.encoding && (spec.encoding.row || spec.encoding.column || spec.encoding.facet));
    styleUnits(spec);
    spec = addBarLabels(addCrosshair(spec));
    if (!composed) {
      if (spec.width === undefined) spec.width = "container";
      if (spec.autosize === undefined) spec.autosize = { type: "fit-x", contains: "padding" };
    }
    var user = spec.config || {};
    spec.config = Object.assign({
      background: "transparent",
      font: "system-ui, -apple-system, Segoe UI, sans-serif",
      padding: { left: 5, top: 5, right: 48, bottom: 5 },
      title: { anchor: "start", color: p.ink, fontSize: 16 },
      axis: { gridColor: p.hair, gridWidth: 1, domainColor: p.muted, tickColor: p.muted, labelColor: p.muted, titleColor: p.muted },
      axisX: { labelAngle: 0, labelOverlap: true },
      legend: { labelColor: p.ink, titleColor: p.muted },
      view: { stroke: null },
      range: { category: p.series, ramp: { scheme: "blues" }, heatmap: { scheme: "blues" } },
      mark: { color: p.series[0] },
      bar: { color: p.series[0] },
      line: { strokeWidth: 2, strokeCap: "round", strokeJoin: "round" },
      point: { size: 64, filled: true },
      area: { opacity: 0.1, line: true },
      rule: { color: p.muted },
      text: { color: p.ink }
    }, user);
    return spec;
  }

  /* Tabellenansicht zu jedem Datenchart. */
  function collectRows(s, out) {
    if (s.data && Array.isArray(s.data.values)) out.push(s.data.values);
    if (s.datasets) Object.keys(s.datasets).forEach(function (k) { out.push(s.datasets[k]); });
    ["layer", "hconcat", "vconcat", "concat"].forEach(function (k) { if (s[k]) s[k].forEach(function (c) { collectRows(c, out); }); });
    if (s.spec) collectRows(s.spec, out);
    return out;
  }
  function fieldTitles(s, out) {
    var e = s.encoding || {};
    Object.keys(e).forEach(function (k) { var c = e[k]; if (c && c.field && c.title) out[c.field] = c.title; });
    ["layer", "hconcat", "vconcat", "concat"].forEach(function (k) { if (s[k]) s[k].forEach(function (c) { fieldTitles(c, out); }); });
    if (s.spec) fieldTitles(s.spec, out);
    return out;
  }
  function addTable(spec) {
    var titles = fieldTitles(spec, {});
    collectRows(spec, []).forEach(function (rows) {
      if (!rows.length) return;
      var objects = rows.map(function (r) { return r && typeof r === "object" ? r : { Wert: r }; });
      var keys = [];
      objects.forEach(function (r) { Object.keys(r).forEach(function (k) { if (keys.indexOf(k) < 0) keys.push(k); }); });
      var details = document.createElement("details");
      details.className = "data-table";
      var summary = document.createElement("summary");
      summary.textContent = "Werte als Tabelle";
      details.appendChild(summary);
      var table = document.createElement("table");
      function addRow(cells, tag) {
        var tr = document.createElement("tr");
        cells.forEach(function (v) {
          var td = document.createElement(tag);
          td.textContent = typeof v === "number" ? v.toLocaleString("de-DE") : v == null ? "" : String(v);
          tr.appendChild(td);
        });
        table.appendChild(tr);
      }
      addRow(keys.map(function (k) { return titles[k] || k; }), "th");
      objects.forEach(function (r) { addRow(keys.map(function (k) { return r[k]; }), "td"); });
      details.appendChild(table);
      chartEl.appendChild(details);
    });
  }

  /* ---------- Vega-Lite ---------- */
  function renderVega(args) {
    var spec = args.spec;
    if (typeof spec === "string") {
      try { spec = JSON.parse(spec); }
      catch (e) { showStatus("spec ist kein gueltiges JSON: " + e.message, true); return; }
    }
    if (!spec || typeof spec !== "object") { showStatus("spec fehlt oder ist kein Objekt.", true); return; }
    spec = JSON.parse(JSON.stringify(spec));
    if (args.title && !spec.title) spec.title = args.title;
    if (spec.data && spec.data.url) {
      showStatus("data.url ist in der Sandbox nicht erlaubt — bitte data.values verwenden.", true);
      return;
    }
    var source = JSON.parse(JSON.stringify(spec));
    spec = applyDesign(spec, hostTheme());
    showStatus("Rendere Chart …");
    chartEl.innerHTML = "";
    var holder = document.createElement("div");
    chartEl.appendChild(holder);
    window.vegaEmbed(holder, spec, { actions: false, renderer: "svg", formatLocale: DE, timeFormatLocale: DE_TIME })
      .then(function () { addTable(source); clearStatus(); })
      .catch(function (err) {
        showStatus("Vega-Fehler: " + (err && err.message ? err.message : String(err)), true);
      });
  }

  /* ---------- Mermaid ---------- */
  function mermaidTheme(p, dark) {
    return {
      darkMode: dark, background: p.surface, primaryColor: p.surface, primaryTextColor: p.ink,
      primaryBorderColor: p.muted, lineColor: p.muted, textColor: p.ink, secondaryColor: p.surface,
      tertiaryColor: p.surface, edgeLabelBackground: p.surface, dropShadow: "none",
      xyChart: { plotColorPalette: p.series.join(",") }
    };
  }

  function renderMermaid(args) {
    var code = args.code;
    if (typeof code !== "string" || !code.trim()) { showStatus("code fehlt oder ist leer.", true); return; }
    showStatus("Rendere Diagramm …");
    chartEl.innerHTML = "";
    hintEl.style.display = "none";
    var mermaid = window.mermaid;
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      theme: "base",
      themeVariables: mermaidTheme(PALETTE[hostTheme()], hostTheme() === "dark"),
      fontFamily: "system-ui, -apple-system, Segoe UI, sans-serif"
    });
    var id = "mmd-" + Date.now();
    mermaid.render(id, code).then(function (result) {
      chartEl.innerHTML = result.svg;
      if (args.title) {
        var heading = document.createElement("h2");
        heading.className = "chart-title";
        heading.textContent = args.title;
        chartEl.insertBefore(heading, chartEl.firstChild);
      }
      if (typeof result.bindFunctions === "function") {
        try { result.bindFunctions(chartEl); } catch (e) {}
      }
      enablePanZoom();
      hintEl.style.display = "block";
      clearStatus();
    }).catch(function (err) {
      var broken = document.getElementById(id) || document.getElementById("d" + id);
      if (broken && broken.parentNode) broken.parentNode.removeChild(broken);
      showStatus("Mermaid-Fehler: " + (err && err.message ? err.message : String(err)), true);
    });
  }

  /* Mausrad-Zoom, Ziehen zum Verschieben, Doppelklick zum Zuruecksetzen. */
  function enablePanZoom() {
    var svg = chartEl.querySelector("svg");
    if (!svg) return;
    var scale = 1, tx = 0, ty = 0, dragging = false, sx = 0, sy = 0;
    svg.style.transformOrigin = "0 0";
    svg.style.cursor = "grab";
    svg.style.maxWidth = "none";
    function apply() {
      svg.style.transform = "translate(" + tx + "px," + ty + "px) scale(" + scale + ")";
    }
    chartEl.onwheel = function (e) {
      e.preventDefault();
      scale = Math.min(8, Math.max(0.2, scale * (e.deltaY < 0 ? 1.12 : 0.89)));
      apply();
    };
    chartEl.onmousedown = function (e) {
      dragging = true;
      sx = e.clientX - tx;
      sy = e.clientY - ty;
      svg.style.cursor = "grabbing";
      e.preventDefault();
    };
    window.onmousemove = function (e) {
      if (!dragging) return;
      tx = e.clientX - sx;
      ty = e.clientY - sy;
      apply();
    };
    window.onmouseup = function () {
      dragging = false;
      if (svg) svg.style.cursor = "grab";
    };
    chartEl.ondblclick = function () { scale = 1; tx = 0; ty = 0; apply(); };
  }

  /* ---------- Eingang ---------- */
  function handleInput(params) {
    var args = (params && params.arguments) || {};
    lastArgs = args;
    if (KIND === "mermaid") renderMermaid(args);
    else renderVega(args);
  }

  function boot() {
    try {
      app = new window.McpApps.App({ name: "inline-charts-view", version: "1.0.0" }, {});
      app.ontoolinput = handleInput;
      app.onhostcontextchanged = function () {
        var theme = hostTheme();
        if (document.body.getAttribute("data-theme") !== theme) {
          applyTheme();
          if (lastArgs) handleInput({ arguments: lastArgs });
        }
      };
      app.connect().then(function () {
        applyTheme();
        if (lastArgs) handleInput({ arguments: lastArgs });
        showStatus("Verbunden — warte auf Chart-Daten …");
      }).catch(function (err) {
        showStatus("Host-Verbindung fehlgeschlagen: " + (err && err.message ? err.message : String(err)), true);
      });
    } catch (err) {
      showStatus("App-Initialisierung fehlgeschlagen: " + (err && err.message ? err.message : String(err)), true);
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})();
