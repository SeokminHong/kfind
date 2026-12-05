import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { utf8JsonWithoutEncoding } from "./encoding-aware-json.mjs";

test("UTF-8 header verification preserves arbitrary JSON Lines body bytes", () => {
  const encoded = Buffer.from(
    '{"type":"match","input_encoding":"utf-8","text":"🙂 검사"}\n' +
    '{"type":"context","input_encoding":"utf-8","text":"앞"}\n',
  );
  const original = Buffer.from(
    '{"type":"match","text":"🙂 검사"}\n{"type":"context","text":"앞"}\n',
  );
  for (let width = 1; width <= encoded.length; width++) {
    const output = utf8JsonWithoutEncoding();
    for (let at = 0; at < encoded.length; at += width)
      output.update(encoded.subarray(at, at + width));
    assert.deepEqual(output.finish(), {
      bytes: original.length,
      sha256: createHash("sha256").update(original).digest("hex"),
    });
  }
});

test("the projection rejects a different encoding contract", () => {
  const output = utf8JsonWithoutEncoding();
  assert.throws(() => output.update(Buffer.from(
    '{"type":"match","input_encoding":"cp949","text":"검사"}\n',
  )), /unexpected JSON header/);
});
