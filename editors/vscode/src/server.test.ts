import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as http from 'node:http';
import * as os from 'node:os';
import * as path from 'node:path';
import { test } from 'node:test';
import * as zlib from 'node:zlib';
import { buildId, parseRange, start, type Server } from './server';

interface Reply {
  status: number;
  headers: http.IncomingHttpHeaders;
  body: Buffer;
}

/** A raw request: no automatic decompression, unlike `fetch`. */
function get(url: string, headers: http.OutgoingHttpHeaders = {}, method = 'GET'): Promise<Reply> {
  return new Promise((resolve, reject) => {
    http
      .request(url, { method, headers }, (res) => {
        const chunks: Buffer[] = [];
        res.on('data', (c: Buffer) => chunks.push(c));
        res.on('end', () => resolve({ status: res.statusCode ?? 0, headers: res.headers, body: Buffer.concat(chunks) }));
      })
      .on('error', reject)
      .end();
  });
}

/** A temp folder with an app (index.html, app.wasm.br) and a dataset folder. */
function fixture(): { dir: string; app: string; data: string; wasm: Buffer } {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'octant-vscode-'));
  const app = path.join(dir, 'app');
  const data = path.join(dir, 'data');
  fs.mkdirSync(app);
  fs.mkdirSync(data);
  const wasm = Buffer.from('\0asm wasm bytes '.repeat(64));
  fs.writeFileSync(path.join(app, 'index.html'), '<html></html>');
  fs.writeFileSync(path.join(app, 'app.wasm.br'), zlib.brotliCompressSync(wasm));
  fs.writeFileSync(path.join(data, 'x.nc'), '0123456789abcdef');
  fs.writeFileSync(path.join(dir, 'secret.txt'), 'no');
  return { dir, app, data, wasm };
}

async function withServer(fn: (s: Server, f: ReturnType<typeof fixture>, base: string) => Promise<void>): Promise<void> {
  const f = fixture();
  const s = await start(f.app);
  try {
    await fn(s, f, `http://127.0.0.1:${s.port}/`);
  } finally {
    s.close();
    fs.rmSync(f.dir, { recursive: true });
  }
}

test('parseRange', () => {
  assert.deepEqual(parseRange('bytes=0-15', 100), [0, 15]);
  assert.deepEqual(parseRange('bytes=90-', 100), [90, 99]);
  assert.deepEqual(parseRange('bytes=-10', 100), [90, 99]);
  assert.deepEqual(parseRange('bytes=50-500', 100), [50, 99]);
  assert.equal(parseRange('bytes=100-', 100), 'bad');
  assert.equal(parseRange('bytes=-', 100), 'bad');
  assert.equal(parseRange('bytes=0-1,4-5', 100), null);
  assert.equal(parseRange(undefined, 100), null);
});

test('buildId changes with the files', () => {
  const f = fixture();
  try {
    const before = buildId(f.app);
    assert.equal(buildId(f.app), before);
    fs.writeFileSync(path.join(f.app, 'index.html'), '<html>changed</html>');
    assert.notEqual(buildId(f.app), before);
  } finally {
    fs.rmSync(f.dir, { recursive: true });
  }
});

test('missing app folder rejects', async () => {
  await assert.rejects(start(path.join(os.tmpdir(), 'octant-vscode-missing-app')));
});

test('datasets: ranges, no caching, errors and traversal', () =>
  withServer(async (s, f, base) => {
    const file = base + s.pathFor(path.join(f.data, 'x.nc'));
    let res = await get(file, { Range: 'bytes=2-5' });
    assert.equal(res.status, 206);
    assert.equal(res.body.toString(), '2345');
    assert.equal(res.headers['content-range'], 'bytes 2-5/16');
    assert.equal(res.headers['access-control-allow-origin'], '*');
    assert.equal(res.headers['cache-control'], 'no-store');

    res = await get(file, {}, 'HEAD');
    assert.equal(res.status, 200);
    assert.equal(res.headers['content-length'], '16');

    assert.equal((await get(file, { Range: 'bytes=99-' })).status, 416);
    assert.equal((await get(file.replace('x.nc', 'missing'))).status, 404);
    assert.equal((await get(file.replace('x.nc', '%2E%2E%2Fsecret.txt'))).status, 403, 'traversal out of a dataset folder');
    assert.equal((await get(`${base}t/${s.token}/fs/7/x.nc`)).status, 403, 'unknown root');
    assert.equal((await get(`${base}t/wrongtoken/fs/0/x.nc`)).status, 404, 'wrong token');
    assert.equal((await get(file, {}, 'POST')).status, 405);
  }));

