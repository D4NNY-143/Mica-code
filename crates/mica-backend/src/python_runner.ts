import process from "node:process";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const MAX_MESSAGE_BYTES = 12 * 1024 * 1024;
const MAX_FILE_BYTES = 6 * 1024 * 1024;
const MAX_TOTAL_OUTPUT_BYTES = 6 * 1024 * 1024;
const MAX_OUTPUT_FILES = 4;
const encoder = new TextEncoder();

function send(message: unknown): void {
  const bytes = encoder.encode(`${JSON.stringify(message)}\n`);
  if (bytes.length > MAX_MESSAGE_BYTES) throw new Error("protocol message is too large");
  let offset = 0;
  while (offset < bytes.length) {
    const written = Deno.stdout.writeSync(bytes.subarray(offset));
    if (written <= 0) throw new Error("could not write protocol message");
    offset += written;
  }
}

console.log = () => {};
console.info = () => {};
console.debug = () => {};
console.warn = (...values: unknown[]) => send({ type: "stderr", text: values.map(String).join(" ") });
console.error = console.warn;

function joinHostPath(parent: string, child: string): string {
  if (parent.endsWith("/") || parent.endsWith("\\")) return `${parent}${child}`;
  return `${parent}${parent.includes("\\") && !parent.includes("/") ? "\\" : "/"}${child}`;
}

function safeRelativePath(value: unknown): string {
  if (typeof value !== "string" || value.includes("\0")) throw new Error("invalid virtual path");
  const normalized = value.replaceAll("\\", "/");
  if (normalized.startsWith("/") || /^[A-Za-z]:/.test(normalized)) {
    throw new Error("absolute virtual paths are not allowed");
  }
  const parts = normalized.split("/").filter(part => part && part !== ".");
  if (parts.length === 0 || parts.some(part => part === "..")) {
    throw new Error("virtual path escapes its root");
  }
  return parts.join("/");
}

function mimeType(name: string): string {
  const extension = name.split(".").pop()?.toLowerCase();
  const types: Record<string, string> = {
    png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif",
    svg: "image/svg+xml", pdf: "application/pdf", txt: "text/plain",
    csv: "text/csv", json: "application/json", md: "text/markdown",
    html: "text/html", docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  };
  return types[extension ?? ""] ?? "application/octet-stream";
}

async function collectWheels(directory: string): Promise<string[]> {
  const files: string[] = [];
  for await (const entry of Deno.readDir(directory)) {
    const path = joinHostPath(directory, entry.name);
    if (entry.isDirectory) files.push(...await collectWheels(path));
    else if (entry.isFile && entry.name.endsWith(".whl")) files.push(path);
  }
  return files.sort();
}

async function main(): Promise<void> {
  const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
  const iterator = input[Symbol.asyncIterator]();
  const first = await iterator.next();
  input.close();
  if (first.done) throw new Error("missing run_python start message");
  const start = JSON.parse(first.value);
  if (typeof start?.code !== "string" || start.code.length === 0 || start.code.length > 100_000) {
    throw new Error("code must contain between 1 and 100000 characters");
  }
  if (typeof start?.pyodidePath !== "string" || !start.pyodidePath) {
    throw new Error("missing Pyodide path");
  }
  if (!Array.isArray(start?.inputs) || start.inputs.length > 8) {
    throw new Error("inputs must be an array with at most eight files");
  }

  const dist = start.pyodidePath;
  const { loadPyodide } = await import(pathToFileURL(joinHostPath(dist, "pyodide.mjs")).href);
  const pyodide = await loadPyodide({
    indexURL: joinHostPath(dist, ""),
    stdin: () => null,
    stdout: (text: string) => send({ type: "inspect", value: text }),
    stderr: (text: string) => send({ type: "stderr", text }),
  });

  pyodide.FS.mkdirTree("/inputs");
  pyodide.FS.mkdirTree("/outputs");
  const inputNames = new Set<string>();
  for (const input of start.inputs) {
    const name = safeRelativePath(input.name);
    if (inputNames.has(name)) throw new Error(`duplicate input path: ${name}`);
    inputNames.add(name);
    const bytes = Uint8Array.fromBase64(String(input.data ?? ""));
    if (bytes.length > MAX_FILE_BYTES) throw new Error(`input exceeds ${MAX_FILE_BYTES} bytes: ${name}`);
    const parent = name.includes("/") ? name.slice(0, name.lastIndexOf("/")) : "";
    if (parent) pyodide.FS.mkdirTree(`/inputs/${parent}`);
    pyodide.FS.writeFile(`/inputs/${name}`, bytes);
  }

  await pyodide.loadPackage(["pillow", "lxml", "pycryptodome", "pydantic"]);
  const wheels = await collectWheels(joinHostPath(dist, "wheelhouse"));
  pyodide.FS.mkdirTree("/wheelhouse");
  const virtualWheels: string[] = [];
  for (const path of wheels) {
    const name = path.split(/[\\/]/).pop()!;
    const virtualPath = `/wheelhouse/${name}`;
    pyodide.FS.writeFile(virtualPath, await Deno.readFile(path));
    virtualWheels.push(virtualPath);
  }
  await pyodide.runPythonAsync(`
import importlib as __importlib
import site as __site
import zipfile as __zipfile
__site_packages = __site.getsitepackages()[0]
for __wheel in ${JSON.stringify(virtualWheels)}:
    with __zipfile.ZipFile(__wheel) as __archive:
        __archive.extractall(__site_packages)
__importlib.invalidate_caches()
`);

  const globals = pyodide.runPython("dict(__name__='__main__')");
  try {
    await pyodide.runPythonAsync(start.code, { globals });
  } finally {
    if (typeof globals?.destroy === "function") globals.destroy();
  }

  const files: { name: string; data: string; size: number }[] = [];
  let totalBytes = 0;
  function collect(directory: string, relative = ""): void {
    for (const entry of pyodide.FS.readdir(directory)) {
      if (entry === "." || entry === "..") continue;
      const path = `${directory}/${entry}`;
      const childRelative = relative ? `${relative}/${entry}` : entry;
      const stat = pyodide.FS.stat(path);
      if (pyodide.FS.isDir(stat.mode)) {
        collect(path, childRelative);
      } else if (pyodide.FS.isFile(stat.mode)) {
        if (files.length >= MAX_OUTPUT_FILES) throw new Error("too many output files");
        if (stat.size > MAX_FILE_BYTES || totalBytes + stat.size > MAX_TOTAL_OUTPUT_BYTES) {
          throw new Error("output files exceed their byte quota");
        }
        const bytes = pyodide.FS.readFile(path);
        totalBytes += bytes.length;
        files.push({
          name: safeRelativePath(childRelative),
          data: bytes.toBase64(),
          size: bytes.length,
        });
      }
    }
  }
  collect("/outputs");
  for (const file of files) {
    send({
      type: "file",
      name: file.name,
      mime_type: mimeType(file.name),
      data: file.data,
      size: file.size,
    });
  }
  send({ type: "done" });
}

try {
  await main();
} catch (error) {
  send({
    type: "error",
    error: {
      name: error instanceof Error ? error.name : "PythonRunnerError",
      message: error instanceof Error ? error.message : String(error),
    },
  });
}
