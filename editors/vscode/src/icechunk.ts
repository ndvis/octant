import * as fs from 'fs';
import * as path from 'path';

/** Files only an Icechunk repository holds (the marks Octant checks for local folders, `local/read.rs`). */
const MARKS = ['repo', path.join('refs', 'branch.main', 'ref.json')];

/** Whether the folder at `fsPath` is an Icechunk repository. */
export function isIcechunk(fsPath: string): boolean {
  return MARKS.some((mark) => fs.statSync(path.join(fsPath, mark), { throwIfNoEntry: false })?.isFile() ?? false);
}

/** `?src=` for `url`, the server's address of `fsPath`: Icechunk repositories need `icechunk+`, as their URL names no format. */
export function srcFor(url: string, fsPath: string): string {
  return isIcechunk(fsPath) ? `icechunk+${url}` : url;
}
