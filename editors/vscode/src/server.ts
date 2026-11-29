// Byte-range server for Octant's web build and the datasets it opens. Binds
// 127.0.0.1 only and is read-only. Datasets live under a random
// `/t/<token>/fs/` prefix so other users on a shared host cannot read them;
// the app (Octant's public web build) lives under `/app/<build id>/`, stable
// across sessions, so the webview caches it and reopening downloads nothing.
import * as crypto from 'crypto';
import * as fs from 'fs';
import * as http from 'http';
import * as path from 'path';
import { pipeline } from 'stream';
import * as zlib from 'zlib';

export interface Server {
  port: number;
  token: string;
  /** Path of the app folder on the server: `app/<build id>/`. */
  appPath: string;
  /** Path of `fsPath` on the server (`t/<token>/fs/<root>/<name>`), served from its folder. */
  pathFor(fsPath: string): string;
  close(): void;
}

const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.md': 'text/markdown; charset=utf-8',
  '.css': 'text/css',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.woff2': 'font/woff2',
};

/** App files only change with the build id in their path. */
const APP_CACHE = 'public, max-age=31536000, immutable';
const DATA_CACHE = 'no-store';

/** `[start, end]` (inclusive), 'bad' (416), or null (no or multi range: send all). */
export function parseRange(header: string | undefined, size: number): [number, number] | 'bad' | null {
  const m = /^bytes=(\d*)-(\d*)$/.exec(header ?? '');
  if (!m) return null;
  let start: number;
  let end: number;
  if (m[1] === '') {
    if (m[2] === '') return 'bad';
    start = Math.max(0, size - Number(m[2]));
    end = size - 1;
  } else {
    start = Number(m[1]);
    end = m[2] === '' ? size - 1 : Math.min(Number(m[2]), size - 1);
  }
  if (start > end || start >= size) return 'bad';
  return [start, end];
}

/** Id of the build in `dir`: changes whenever a file's name, size or time does. */
export function buildId(dir: string): string {
  const hash = crypto.createHash('sha256');
  const walk = (d: string): void => {
    for (const e of fs.readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else {
        const st = fs.statSync(p);
        hash.update(`${path.relative(dir, p)}:${st.size}:${st.mtimeMs}\n`);
      }
    }
  };
  walk(dir);
  return hash.digest('hex').slice(0, 16);
}

/** `rel` inside `root`, or null when it escapes it. */
function inside(root: string, rel: string): string | null {
  const full = path.resolve(root, rel);
  return full === root || full.startsWith(root + path.sep) ? full : null;
}

function status(res: http.ServerResponse, code: number, headers: http.OutgoingHttpHeaders = {}): void {
  res.writeHead(code, headers);
  res.end();
}

function typeOf(file: string): string {
  return TYPES[path.extname(file).toLowerCase()] ?? 'application/octet-stream';
}

/** Pipeline callback that drops the connection on a read error. */
function dropOnError(res: http.ServerResponse): (err: NodeJS.ErrnoException | null) => void {
  return (err) => {
    if (err) res.destroy();
  };
}

function sendFile(req: http.IncomingMessage, res: http.ServerResponse, file: string, cache: string, cors: boolean): void {
  fs.stat(file, (err, st) => {
    if (!err && st.isDirectory()) return sendFile(req, res, path.join(file, 'index.html'), cache, cors);
    if (err || !st.isFile()) return status(res, 404);
    const headers: http.OutgoingHttpHeaders = { 'Accept-Ranges': 'bytes', 'Content-Type': typeOf(file), 'Cache-Control': cache };
    if (cors) {
      headers['Access-Control-Allow-Origin'] = '*';
      headers['Access-Control-Expose-Headers'] = 'Content-Length, Content-Range, Accept-Ranges';
    }
    const range = parseRange(req.headers.range, st.size);
    if (range === 'bad') return status(res, 416, { 'Content-Range': `bytes */${st.size}` });
    const [start, end] = range ?? [0, st.size - 1];
    headers['Content-Length'] = st.size === 0 ? 0 : end - start + 1;
    if (range) headers['Content-Range'] = `bytes ${start}-${end}/${st.size}`;
    res.writeHead(range ? 206 : 200, headers);
    if (req.method === 'HEAD' || st.size === 0) return void res.end();
    pipeline(fs.createReadStream(file, { start, end }), res, dropOnError(res));
  });
}

/**
 * The entries of folder `dir` as JSON (`[{ name, is_dir, size }]`), for `<folder>/?octant=list`:
 * Octant walks a Zarr store's group folders to build the consolidated metadata it lacks
 * (`src/data/backends/zarr/wasm/listing.rs`). Symlinks are followed; broken ones are left out.
 */
