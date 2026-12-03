import assert from "node:assert/strict";
import { createReadStream, createWriteStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, resolve, sep } from "node:path";
import { pipeline } from "node:stream/promises";

const [buildDirectory, reportPath, port = "4522"] = process.argv.slice(2);
assert(buildDirectory && reportPath, "usage: node platform-serve.mjs BROWSER_BUILD BROWSER_REPORT [PORT]");
const root = resolve(buildDirectory);
const type = { ".mjs": "text/javascript", ".js": "text/javascript", ".html": "text/html; charset=utf-8", ".wasm": "application/wasm" };
const server = createServer(async (request, response) => {
  const path = new URL(request.url, "http://localhost").pathname;
  if (request.method === "POST" && path === "/report") {
    await pipeline(request, createWriteStream(reportPath));
    response.writeHead(204).end();
    return;
  }
  const file = resolve(root, path === "/" ? "index.html" : `.${path}`);
  if (!file.startsWith(`${root}${sep}`)) {
    response.writeHead(404).end();
    return;
  }
  const info = await stat(file).catch(() => undefined);
  if (!info?.isFile()) {
    response.writeHead(404).end();
    return;
  }
  const input = createReadStream(file);
  input.once("error", () => { if (!response.headersSent) response.writeHead(404).end(); });
  input.once("open", () => {
    response.writeHead(200, {
      "Content-Type": type[extname(file)] ?? "application/octet-stream",
      "Content-Length": info.size,
      "Cache-Control": path === "/" ? "no-store" : "public, max-age=3600, immutable",
      "Cross-Origin-Opener-Policy": "same-origin",
      "Cross-Origin-Embedder-Policy": "require-corp",
    });
    input.pipe(response);
  });
});
server.listen(Number(port), "127.0.0.1", () => console.log(`http://127.0.0.1:${port}/`));
