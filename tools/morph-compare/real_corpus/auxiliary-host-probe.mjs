import { readFileSync } from "node:fs";

for (const path of process.argv.slice(2)) {
  const filename = path.split("/").at(-1);
  for (const block of readFileSync(path, "utf8").split("\n\n")) {
    const lines = block.split("\n");
    const id = lines.find((line) => line.startsWith("# sent_id = "))?.slice(12);
    const text = lines.find((line) => line.startsWith("# text = "))?.slice(9);
    if (!id || !text) continue;
    const queries = new Set();
    for (const line of lines) {
      if (!/^\d+\t/.test(line)) continue;
      const [, surface, lemma, , fine] = line.split("\t");
      if (!/[아어여][지진질짐져졌보본볼봐봤가간갈갔]/u.test(surface)) continue;
      const stem = lemma.split("+")[0];
      const tag = fine.split("+")[0];
      const pos = /^(VV|pvg)$/.test(tag)
        ? "verb"
        : /^(VA|paa)$/.test(tag)
          ? "adjective"
          : null;
      if (!pos || !/^[가-힣]{2,}$/u.test(stem)) continue;
      for (const category of ["verb", "adjective"]) {
        for (let offset = 1; offset < stem.length; offset += 1) {
          queries.add(`${category}:${stem.slice(offset)}다`);
        }
      }
      queries.add(`${pos}:${stem}다`);
    }
    for (const qualified of queries) {
      const [pos, query] = qualified.split(":");
      // Use changes in whole returned ranges for manual grading. A sentence can
      // have more than one occurrence of the queried stem or its rival.
      console.log(
        JSON.stringify({
          id: `${filename}:${id}:${qualified}`,
          query,
          pos,
          text,
          expected: false,
        }),
      );
    }
  }
}
