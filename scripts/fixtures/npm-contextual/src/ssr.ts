import { Kfind } from "@kfind/contextual";

using engine = new Kfind();
using matcher = engine.compile("먹다");
if (matcher.findAll("사과를 먹었다.").length !== 1) {
  throw new Error("SSR 검색 결과가 일치하지 않습니다");
}