test('app: cached, Brotli as is or decompressed, traversal', () =>
  withServer(async (s, f, base) => {
    const app = base + s.appPath;
    let res = await get(app);
    assert.equal(res.status, 200);
    assert.equal(res.headers['content-type'], 'text/html; charset=utf-8');
    assert.match(String(res.headers['cache-control']), /immutable/);

    res = await get(`${app}app.wasm`, { 'Accept-Encoding': 'gzip, deflate, br' });
    assert.equal(res.headers['content-encoding'], 'br');
    assert.equal(res.headers['content-type'], 'application/wasm');
    assert.match(String(res.headers['cache-control']), /immutable/);
    assert.deepEqual(zlib.brotliDecompressSync(res.body), f.wasm);

    res = await get(`${app}app.wasm`, { 'Accept-Encoding': 'gzip, deflate' });
    assert.equal(res.headers['content-encoding'], 'gzip');
    assert.deepEqual(zlib.gunzipSync(res.body), f.wasm);

    res = await get(`${app}app.wasm`);
    assert.equal(res.headers['content-encoding'], undefined);
    assert.deepEqual(res.body, f.wasm);

    assert.equal((await get(`${app}%2E%2E%2Fsecret.txt`)).status, 403, 'traversal out of the app folder');
    assert.equal((await get(`${base}app/otherbuild/index.html`)).status, 404, 'other build id');
  }));

test('preferred port, or any free one when taken', async () => {
  const f = fixture();
  const a = await start(f.app, () => {}, 0);
  const b = await start(f.app, () => {}, a.port);
  try {
    assert.notEqual(b.port, a.port, 'falls back when the preferred port is taken');
    for (const s of [a, b]) assert.equal((await get(`http://127.0.0.1:${s.port}/${s.appPath}`)).status, 200);
    a.close();
    await new Promise((r) => setTimeout(r, 50));
    const c = await start(f.app, () => {}, a.port);
    assert.equal(c.port, a.port, 'takes the preferred port when free');
    c.close();
  } finally {
    a.close();
    b.close();
    fs.rmSync(f.dir, { recursive: true });
  }
});

test('folder listing for ?octant=list', () =>
  withServer(async (s, f, base) => {
    fs.mkdirSync(path.join(f.data, 'store.zarr', 'group'), { recursive: true });
    fs.writeFileSync(path.join(f.data, 'store.zarr', '.zgroup'), '{}');
    const store = base + s.pathFor(path.join(f.data, 'store.zarr'));
    let res = await get(`${store}/?octant=list`);
    assert.equal(res.status, 200);
    assert.equal(res.headers['content-type'], 'application/json');
    const entries = JSON.parse(res.body.toString()) as { name: string; is_dir: boolean; size: number }[];
    entries.sort((a, b) => a.name.localeCompare(b.name));
    assert.deepEqual(entries, [
      { name: '.zgroup', is_dir: false, size: 2 },
      { name: 'group', is_dir: true, size: 0 },
    ]);
    res = await get(`${store}/group/?octant=list`);
    assert.deepEqual(JSON.parse(res.body.toString()), []);
    assert.equal((await get(`${store}/missing/?octant=list`)).status, 404);
    assert.equal((await get(`${store}/.zgroup?octant=list`)).status, 400, 'a file is no folder');
    assert.equal((await get(`${store}/%2E%2E%2F%2E%2E%2F?octant=list`)).status, 403, 'no listing outside the root');
  }));
