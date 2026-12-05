import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {once} from "node:events";
import {createHash} from "node:crypto";
import {mkdtempSync,writeFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
const [baseline,candidate,resources] = process.argv.slice(2,5).map(resolvePath);
function resolvePath(path) { return resolve(path); }
const mode = process.argv[5] ?? "matrix";
const dir = mkdtempSync(join(tmpdir(),"kfind-work-matrix-"));
const unit = "**권핟**을 검증했다. ";
const dense = unit.repeat(Math.floor(1024**2/Buffer.byteLength(unit)));
const paths = Array.from({length:8},(_,i)=>`${i}.md`);
const hash = s => createHash("sha256").update(s).digest("hex");
async function run(binary,build,budget,threads,output,scope="auto") {
  const start = performance.now();
  const args = ["--data-dir",resources,"--threads",String(threads),"--sort","path","--fuzzy","--precise",
    ...(scope==="text"?["--text"]:[]),output,"--","n:권한 v:검증하다",...(output==="--json"?paths.slice(0,2):paths)];
  const child = spawn("/usr/bin/time",["-l",binary,...args],{cwd:dir,env:{...process.env,KFIND_BENCH_WORK_MIB:String(budget)}});
  const close = once(child,"close");
  const digest = createHash("sha256");let bytes=0,firstMs,stderr="";
  child.stdout.on("data", part=>{firstMs??=performance.now()-start;bytes+=part.length;digest.update(part);});
  child.stderr.setEncoding("utf8").on("data", part=>stderr+=part);
  const [status,signal]=await close; assert.equal(signal,null);
  const ms=performance.now()-start;
  const stats=stderr.match(/candidate-batches: (\[[^\]]*\])/);
  const result={build,budget,threads,output,scope,status,bytes,sha256:digest.digest("hex"),firstMs,ms,
    ...(stats?{batches:JSON.parse(stats[1])}:{}),
    mibPerSecond:(output==="--json"?2:8)*Buffer.byteLength(dense)/1024**2/(ms/1000),
    rss:Number(stderr.match(/(\d+)\s+maximum resident set size/)?.[1]),
    diagnostics:stderr.split("\n").filter(line=>line.startsWith("kfind:"))};
  console.log(JSON.stringify(result));
  return result;
}
try {
  paths.forEach(path=>writeFileSync(join(dir,path),dense));
  console.log(JSON.stringify({sourceBytes:Buffer.byteLength(dense),sourceSha256:hash(dense)}));
  if(mode==="matrix"){
    for (const threads of [1,2,4,8]) await run(baseline,"audit",64,threads,"--count");
    for (const budget of [256,128,512,64]) for(const threads of [8,4,2,1])
      await run(candidate,"candidate",budget,threads,"--count");
  } else if(mode==="workers") {
    for (const threads of [1,2,4,8]) {
      await run(baseline,"audit",64,threads,"--count");
      await run(candidate,"candidate",256,threads,"--count");
    }
  } else if(mode==="probe") {
    for (const budget of [64,128,256,512]) await run(candidate,"candidate",budget,8,"--count");
  } else if(mode==="repeat") {
    for(let round=0;round<3;round++){
      await run(baseline,"audit",64,8,"--count");
      await run(candidate,"candidate",256,8,"--count");
    }
  } else {
    for(const budget of [64,128,256,512]) await run(candidate,"candidate",budget,2,"--json");
    await run(baseline,"audit",64,2,"--json");
  }
} finally { rmSync(dir,{recursive:true,force:true}); }
