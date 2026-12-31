#!/usr/bin/env python3
"""Chart-Envelope {"tool": "chart_*", "arguments": {...}} als HTML und PNG ausgeben.

Nutzt die Views des Plugins inline-charts. PNG braucht Chrome, Edge oder Chromium
(sonst CHROME_PATH setzen); Zuschnitt und Zentrierung brauchen Pillow.
"""
import argparse, json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

KINDS = {"chart_bars": "bars", "chart_vega": "vega", "chart_mermaid": "mermaid"}


def plugin_dir(explicit):
    candidates = [explicit, os.environ.get("INLINE_CHARTS_DIR"),
                  Path.home() / ".vibe/plugins/inline-charts",
                  Path(__file__).resolve().parents[3] / "plugins/inline-charts"]
    for c in candidates:
        if c and (Path(c) / "server.mjs").is_file():
            return Path(c)
    sys.exit("Plugin inline-charts nicht gefunden: --plugin oder INLINE_CHARTS_DIR setzen.")


def browser():
    names = ["chrome", "google-chrome", "chromium", "chromium-browser", "msedge"]
    found = [os.environ.get("CHROME_PATH")] + [shutil.which(n) for n in names]
    for root in ("PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"):
        if os.environ.get(root):
            found += [Path(os.environ[root]) / "Google/Chrome/Application/chrome.exe",
                      Path(os.environ[root]) / "Microsoft/Edge/Application/msedge.exe"]
    found.append("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    return next((str(f) for f in found if f and Path(f).is_file()), None)


def build_html(plugin, tool, args):
    request = {"jsonrpc": "2.0", "id": 1, "method": "resources/read",
               "params": {"uri": "ui://inline-charts/" + KINDS[tool]}}
    run = subprocess.run(["node", str(plugin / "server.mjs")], input=json.dumps(request) + "\n",
                         capture_output=True, text=True, encoding="utf-8", timeout=60)
    html = json.loads(run.stdout)["result"]["contents"][0]["text"]
    data = json.dumps(args).replace("<", "\\u003c")
    # Ersetzt den MCP-Host: liefert die Argumente direkt an die View.
    stub = ("<style>html,body{background:#fff}.png #hint,.png .vc-toggle,.png .data-table{display:none!important}</style>"
            "<script>if(location.hash==='#png')document.documentElement.className='png';"
            "window.McpApps={App:function(){var s=this;"
            "this.getHostContext=function(){return{theme:'light'}};this.connect=function(){"
            "setTimeout(function(){s.ontoolinput({arguments:%s})},50);return Promise.resolve()}}}</script>") % data
    cut = html.rfind("<script>")  # vor dem App-Script
    return html[:cut] + stub + html[cut:]


def check(plugin, tool, args):
    """Dieselben Pruefungen wie beim Tool-Aufruf (Design-Vorgaben)."""
    request = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}
    run = subprocess.run(["node", str(plugin / "server.mjs")], input=json.dumps(request) + "\n",
                         capture_output=True, text=True, encoding="utf-8", timeout=60)
    result = json.loads(run.stdout)["result"]
    if result.get("isError"):
        sys.exit("Fehler: " + result["content"][0]["text"])


def center(png, margin=24):
    try:
        from PIL import Image, ImageChops
    except ImportError:
        print("Hinweis: Pillow fehlt, PNG bleibt unzugeschnitten.")
        return
    image = Image.open(png).convert("RGB")
    box = ImageChops.difference(image, Image.new("RGB", image.size, "white")).getbbox()
    if not box:
        sys.exit("Fehler: Das Chart ist leer.")
    part = image.crop(box)
    canvas = Image.new("RGB", (image.width, part.height + 2 * margin), "white")
    canvas.paste(part, ((canvas.width - part.width) // 2, margin))
    canvas.save(png)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("envelope", type=Path)
    p.add_argument("--out", type=Path, help="Zielpfad ohne Endung")
    p.add_argument("--plugin")
    p.add_argument("--width", type=int, default=1000)
    p.add_argument("--height", type=int, default=900)
    p.add_argument("--html-only", action="store_true")
    a = p.parse_args()
    env = json.loads(a.envelope.read_text(encoding="utf-8-sig"))
    if env.get("tool") not in KINDS:
        sys.exit("tool muss chart_bars, chart_vega oder chart_mermaid sein.")
    out = (a.out or a.envelope.with_suffix("")).resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    html = Path(f"{out}.html")
    plugin = plugin_dir(a.plugin)
    check(plugin, env["tool"], env["arguments"])
    html.write_text(build_html(plugin, env["tool"], env["arguments"]), encoding="utf-8")
    print("HTML:", html)
    if a.html_only:
        return
    exe = browser()
    if not exe:
        sys.exit("Kein Chrome/Edge/Chromium gefunden: nur HTML erzeugt, kein PNG.")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        base = [exe, "--headless", "--disable-gpu", "--hide-scrollbars", f"--user-data-dir={profile}",
                f"--window-size={a.width},{a.height}", "--virtual-time-budget=8000"]
        if hasattr(os, "geteuid") and os.geteuid() == 0:
            base.append("--no-sandbox")
        dom = subprocess.run(base + ["--dump-dom", html.as_uri()], capture_output=True,
                             text=True, encoding="utf-8", errors="replace", timeout=90).stdout
        if 'id="status" class="error"' in dom:
            sys.exit("Renderfehler im Chart, siehe HTML-Datei. Kein PNG erzeugt.")
        png = Path(f"{out}.png")
        png.unlink(missing_ok=True)
        subprocess.run(base + [f"--screenshot={png}", html.as_uri() + "#png"], capture_output=True, timeout=90)
    if not png.is_file():
        sys.exit("Fehler: Der Browser hat kein PNG erzeugt.")
    center(png)
    print("PNG:", png)


if __name__ == "__main__":
    main()
