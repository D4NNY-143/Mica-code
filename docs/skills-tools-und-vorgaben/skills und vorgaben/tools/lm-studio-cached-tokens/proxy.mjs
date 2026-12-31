/**
 * lmstudio-cached-tokens
 *
 * Transparenter Proxy vor LM Studio. Ergänzt in jeder Chat-Antwort
 *   usage.prompt_tokens_details.cached_tokens
 * weil LM Studio den wiederverwendeten Prompt-Prefix zwar nutzt
 * (llama.cpp wählt den Slot per LCP-Ähnlichkeit), ihn aber nicht ausweist.
 *
 * Grundlage: llama.cpp hält pro Slot den zuletzt verarbeiteten Prompt und
 * setzt beim nächsten Request an der längsten gemeinsamen Zeichenfolge an.
 * Der Proxy führt denselben Vergleich über die letzten Prompts je Modell.
 *
 * Nur für LM Studio: der Proxy spricht ausschließlich mit dem lokalen
 * LM-Studio-Server und schreibt nur dessen Antworten um.
 */

import http from 'node:http';
import { StringDecoder } from 'node:string_decoder';

const PORT = Number(process.env.LMSTUDIO_PROXY_PORT || 1235);
const UP_HOST = process.env.LMSTUDIO_UPSTREAM_HOST || '127.0.0.1';
const UP_PORT = Number(process.env.LMSTUDIO_UPSTREAM_PORT || 1234);
const MAX_ENTRIES = Number(process.env.LMSTUDIO_HISTORY || 24);
const DEBUG = process.env.LMSTUDIO_PROXY_DEBUG === '1';

/** model -> [{ text, chars, tokens }] */
const history = new Map();
const stats = { requests: 0, patched: 0, cachedTokens: 0, promptTokens: 0 };

function entriesFor(model) {
  if (!history.has(model)) history.set(model, []);
  return history.get(model);
}

function log(msg) {
  console.log(new Date().toISOString().slice(11, 19), msg);
}

/**
 * Kanonische Textform des Prompts in Chat-Template-Reihenfolge:
 * Werkzeugdefinitionen zuerst, dann die Nachrichten.
 */
function buildPrompt(body) {
  const parts = [];
  if (Array.isArray(body.tools) && body.tools.length > 0) {
    parts.push('TOOLS:' + JSON.stringify(body.tools));
  }
  if (typeof body.system === 'string' && body.system) {
    parts.push('SYSTEM:' + body.system);
  }
  for (const m of body.messages || []) {
    if (!m || typeof m !== 'object') continue;
    let s = 'MSG:' + (m.role || '') + ':';
    const c = m.content;
    if (typeof c === 'string') {
      s += c;
    } else if (Array.isArray(c)) {
      s += c.map((p) => (p && typeof p.text === 'string' ? p.text : JSON.stringify(p))).join('\n');
    } else if (c != null) {
      s += JSON.stringify(c);
    }
    if (m.tool_calls) s += '\nCALLS:' + JSON.stringify(m.tool_calls);
    if (m.tool_call_id) s += '\nCALLID:' + m.tool_call_id;
    if (m.name) s += '\nNAME:' + m.name;
    parts.push(s);
  }
  return parts.join('\n');
}

function lcpLength(a, b) {
  const n = Math.min(a.length, b.length);
  let i = 0;
  while (i < n && a.charCodeAt(i) === b.charCodeAt(i)) i++;
  return i;
}

/** Längster gemeinsamer Prefix mit einem bereits gesehenen Prompt. */
function bestMatch(prompt, model) {
  let best = null;
  let bestLen = 0;
  for (const e of entriesFor(model)) {
    const l = lcpLength(prompt, e.text);
    if (l > bestLen) {
      bestLen = l;
      best = e;
    }
  }
  return { best, bestLen };
}

/**
 * Geschätzte Cache-Tokens. Zwei Fälle:
 *  - neuer Prompt enthält einen alten vollständig -> exakt dessen Tokenzahl
 *  - nur Prefix gemeinsam -> über die Token-Dichte des alten Prompts umrechnen
 * Immer begrenzt auf prompt_tokens - 1, weil llama.cpp mindestens ein Token neu rechnet.
 */
function estimateCached(prompt, model, promptTokens) {
  if (!promptTokens || prompt.length === 0) return 0;
  const { best, bestLen } = bestMatch(prompt, model);
  if (!best || bestLen === 0) return 0;

  let est;
  if (prompt.startsWith(best.text)) {
    est = best.tokens;
  } else {
    est = Math.round(bestLen * (best.tokens / best.chars));
  }
  est = Math.max(0, Math.min(est, promptTokens - 1));
  return est;
}

function remember(prompt, model, promptTokens) {
  if (!prompt || !promptTokens) return;
  const list = entriesFor(model);
  const existing = list.find((e) => e.text === prompt);
  if (existing) {
    existing.tokens = promptTokens;
    return;
  }
  list.push({ text: prompt, chars: prompt.length, tokens: promptTokens });
  while (list.length > MAX_ENTRIES) list.shift();
}

