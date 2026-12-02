import type { Kfind, PredicateFrameResource } from "@kfind/contextual";

const text = "🧪 아이가 귤을 먹고 사과를 먹었다.";
const output = document.querySelector("output");
if (!output) throw new Error("검색 결과 요소가 없습니다");
const result = output;
let engine: Kfind | undefined;
let frames: PredicateFrameResource | undefined;

async function bytes(file: string) {
  const response = await fetch(`/resources/${file}`);
  if (!response.ok) throw new Error(`리소스 요청 실패 ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

async function search(mode: string) {
  const bindings = await import("@kfind/contextual");
  engine ??= new bindings.Kfind();
  if (mode === "smart") {
    using matcher = engine.compile("먹다");
    return matcher.findAll(text).map(({ start, end }) => text.slice(start, end));
  }
  if (!engine.componentResourceLoaded) engine.loadComponentResource(await bytes("component.kfc"));
  if (mode === "syntax") {
    const competition = "🧪 고단한 삶을 살았다.";
    using matcher = engine.compileContextual("살다", { pos: "verb" });
    return matcher.findAllSyntaxPrecision(competition)
      .map(({ start, end }) => competition.slice(start, end));
  }
  using matcher = engine.compileContextual("먹다");
  frames ??= new bindings.PredicateFrameResource(await bytes("krdict.kfpf"));
  return matcher.findAllPrecision(text, frames).map(({ start, end }) => text.slice(start, end));
}

for (const button of document.querySelectorAll("button")) {
  button.addEventListener("click", async () => {
    try {
      result.value = (await search(button.id)).join(", ");
    } catch (error) {
      result.value = String(error);
    }
  });
}
