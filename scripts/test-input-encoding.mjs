import assert from "node:assert/strict";
import { decodeInput, inputEncoding } from "../packages/kfind/bin/encoding.js";

const text = "뷁 똠 길을 걸었다.\r\n사용자가 검증했다.\n";
const legacy = Buffer.from(
  "94ee208c6320b1e6c0bb20b0c9befab4d92e0d0abbe7bfebc0dab0a120b0cbc1f5c7dfb4d92e0a",
  "hex",
);
const utf8 = Buffer.from(text);
const le = Buffer.from(text, "utf16le");
const be = Buffer.from(le).swap16();
for (const [encoding, bytes, bom] of [
  ["utf-8", utf8, Buffer.from([0xef, 0xbb, 0xbf])],
  ["utf-16le", le, Buffer.from([0xff, 0xfe])],
  ["utf-16be", be, Buffer.from([0xfe, 0xff])],
  ["cp949", legacy, Buffer.alloc(0)],
]) {
  assert.equal(decodeInput(bytes, encoding).text, text);
  assert.equal(decodeInput(Buffer.concat([bom, bytes]), encoding).text, text);
  assert.equal(decodeInput(Buffer.concat([bom, bytes])).text, text);
}
for (const alias of ["cp949", "euc-kr", "windows-949"]) {
  assert.equal(decodeInput(legacy, inputEncoding(alias)).text, text);
}
assert.throws(() => inputEncoding("latin1"));
for (const [text, hex] of [
  ["타입을 검증했다.", "c5b8c0d4c0bb20b0cbc1f5c7dfb4d92e"],
  ["표준을 검증했다.", "c7a5c1d8c0bb20b0cbc1f5c7dfb4d92e"],
  ["캐시를 검증했다.", "c4b3bdc3b8a620b0cbc1f5c7dfb4d92e"],
  ["트리를 검증했다.", "c6aeb8aeb8a620b0cbc1f5c7dfb4d92e"],
]) {
  assert.equal(decodeInput(Buffer.from(hex, "hex")).text, text);
}
assert.equal(decodeInput(Buffer.from("¡")).text, "¡");
assert.equal(decodeInput(Buffer.from("ASCII")).text, "ASCII");
const ascii = "a".repeat(128 * 1024 + 7);
assert.equal(
  decodeInput(Buffer.concat([Buffer.from(ascii), legacy])).text,
  ascii + text,
);
for (const [encoding, bytes] of [
  ["auto", Buffer.from([0xff, 0x20])],
  ["utf-8", Buffer.from([0xea, 0xb0])],
  ["utf-8", Buffer.from([0xff, 0xfe, 0x00, 0xac])],
  ["cp949", Buffer.from([0xb0])],
  ["utf-16le", Buffer.from([0x61])],
  ["auto", Buffer.concat([Buffer.from("가"), Buffer.from([0xff])])],
]) {
  assert.throws(() => decodeInput(bytes, encoding));
}
console.log("입력 인코딩 검증 통과");
