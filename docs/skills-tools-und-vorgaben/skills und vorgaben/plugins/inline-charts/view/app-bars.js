/* Inline-Charts View: Balkenchart mit Detail-Panel.
   Interaktionsmodell: Hover/Fokus = Vorschau im Detail-Panel (andere Balken dimmen),
   Klick = Auswahl fixieren, Werte-Tabelle ein-/ausblendbar. Alles inline, kein Netz. */
(function () {
  "use strict";

  var statusEl = document.getElementById("status");
  var chartEl = document.getElementById("chart");
  var hintEl = document.getElementById("hint");
  var app = null;
  var state = null; /* { args, pinned, preview } */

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

  function fmt(n) {
    return n.toLocaleString("de-DE", { maximumFractionDigits: 2 });
  }

  /* Runde Achsenschritte: 1, 2, 2,5 oder 5 mal Zehnerpotenz. */
  function niceStep(max) {
    if (!(max > 0)) return 1;
    var raw = max / 4, mag = Math.pow(10, Math.floor(Math.log10(raw)));
    return [1, 2, 2.5, 5, 10].filter(function (f) { return f * mag >= raw; })[0] * mag;
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  /* ---------- Aufbau (bei jedem Tool-Input neu) ---------- */
  function build(args) {
    chartEl.innerHTML = "";
    var bars = args.bars || [];
    var max = 0;
    bars.forEach(function (b) { if (b.value > max) max = b.value; });
    var step = niceStep(max);
    var axisMax = max > 0 ? Math.ceil(max / step - 1e-9) * step : 1;
    var anyFocus = bars.some(function (b) { return b.focus; });
    var total = typeof args.total === "number" ? args.total : null;
    var unit = typeof args.unit === "string" ? args.unit : "";

    var wrap = el("div", "vc");

    /* Kopf */
    var header = el("header", "vc-header");
    if (args.subtitle) header.appendChild(el("p", "vc-sub", args.subtitle));
    if (args.title) header.appendChild(el("h2", "vc-title", args.title));
    if (header.childNodes.length) wrap.appendChild(header);

    var grid = el("div", "vc-grid");
    var plot = el("div", "vc-plot");
    var rowsBox = el("div", "vc-rows");
    var rows = [];

    bars.forEach(function (b, i) {
      var w = (b.value / axisMax) * 100;
      var row = el("button", "vc-row");
      row.type = "button";
      row.setAttribute("data-index", String(i));
      if (b.focus || !anyFocus) row.setAttribute("data-focus", "1");
      row.setAttribute("aria-pressed", "false");
      row.appendChild(el("span", "vc-label", b.label));
      var track = el("span", "vc-track");
      track.style.setProperty("--w", w + "%");
      track.setAttribute("aria-hidden", "true");
      track.appendChild(el("span", "vc-fill"));
      track.appendChild(el("span", "vc-value", fmt(b.value)));
      row.appendChild(track);
      rowsBox.appendChild(row);
      rows.push(row);
    });
    plot.appendChild(rowsBox);

    /* Achse mit Viertel-Ticks */
    var axis = el("div", "vc-axis");
    axis.setAttribute("aria-hidden", "true");
    axis.appendChild(el("span"));
    var ticks = el("div", "vc-ticks");
    var count = Math.round(axisMax / step);
    for (var t = 0; t <= count; t++) {
      var frac = t / count;
      var tick = el("span", "vc-tick" + (t === 0 ? " first" : ""), fmt(Number((step * t).toPrecision(12))));
      tick.style.left = (frac * 100) + "%";
      ticks.appendChild(tick);
    }
    axis.appendChild(ticks);
    plot.appendChild(axis);
    grid.appendChild(plot);

    /* Detail-Panel */
    var detail = el("aside", "vc-detail");
    detail.setAttribute("aria-live", "polite");
    var dCat = el("p", "vc-dcat");
    var dNumber = el("p", "vc-dnumber");
    var dUnit = el("p", "vc-dunit");
    var dRule = el("hr", "vc-drule");
    var dLabel = el("p", "vc-dlabel");
    var dText = el("p", "vc-dtext");
    detail.appendChild(dCat);
    detail.appendChild(dNumber);
    detail.appendChild(dUnit);
    detail.appendChild(dRule);
    detail.appendChild(dLabel);
    detail.appendChild(dText);
    grid.appendChild(detail);
    wrap.appendChild(grid);

    /* Tabellen-Umschalter */
    var toggle = el("button", "vc-toggle", "Werte als Tabelle anzeigen");
    toggle.type = "button";
    toggle.setAttribute("aria-expanded", "false");
    var tablePanel = el("div", "vc-tablepanel");
    tablePanel.hidden = true;
    var table = el("table");
    if (args.tableCaption) {
      var cap = el("caption", null, args.tableCaption);
      table.appendChild(cap);
    }
    var thead = el("thead");
    var hr = el("tr");
    hr.appendChild(el("th", null, "Kategorie"));
    hr.appendChild(el("th", "num", unit || "Wert"));
    if (total !== null) hr.appendChild(el("th", "num", "Anteil"));
    thead.appendChild(hr);
    table.appendChild(thead);
    var tbody = el("tbody");
    bars.forEach(function (b) {
      var tr = el("tr");
      tr.appendChild(el("td", null, b.label));
      tr.appendChild(el("td", "num", fmt(b.value)));
      if (total !== null) tr.appendChild(el("td", "num", fmt(Math.round((b.value / total) * 1000) / 10) + " %"));
      tbody.appendChild(tr);
    });
    if (total !== null) {
      var trTotal = el("tr");
      var tdLabel = el("td"); var strong = el("strong", null, "Gesamt"); tdLabel.appendChild(strong);
      trTotal.appendChild(tdLabel);
      var tdNum = el("td", "num"); tdNum.appendChild(el("strong", null, fmt(total))); trTotal.appendChild(tdNum);
      var tdPct = el("td", "num"); tdPct.appendChild(el("strong", null, "100 %")); trTotal.appendChild(tdPct);
      tbody.appendChild(trTotal);
    }
    table.appendChild(tbody);
    tablePanel.appendChild(table);
    wrap.appendChild(toggle);
    wrap.appendChild(tablePanel);

    chartEl.appendChild(wrap);

    /* ---------- Interaktion ---------- */
    function update() {
      var active = state.preview === null ? state.pinned : state.preview;
      var b = bars[active];
      if (!b) return;
      dCat.textContent = b.label;
      dNumber.textContent = fmt(b.value);
      if (total !== null) {
        var share = Math.round((b.value / total) * 1000) / 10;
        dUnit.textContent = fmt(b.value) + " von " + fmt(total) + (unit ? " " + unit : "") +
          ", " + fmt(share) + " %" + (unit ? " aller " + unit : "");
      } else {
        dUnit.textContent = fmt(b.value) + (unit ? " " + unit : "");
      }
      var det = b.detail || {};
      dLabel.textContent = det.label || "";
      dLabel.style.display = det.label ? "" : "none";
      dText.textContent = det.text || "";
      dText.style.display = det.text ? "" : "none";
      dRule.style.display = (det.label || det.text) ? "" : "none";
      rows.forEach(function (row, i) {
        row.classList.toggle("dim", state.preview !== null && i !== active);
        row.setAttribute("aria-pressed", i === state.pinned ? "true" : "false");
      });
    }

    rows.forEach(function (row, i) {
      row.addEventListener("pointerenter", function () { state.preview = i; update(); });
      row.addEventListener("pointerleave", function () {
        if (state.preview === i) { state.preview = null; update(); }
      });
      row.addEventListener("focus", function () { state.preview = i; update(); });
      row.addEventListener("blur", function () {
        if (state.preview === i) { state.preview = null; update(); }
      });
      row.addEventListener("click", function () {
        state.pinned = i;
        state.preview = null;
        update();
      });
    });

    toggle.addEventListener("click", function () {
      var open = toggle.getAttribute("aria-expanded") === "true";
      toggle.setAttribute("aria-expanded", open ? "false" : "true");
      tablePanel.hidden = open;
      toggle.textContent = open ? "Werte als Tabelle anzeigen" : "Werte als Tabelle ausblenden";
    });

    update();
  }

  /* ---------- Eingang ---------- */
  function handleInput(params) {
    var args = (params && params.arguments) || {};
    if (!Array.isArray(args.bars) || args.bars.length === 0) {
      showStatus("bars fehlt oder ist leer.", true);
      return;
    }
    state = { args: args, pinned: 0, preview: null };
    hintEl.textContent = "Hover oder Tab zeigt die Vorschau, Klick fixiert die Auswahl";
    hintEl.style.display = "block";
    build(args);
    clearStatus();
  }

  function boot() {
    try {
      app = new window.McpApps.App({ name: "inline-charts-bars-view", version: "1.0.0" }, {});
      app.ontoolinput = handleInput;
      app.onhostcontextchanged = function () { applyTheme(); };
      app.connect().then(function () {
        applyTheme();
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
