const { createReadStream } = require('node:fs');
const { stat } = require('node:fs/promises');
const { createServer } = require('node:http');
const { extname, resolve, sep } = require('node:path');
const { pipeline } = require('node:stream/promises');

const root = resolve(process.argv[2]);
const types = new Map([
    ['.html', 'text/html; charset=utf-8'],
    ['.js', 'text/javascript; charset=utf-8'],
    ['.wasm', 'application/wasm'],
    ['.kfc', 'application/octet-stream'],
    ['.kfpf', 'application/octet-stream'],
]);

const server = createServer(async (request, response) => {
    const path = new URL(request.url, 'http://127.0.0.1').pathname;
    const file = resolve(root, `.${path === '/' ? '/index.html' : path}`);
    const type = types.get(extname(file));
    if (!file.startsWith(root + sep) || !type) {
        response.writeHead(404).end();
        return;
    }
    try {
        const { size } = await stat(file);
        response.writeHead(200, {
            'Cache-Control': 'no-store',
            'Content-Type': type,
            'Transfer-Encoding': 'chunked',
        });
        await pipeline(createReadStream(file, { highWaterMark: 65536 }), response);
        console.log(`${path}\t${size}\tchunked`);
    } catch (error) {
        if (!response.headersSent) response.writeHead(404).end();
        if (error.code !== 'ENOENT') console.error(error);
    }
});
server.listen(4129, '127.0.0.1', () => console.log('http://127.0.0.1:4129/'));
