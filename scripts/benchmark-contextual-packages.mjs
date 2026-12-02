import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, copyFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const dir = resolve(process.argv[2] ?? "target/contextual-package");
const report = (name) => JSON.parse(readFileSync(join(dir, name + "-pack.json"), "utf8"))[0];
const core = report("core"), contextual = report("contextual");
const root = join(dir, "combined-package");
const embedded = join(root, "contextual");
rmSync(root, { force: true, recursive: true });
mkdirSync(embedded, { recursive: true });
execFileSync("tar", ["-xzf", join(dir, core.filename), "--strip-components", "1", "-C", root]);
execFileSync("tar", ["-xzf", join(dir, contextual.filename), "--strip-components", "1", "-C", embedded]);
copyFileSync("data/frames/krdict.kfpf", join(root, "assets/krdict.kfpf"));
copyFileSync("data/frames/NOTICE.md", join(root, "assets/Predicate-Frames-NOTICE.md"));
const manifest = join(root, "package.json");
const pkg = JSON.parse(readFileSync(manifest, "utf8"));
const extended = JSON.parse(readFileSync(join(embedded, "package.json"), "utf8"));
pkg.files.push("contextual");
pkg.sideEffects.push(...extended.sideEffects.map(path => "./contextual/" + path.slice(2)));
pkg.exports["./contextual"] = JSON.parse(JSON.stringify(extended.exports["."]).replaceAll('"./', '"./contextual/'));
pkg.exports["./assets/krdict.kfpf"] = "./assets/krdict.kfpf";
writeFileSync(manifest, JSON.stringify(pkg, null, 2) + "\n");
const packed = JSON.parse(execFileSync("npm", ["pack", "--ignore-scripts", "--json", root], {
  cwd: root, encoding: "utf8",
}))[0];
const packedFile = join(dir, "combined.tgz");
copyFileSync(join(root, packed.filename), packedFile);

const combined = join(dir, "combined-consumer");
mkdirSync(combined, { recursive: true });
execFileSync("npm", ["install", "--ignore-scripts", "--no-audit", "--no-fund", "--prefix", combined, packedFile]);
const execute = `
const start = performance.now(), startRss = process.memoryUsage().rss;
const bindings = await Promise.all(process.argv.slice(1).map(name => import(name)));
const imports = performance.now();
const engines = bindings.map(({Kfind}) => new Kfind());
const initialized = performance.now();
const rss = process.memoryUsage().rss - startRss;
for (const engine of engines) {
  const matcher = engine.compile("먹다");
  if (matcher.findAll("아이가 사과를 먹었다.").length !== 1) throw new Error("search failed");
  matcher.free();
  engine.free();
}
console.log(JSON.stringify({ importMs: imports - start, initMs: initialized - imports, rss }));
`;
const workloads = [
  ["Core", join(dir,"core"), "@kfind/kfind"],
  ["Contextual", join(dir,"contextual"), "@kfind/contextual"],
  ["Subpath Core", combined, "@kfind/kfind"],
  ["Subpath Contextual", combined, "@kfind/kfind/contextual"],
  ["Two separate", join(dir,"both"), "@kfind/kfind", "@kfind/contextual"],
  ["Two subpath", combined, "@kfind/kfind", "@kfind/kfind/contextual"],
];
for (const [name, cwd, ...modules] of workloads) {
  const runs = [];
  for (let n = 0; n < 6; n++) {
    const run = JSON.parse(execFileSync(process.execPath, ["--input-type=module", "-e", execute, ...modules], {
      cwd, encoding: "utf8"
    }));
    if (n !== 0) runs.push(run);
  }
  const median = key => runs.map(run => run[key]).sort((a,b)=>a-b);
  console.log(name, ...["importMs", "initMs", "rss"].map(key => median(key)));
}
for (const { name, size, unpackedSize, integrity } of [core, contextual, packed]) {
  console.log(name, size, unpackedSize, integrity);
}
