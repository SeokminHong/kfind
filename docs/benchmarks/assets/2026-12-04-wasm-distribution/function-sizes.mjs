import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const [file, reportSize = "20"] = process.argv.slice(2);
assert(file, "usage: node function-sizes.mjs MODULE [COUNT]");
const bytes = readFileSync(file);
const module = new WebAssembly.Module(bytes);
const imported = WebAssembly.Module.imports(module).filter(({ kind }) => kind === "function").length;
const [namesSection] = WebAssembly.Module.customSections(module, "name");

function reader(bytes) {
  let offset = 0;
  const unsigned = () => {
    let value = 0;
    let shift = 0;
    for (;;) {
      const byte = bytes[offset++];
      assert(byte !== undefined && shift <= 28, "invalid unsigned LEB128");
      value += (byte & 127) * 2 ** shift;
      if (byte < 128) return value;
      shift += 7;
    }
  };
  return {
    atEnd: () => offset === bytes.length,
    unsigned,
    next: () => bytes[offset++],
    slice: (size) => {
      const value = bytes.subarray(offset, offset + size);
      assert.equal(value.length, size);
      offset += size;
      return value;
    },
  };
}

const names = new Map();
if (namesSection) {
  const input = reader(new Uint8Array(namesSection));
  const decode = new TextDecoder();
  while (!input.atEnd()) {
    const section = input.next();
    const payload = input.slice(input.unsigned());
    if (section === 1) {
      const functions = reader(payload);
      const length = functions.unsigned();
      for (let index = 0; index < length; index += 1) {
        const functionIndex = functions.unsigned();
        names.set(functionIndex, decode.decode(functions.slice(functions.unsigned())));
      }
    }
  }
}
const sections = {};
const functions = [];
const input = reader(bytes.subarray(8));
while (!input.atEnd()) {
  const section = input.next();
  const payload = input.slice(input.unsigned());
  sections[section] = (sections[section] ?? 0) + payload.length;
  if (section === 10) {
    const code = reader(payload);
    const length = code.unsigned();
    for (let index = imported; index < imported + length; index += 1) {
      const size = code.unsigned();
      code.slice(size);
      functions.push({ index, bytes: size, name: names.get(index) });
    }
  }
}
functions.sort((a, b) => b.bytes - a.bytes);
const sha256 = createHash("sha256").update(bytes).digest("hex");
console.log(JSON.stringify({
  sha256, bytes: bytes.length, sections, functionCount: functions.length,
  named: names.size, largest: functions.slice(0, Number(reportSize)),
}, null, 2));