function patchUsage(usage, prompt, model, done) {
  if (!usage || typeof usage !== 'object' || !usage.prompt_tokens) return usage;
  const cached = estimateCached(prompt, model, usage.prompt_tokens);
  usage.prompt_tokens_details = Object.assign({}, usage.prompt_tokens_details, {
    cached_tokens: cached,
  });

  stats.patched += 1;
  stats.cachedTokens += cached;
  stats.promptTokens += usage.prompt_tokens;
  remember(prompt, model, usage.prompt_tokens);
  if (done) done();

  if (DEBUG) {
    log(`patch ${model} prompt=${usage.prompt_tokens} cached=${cached}`);
  }
  return usage;
}

/* ---------------------------------------------------------------- SSE */

function sseTransformer(out, state) {
  const decoder = new StringDecoder('utf8');
  let buf = '';

  const patchLine = (line) => {
    if (!line.startsWith('data:')) return line;
    const payload = line.slice(5).trimStart();
    if (!payload || payload === '[DONE]') return line;
    let obj;
    try {
      obj = JSON.parse(payload);
    } catch {
      return line;
    }
    if (obj && obj.usage) {
      patchUsage(obj.usage, state.prompt, state.model);
      return 'data: ' + JSON.stringify(obj);
    }
    return line;
  };

  return {
    push(chunk) {
      buf += decoder.write(chunk);
      let idx;
      while ((idx = buf.indexOf('\n')) !== -1) {
        const line = buf.slice(0, idx).replace(/\r$/, '');
        buf = buf.slice(idx + 1);
        out.write(patchLine(line) + '\n');
      }
    },
    end() {
      buf += decoder.write(Buffer.alloc(0)) + decoder.end();
      if (buf.length > 0) out.write(patchLine(buf));
    },
  };
}

/* ------------------------------------------------------------- Proxy */

const server = http.createServer((req, res) => {
  if (req.method === 'POST' && req.url === '/__cache-reset') {
    history.clear();
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ ok: true, cleared: true }));
    return;
  }

  if (req.method === 'GET' && req.url === '/__cache-stats') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(
      JSON.stringify(
        {
          upstream: `http://${UP_HOST}:${UP_PORT}`,
          stats,
          models: Object.fromEntries(
            [...history.entries()].map(([k, v]) => [
              k,
              v.map((e) => ({ chars: e.chars, tokens: e.tokens })),
            ]),
          ),
        },
        null,
        2,
      ),
    );
    return;
  }

  const isChat =
    req.method === 'POST' &&
    typeof req.url === 'string' &&
    req.url.includes('chat/completions');

  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', () => {
    const rawBody = Buffer.concat(chunks);
    const state = { prompt: '', model: '' };
    let canPatch = isChat;

    if (isChat && req.headers['content-encoding'] && req.headers['content-encoding'] !== 'identity') {
      log(`kodierter Request (${req.headers['content-encoding']}) - wird unveraendert durchgereicht`);
      canPatch = false;
    }

    if (canPatch) {
      try {
        const parsed = JSON.parse(rawBody.toString('utf8'));
        state.model = parsed.model || 'unknown';
        state.prompt = buildPrompt(parsed);
        stats.requests += 1;
      } catch (err) {
        log(`Request nicht lesbar (${err.message}) - unveraendert durchgereicht`);
        canPatch = false;
      }
    }

    const headers = { ...req.headers };
    headers.host = `${UP_HOST}:${UP_PORT}`;
    delete headers['content-length'];
    delete headers['accept-encoding'];

    const upReq = http.request(
      { host: UP_HOST, port: UP_PORT, method: req.method, path: req.url, headers },
      (upRes) => {
        const ctype = String(upRes.headers['content-type'] || '');
        const isSSE = ctype.includes('text/event-stream');

        const outHeaders = { ...upRes.headers };
        delete outHeaders['content-length'];
        delete outHeaders['transfer-encoding'];

        res.writeHead(upRes.statusCode || 502, outHeaders);

        if (!canPatch) {
          upRes.pipe(res);
          return;
        }

        if (isSSE) {
          const t = sseTransformer(res, state);
          upRes.on('data', (c) => t.push(c));
          upRes.on('end', () => {
            t.end();
            res.end();
          });
          upRes.on('error', () => res.end());
          return;
        }

        const bufs = [];
        upRes.on('data', (c) => bufs.push(c));
        upRes.on('end', () => {
          const text = Buffer.concat(bufs).toString('utf8');
          let outText = text;
          try {
            const obj = JSON.parse(text);
            if (obj && obj.usage) patchUsage(obj.usage, state.prompt, state.model);
            outText = JSON.stringify(obj);
          } catch {
            /* unverändert durchreichen */
          }
          res.end(outText);
        });
        upRes.on('error', () => res.end());
      },
    );

    upReq.on('error', (err) => {
      log(`upstream nicht erreichbar: ${err.message}`);
      if (!res.headersSent) res.writeHead(502, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          error: {
            message: `lmstudio-cached-tokens: LM Studio unter ${UP_HOST}:${UP_PORT} nicht erreichbar (${err.message})`,
            type: 'upstream_unavailable',
          },
        }),
      );
    });

    upReq.end(rawBody);
  });
});

server.listen(PORT, '127.0.0.1', () => {
  log(`lmstudio-cached-tokens auf http://127.0.0.1:${PORT} -> http://${UP_HOST}:${UP_PORT}`);
  log(`Statistik: http://127.0.0.1:${PORT}/__cache-stats`);
});
