const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { brotliCompressSync, constants, gzipSync } = require('node:zlib');

const data = readFileSync(process.argv[2]);
const payload = data.subarray(70);
assert.equal(data.subarray(0, 6).toString(), 'KFPF1\0');
assert.deepEqual(createHash('sha256').update(payload).digest(), data.subarray(38, 70));

class Reader {
    constructor(bytes) {
        this.bytes = bytes;
        this.cursor = 0;
    }
    number() {
        let result = 0;
        for (let shift = 0; shift <= 28; shift += 7) {
            const byte = this.bytes[this.cursor++];
            assert(byte !== undefined);
            result += (byte & 127) * 2 ** shift;
            if (byte < 128) return result;
        }
        throw new Error('invalid varint');
    }
    string() {
        const length = this.number();
        const end = this.cursor + length;
        assert(end <= this.bytes.length);
        const value = this.bytes.toString('utf8', this.cursor, end);
        this.cursor = end;
        return value;
    }
}

function number(value) {
    const bytes = [];
    while (value >= 128) {
        bytes.push((value & 127) | 128);
        value = Math.floor(value / 128);
    }
    bytes.push(value);
    return Buffer.from(bytes);
}

function string(value) {
    const bytes = Buffer.from(value);
    return Buffer.concat([number(bytes.length), bytes]);
}

function transcode(reader, readString, writeString) {
    const output = [];
    const strings = count => {
        for (let index = 0; index < count; index++) output.push(writeString(readString()));
    };
    const readNumber = () => {
        const value = reader.number();
        output.push(number(value));
        return value;
    };
    const list = readItem => {
        const count = readNumber();
        for (let index = 0; index < count; index++) readItem();
    };
    const patterns = () => list(() => {
        strings(1);
        list(() => {
            readNumber();
            assert(readNumber() <= 1);
            list(() => strings(1));
        });
        list(() => strings(1));
    });
    while (reader.cursor < reader.bytes.length) {
        strings(1);
        assert(readNumber() <= 3);
        strings(3);
        patterns();
        list(() => strings(1));
        list(() => strings(1));
    }
    return Buffer.concat(output);
}

const frequencies = new Map();
const count = value => {
    frequencies.set(value, (frequencies.get(value) ?? 0) + 1);
    return string(value);
};
let reader = new Reader(payload);
assert.deepEqual(transcode(reader, () => reader.string(), count), payload);

const pooled = [...frequencies.entries()]
    .filter(([, count]) => count > 1)
    .sort(([, a], [, b]) => b - a)
    .map(([value]) => value);
const ids = new Map(pooled.map((value, index) => [value, index + 1]));
reader = new Reader(payload);
const encoded = transcode(reader, () => reader.string(), value => {
    const id = ids.get(value);
    return id ? number(id) : Buffer.concat([number(0), string(value)]);
});
const candidate = Buffer.concat([data.subarray(0, 70), number(pooled.length), ...pooled.map(string), encoded]);
reader = new Reader(candidate.subarray(70));
const poolSize = reader.number();
const pool = Array.from({ length: poolSize }, () => reader.string());
const decoded = transcode(reader, () => {
    const id = reader.number();
    assert(id <= pool.length);
    return id === 0 ? reader.string() : pool[id - 1];
}, string);
assert.deepEqual(decoded, payload);

const sizes = bytes => ({
    raw: bytes.length,
    gzip9: gzipSync(bytes, { level: 9 }).length,
    brotli6: brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 6 } }).length,
    brotli11: brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length,
});
console.log(JSON.stringify({ uniqueStrings: frequencies.size, pooledStrings: pool.length, current: sizes(data), candidate: sizes(candidate) }));
