import iconv from "iconv-lite";

const aliases = new Map([
  ["auto", "auto"],
  ["utf-8", "utf-8"],
  ["utf-16le", "utf-16le"],
  ["utf-16be", "utf-16be"],
  ["cp949", "cp949"],
  ["euc-kr", "cp949"],
  ["windows-949", "cp949"],
]);

export function inputEncoding(value) {
  const encoding = aliases.get(value);
  if (encoding === undefined) {
    throw new Error(`알 수 없는 입력 인코딩입니다: ${value}`);
  }
  return encoding;
}

function decode(bytes, encoding) {
  if (encoding === "cp949") {
    const text = iconv.decode(bytes, "cp949");
    if (text.includes("\ufffd")) {
      throw new Error("CP949에 대응하지 않는 입력 바이트입니다.");
    }
    return text;
  }
  return new TextDecoder(encoding, { fatal: true }).decode(bytes);
}

function bomEncoding(bytes) {
  if (bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) {
    return "utf-8";
  }
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return "utf-16le";
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return "utf-16be";
  return undefined;
}

function startsWithLegacyHangul(bytes, start) {
  try {
    return /[\uac00-\ud7a3]/u.test(
      decode(bytes.subarray(start, start + 2), "cp949"),
    );
  } catch {
    return false;
  }
}

function detect(bytes) {
  const start = bytes.findIndex((byte) => byte >= 0x80);
  if (start === -1) return "utf-8";
  const lead = bytes[start];
  const length =
    lead >= 0xf0 && lead <= 0xf4 ? 4 : lead >= 0xe0 && lead <= 0xef ? 3 : 2;
  try {
    decode(bytes.subarray(start, start + length), "utf-8");
    if (length === 2 && startsWithLegacyHangul(bytes, start)) {
      const end = Math.min(start + 8192, bytes.length);
      try {
        new TextDecoder("utf-8", { fatal: true }).decode(
          bytes.subarray(start, end),
          {
            stream: end - start === 8192,
          },
        );
      } catch {
        return "cp949";
      }
    }
    return "utf-8";
  } catch {
    if (startsWithLegacyHangul(bytes, start)) return "cp949";
    throw new Error(
      "입력 인코딩을 판별할 수 없습니다. --encoding을 지정하세요.",
    );
  }
}

export function decodeInput(bytes, requested = "auto") {
  const bom = bomEncoding(bytes);
  if (bom && requested !== "auto" && requested !== bom) {
    throw new Error("BOM과 지정한 입력 인코딩이 일치하지 않습니다.");
  }
  const encoding = requested === "auto" ? (bom ?? detect(bytes)) : requested;
  try {
    return { text: decode(bytes, encoding), encoding };
  } catch {
    throw new Error(`올바르지 않은 ${encoding} 입력입니다.`);
  }
}
