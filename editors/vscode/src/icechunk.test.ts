import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { test } from 'node:test';
import { srcFor } from './icechunk';

test('Icechunk repositories get icechunk+, other folders and files not', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'octant-icechunk-'));
  try {
    const v2 = path.join(dir, 'v2repo');
    fs.mkdirSync(v2);
    fs.writeFileSync(path.join(v2, 'repo'), '');
    const v1 = path.join(dir, 'v1repo');
    fs.mkdirSync(path.join(v1, 'refs', 'branch.main'), { recursive: true });
    fs.writeFileSync(path.join(v1, 'refs', 'branch.main', 'ref.json'), '{}');
    const zarr = path.join(dir, 'store.zarr');
    fs.mkdirSync(path.join(zarr, 'repo'), { recursive: true }); // a folder named repo is no mark
    fs.writeFileSync(path.join(zarr, 'zarr.json'), '{}');
    const file = path.join(dir, 'x.nc');
    fs.writeFileSync(file, '');

    assert.equal(srcFor('http://h/v2repo', v2), 'icechunk+http://h/v2repo');
    assert.equal(srcFor('http://h/v1repo', v1), 'icechunk+http://h/v1repo');
    assert.equal(srcFor('http://h/store.zarr', zarr), 'http://h/store.zarr');
    assert.equal(srcFor('http://h/x.nc', file), 'http://h/x.nc');
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});
