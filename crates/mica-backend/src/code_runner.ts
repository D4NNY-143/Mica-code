import { createInterface } from "node:readline";
import process from "node:process";

const MAX_MESSAGE_BYTES = 12 * 1024 * 1024;
const MAX_DEPTH = 32;
const MAX_ARRAY_ITEMS = 1024;
const MAX_OBJECT_KEYS = 512;
const encoder = new TextEncoder();
const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
const iterator = input[Symbol.asyncIterator]();
const pending = new Map<number, {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}>();
let nextCallId = 1;

function send(message: unknown): void {
  const text = JSON.stringify(message);
  const bytes = encoder.encode(`${text}\n`);
  if (bytes.length > MAX_MESSAGE_BYTES) {
    throw new Error(`protocol message exceeds ${MAX_MESSAGE_BYTES} bytes`);
  }
  let offset = 0;
  while (offset < bytes.length) {
    const written = Deno.stdout.writeSync(bytes.subarray(offset));
    if (written <= 0) throw new Error("could not write protocol message");
    offset += written;
  }
}

function normalize(value: unknown, ancestors = new Set<object>(), depth = 0): unknown {
  if (value === null || typeof value === "string" || typeof value === "boolean") {
    return value;
  }
  if (typeof value === "number") {
    if (!Number.isFinite(value)) throw new Error("non-finite numbers are not lossless JSON");
    return value;
  }
  if (value === undefined || typeof value === "bigint" || typeof value === "function" || typeof value === "symbol") {
    throw new Error(`value of type ${typeof value} is not lossless JSON`);
  }
  if (typeof value !== "object") throw new Error("unsupported protocol value");
  if (depth > MAX_DEPTH) throw new Error("protocol value is too deeply nested");
  if (ancestors.has(value)) throw new Error("cyclic values are not lossless JSON");
  ancestors.add(value);
  try {
    if (value instanceof Error) {
      return { name: value.name, message: value.message };
    }
    if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) {
      return { type: "binary", byteLength: value.byteLength };
    }
    if (Array.isArray(value)) {
      if (value.length > MAX_ARRAY_ITEMS) throw new Error("array has too many items");
      return value.map((item) => normalize(item, ancestors, depth + 1));
    }
    const entries = Object.entries(value);
    if (entries.length > MAX_OBJECT_KEYS) throw new Error("object has too many keys");
    const result: Record<string, unknown> = {};
    for (const [key, item] of entries) {
      Object.defineProperty(result, key, {
        value: normalize(item, ancestors, depth + 1),
        enumerable: true,
        configurable: true,
        writable: true,
      });
    }
    return result;
  } finally {
    ancestors.delete(value);
  }
}

async function callTool(name: string, args: unknown): Promise<unknown> {
  if (!name || name.length > 256) throw new Error("invalid tool name");
  const normalized = normalize(args ?? {});
  if (normalized === null || typeof normalized !== "object" || Array.isArray(normalized)) {
    throw new Error("tool arguments must be a JSON object");
  }
  const id = nextCallId++;
  const result = new Promise<unknown>((resolve, reject) => {
    pending.set(id, { resolve, reject });
  });
  try {
    send({ type: "call", id, name, arguments: normalized });
  } catch (error) {
    pending.delete(id);
    throw error;
  }
  return result;
}

const tools = new Proxy(Object.create(null), {
  get(_target, property) {
    if (property === "then") return undefined;
    if (typeof property !== "string") throw new Error("tool names must be strings");
    return (args: unknown) => callTool(property, args);
  },
});

function inspect(...values: unknown[]): void {
  for (const value of values) {
    send({ type: "inspect", value: normalize(value) });
  }
}

console.log = inspect;
console.info = inspect;
console.debug = inspect;
console.warn = (...values: unknown[]) => {
  send({ type: "stderr", text: values.map(String).join(" ") });
};
console.error = console.warn;

function handleResult(line: string): void {
  const message = JSON.parse(line);
  if (message?.type !== "result" || !Number.isInteger(message.id)) return;
  const call = pending.get(message.id);
  if (!call) return;
  pending.delete(message.id);
  if (message.ok === true) {
    call.resolve(message.value);
  } else {
    const error = new Error(String(message.error?.message ?? "tool call failed")) as Error & { toolName?: string };
    error.name = "ToolCallError";
    error.toolName = typeof message.error?.toolName === "string" ? message.error.toolName : undefined;
    call.reject(error);
  }
}

async function main(): Promise<void> {
  const first = await iterator.next();
  if (first.done) throw new Error("missing run_code start message");
  const start = JSON.parse(first.value);
  if (typeof start?.code !== "string" || start.code.length === 0 || start.code.length > 100_000) {
    throw new Error("code must contain between 1 and 100000 characters");
  }

  const reader = (async () => {
    try {
      for await (const line of iterator) handleResult(line);
      const error = new Error("Mica closed the tool channel");
      for (const call of pending.values()) call.reject(error);
      pending.clear();
    } catch (error) {
      const failure = error instanceof Error ? error : new Error(String(error));
      for (const call of pending.values()) call.reject(failure);
      pending.clear();
    }
  })();
  void reader;

  const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
  const program = new AsyncFunction("tools", "inspect", start.code);
  try {
    await program(tools, inspect);
    send({ type: "done" });
  } catch (error) {
    send({
      type: "error",
      error: {
        name: error instanceof Error ? error.name : "Error",
        message: error instanceof Error ? error.message : String(error),
      },
    });
  } finally {
    input.close();
  }
}

await main();