async function sendListing(res: http.ServerResponse, dir: string): Promise<void> {
  let names: string[];
  try {
    names = await fs.promises.readdir(dir);
  } catch (err) {
    return status(res, (err as NodeJS.ErrnoException).code === 'ENOTDIR' ? 400 : 404);
  }
  const entries = await Promise.all(
    names.map(async (name) => {
      try {
        const st = await fs.promises.stat(path.join(dir, name));
        return { name, is_dir: st.isDirectory(), size: st.isFile() ? st.size : 0 };
      } catch {
        return null;
      }
    }),
  );
  const body = JSON.stringify(entries.filter((e) => e !== null));
  res.writeHead(200, {
    'Content-Type': 'application/json',
    'Content-Length': Buffer.byteLength(body),
    'Cache-Control': DATA_CACHE,
    'Access-Control-Allow-Origin': '*',
  });
  res.end(body);
}

/** An app file, from its Brotli copy (`<file>.br`) when the build has one. */
function sendApp(req: http.IncomingMessage, res: http.ServerResponse, file: string, log: (line: string) => void): void {
  const br = `${file}.br`;
  fs.stat(br, (err, st) => {
    if (err || !st.isFile()) return sendFile(req, res, file, APP_CACHE, false);
    const accepts = String(req.headers['accept-encoding'] ?? '');
    const encoding = /\bbr\b/.test(accepts) ? 'br' : /\bgzip\b/.test(accepts) ? 'gzip' : 'identity';
    log(`  ${path.basename(file)} as ${encoding} (accept-encoding: ${accepts || 'none'})`);
    const headers: http.OutgoingHttpHeaders = { 'Content-Type': typeOf(file), 'Cache-Control': APP_CACHE, Vary: 'Accept-Encoding' };
    if (encoding !== 'identity') headers['Content-Encoding'] = encoding;
    if (encoding === 'br') headers['Content-Length'] = st.size;
    res.writeHead(200, headers);
    if (req.method === 'HEAD') return void res.end();
    const source = fs.createReadStream(br);
    if (encoding === 'br') pipeline(source, res, dropOnError(res));
    else if (encoding === 'gzip') pipeline(source, zlib.createBrotliDecompress(), zlib.createGzip(), res, dropOnError(res));
    else pipeline(source, zlib.createBrotliDecompress(), res, dropOnError(res));
  });
}

/**
 * Starts the server on 127.0.0.1, on `preferredPort` when free (stable URLs let the webview
 * cache the app across sessions) or else any free port: `app/<id>/` serves `appDir`,
 * `t/<token>/fs/<id>/` the opened datasets' folders.
 */
export async function start(appDir: string, log: (line: string) => void = () => {}, preferredPort = 0): Promise<Server> {
  const app = path.resolve(appDir);
  const appPath = `app/${buildId(app)}/`;
  const token = crypto.randomBytes(16).toString('hex');
  const fsPrefix = `/t/${token}/fs/`;
  const roots: string[] = [];
  const srv = http.createServer((req, res) => {
    const url = new URL(req.url ?? '/', 'http://localhost');
    log(`${req.method} ${url.pathname} ${req.headers.range ?? ''}`);
    const area = url.pathname.startsWith(`/${appPath}`) ? 'app' : url.pathname.startsWith(fsPrefix) ? 'fs' : null;
    if (area === null) return status(res, 404);
    if (req.method === 'OPTIONS') {
      return status(res, 204, {
        'Access-Control-Allow-Origin': '*',
        'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS',
        'Access-Control-Allow-Headers': 'Range',
      });
    }
    if (req.method !== 'GET' && req.method !== 'HEAD') return status(res, 405);
    let parts: string[];
    try {
      parts = decodeURIComponent(url.pathname.slice(area === 'app' ? appPath.length + 1 : fsPrefix.length)).split('/');
    } catch {
      return status(res, 400);
    }
    const root = area === 'app' ? app : roots[Number(parts.shift())];
    const file = root === undefined ? null : inside(root, parts.join('/'));
    if (!file) return status(res, 403);
    if (area === 'app') sendApp(req, res, file, log);
    else if (url.searchParams.get('octant') === 'list') void sendListing(res, file);
    else sendFile(req, res, file, DATA_CACHE, true);
  });
  try {
    await listen(srv, preferredPort);
  } catch (err) {
    if (preferredPort === 0 || (err as NodeJS.ErrnoException).code !== 'EADDRINUSE') throw err;
    await listen(srv, 0);
  }
  const address = srv.address();
  if (address === null || typeof address === 'string') throw new Error('no TCP address');
  return {
    port: address.port,
    token,
    appPath,
    pathFor(fsPath: string): string {
      const dir = path.dirname(path.resolve(fsPath));
      let id = roots.indexOf(dir);
      if (id < 0) id = roots.push(dir) - 1;
      return `t/${token}/fs/${id}/${encodeURIComponent(path.basename(fsPath))}`;
    },
    close: () => srv.close(),
  };
}

function listen(srv: http.Server, port: number): Promise<void> {
  return new Promise((resolve, reject) => {
    const onError = (err: Error): void => {
      srv.off('listening', onListening);
      reject(err);
    };
    const onListening = (): void => {
      srv.off('error', onError);
      resolve();
    };
    srv.once('error', onError);
    srv.once('listening', onListening);
    srv.listen(port, '127.0.0.1');
  });
}
