// Octant inside a webview: a full-bleed iframe on the extension's server,
// reached locally through `portMapping` and, remote, through the forwarded
// address from `asExternalUri`.
// Loading the app from the server, not `vscode-webview://`, keeps workers and
// `?src=` working as in a normal browser.
import * as vscode from 'vscode';
import { srcFor } from './icechunk';
import type { Server } from './server';

/**
 * Port the server tries first (`start`'s `preferredPort`): a stable port keeps the app's
 * URLs, and so the webview's cache, the same across sessions. The webview must use the
 * server's real port: `portMapping` does not remap the iframe's requests to another one.
 */
export const PREFERRED_PORT = 48217;

/** Base URL of `s` on the extension host. */
export function baseOf(s: Server): string {
  return `http://127.0.0.1:${s.port}/`;
}

/**
 * Base URL of `s` as seen from the user's machine. Remote, `asExternalUri` waits until the
 * port is forwarded (the iframe would otherwise load before the forward is up and stay
 * blank) and returns the local address it got, which may be another port.
 */
export async function externalBase(s: Server): Promise<string> {
  const ext = await vscode.env.asExternalUri(vscode.Uri.parse(baseOf(s)));
  return ext.toString(true).replace(/\/?$/, '/');
}

/** Octant's page on `base`, opening `fsPath` through `?src=`. */
export function pageUrl(s: Server, base: string, fsPath: string): string {
  const src = srcFor(base + s.pathFor(fsPath), fsPath);
  return `${base}${s.appPath}index.html?src=${encodeURIComponent(src)}`;
}

function html(base: string, url: string): string {
  return `<!DOCTYPE html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; frame-src ${new URL(base).origin}; style-src 'unsafe-inline';">
<style>html,body,iframe{margin:0;padding:0;border:0;width:100%;height:100%;overflow:hidden;display:block}</style>
</head><body><iframe src="${url}" allow="fullscreen; clipboard-read; clipboard-write"></iframe></body></html>`;
}

/** Shows `uri` (a file or folder on the extension host's disk) in `panel`. */
export async function render(panel: vscode.WebviewPanel, server: () => Promise<Server>, uri: vscode.Uri): Promise<void> {
  if (uri.scheme !== 'file') {
    void vscode.window.showErrorMessage(`Octant opens files on disk only, not ${uri.scheme}: URIs.`);
    return;
  }
  let s: Server;
  try {
    s = await server();
  } catch (err) {
    void vscode.window.showErrorMessage(`Octant could not start its file server: ${String(err)}`);
    return;
  }
  panel.webview.options = {
    enableScripts: true,
    portMapping: [{ webviewPort: s.port, extensionHostPort: s.port }],
  };
  const base = vscode.env.remoteName ? await externalBase(s) : baseOf(s);
  panel.webview.html = html(base, pageUrl(s, base, uri.fsPath));
}
