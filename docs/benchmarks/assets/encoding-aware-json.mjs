import assert from "node:assert/strict";
import { createHash } from "node:crypto";

// The serde header emits type followed by input_encoding. Body bytes are
// passed through without buffering a physical line or parsing its JSON.
export function utf8JsonWithoutEncoding() {
  const hash = createHash("sha256");
  let header = Buffer.alloc(0);
  let commas = 0;
  let bytes = 0;

  return {
    update(chunk) {
      let start = 0;
      while (start < chunk.length) {
        if (header !== null) {
          const separator = chunk.indexOf(44, start);
          const end = separator < 0 ? chunk.length : separator + 1;
          assert(header.length + end - start <= 128, "missing encoding in JSON header");
          header = Buffer.concat([header, chunk.subarray(start, end)]);
          start = end;
          if (separator < 0 || ++commas < 2) continue;
          const found = /^({"type":"[a-z_-]+",)"input_encoding":"utf-8",$/.exec(header.toString("ascii"));
          assert(found, `unexpected JSON header: ${header.toString("utf8")}`);
          hash.update(found[1]);
          bytes += found[1].length;
          header = null;
        }
        const newline = chunk.indexOf(10, start);
        const end = newline < 0 ? chunk.length : newline + 1;
        hash.update(chunk.subarray(start, end));
        bytes += end - start;
        start = end;
        if (newline >= 0) {
          header = Buffer.alloc(0);
          commas = 0;
        }
      }
    },
    finish() {
      assert.equal(header?.length, 0, "unterminated JSON record");
      return { bytes, sha256: hash.digest("hex") };
    },
  };
}
