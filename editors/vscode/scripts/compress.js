// node scripts/compress.js <dir>: replaces each .wasm and .js file in <dir> by
// its Brotli copy (<name>.br). The server sends it as is, or decompressed for
// clients that do not take Brotli, so the .vsix carries one copy of each.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

function walk(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = path.join(dir, e.name);
    return e.isDirectory() ? walk(p) : [p];
  });
}

const dir = process.argv[2];
if (!dir) {
  console.error('usage: node scripts/compress.js <dir>');
  process.exit(1);
}
for (const file of walk(dir).filter((f) => /\.(wasm|js)$/.test(f))) {
  const raw = fs.readFileSync(file);
  const br = zlib.brotliCompressSync(raw, {
    params: {
      [zlib.constants.BROTLI_PARAM_QUALITY]: 11,
      [zlib.constants.BROTLI_PARAM_LGWIN]: 24,
      [zlib.constants.BROTLI_PARAM_SIZE_HINT]: raw.length,
    },
  });
  fs.writeFileSync(`${file}.br`, br);
  fs.unlinkSync(file);
  console.log(`${path.relative(dir, file)}: ${raw.length} -> ${br.length} bytes`);
}
