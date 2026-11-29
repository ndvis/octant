import * as path from 'path';
import * as vscode from 'vscode';
import { start, type Server } from './server';
import { externalBase, pageUrl, PREFERRED_PORT, render } from './webview';

/** Custom editors: default for formats nothing else opens, an option for the rest. */
const VIEW_TYPES = ['octant.viewer', 'octant.viewerOption'];
/** Extensions of `octant.viewerOption` (package.json); the rest open in `octant.viewer`. */
const OPTION_EXTS = new Set(['.h5', '.hdf5', '.mat', '.tif', '.tiff', '.geotif', '.geotiff']);

let server: Promise<Server> | undefined;

export function activate(ctx: vscode.ExtensionContext): void {
  const log = vscode.window.createOutputChannel('Octant', { log: true });
  ctx.subscriptions.push(log);
  // One lazy server per window; a failed start is retried on the next open.
  const getServer = (): Promise<Server> => {
    server ??= start(path.join(ctx.extensionPath, 'dist-web'), (line) => log.trace(line), PREFERRED_PORT).catch((err: unknown) => {
      server = undefined;
      log.error(`server failed to start: ${String(err)}`);
      throw err;
    });
    return server;
  };

  const provider: vscode.CustomReadonlyEditorProvider = {
    openCustomDocument: (uri) => ({ uri, dispose: () => {} }),
    resolveCustomEditor: (doc, panel) => render(panel, getServer, doc.uri),
  };
  for (const viewType of VIEW_TYPES) {
    ctx.subscriptions.push(
      vscode.window.registerCustomEditorProvider(viewType, provider, {
        webviewOptions: { retainContextWhenHidden: true },
      }),
    );
  }

  ctx.subscriptions.push(
    vscode.commands.registerCommand('octant.open', async (uri?: vscode.Uri) => {
      uri ??= (await vscode.window.showOpenDialog({ canSelectFolders: true, canSelectFiles: true, openLabel: 'Open in Octant' }))?.[0];
      if (!uri) return;
      // Files open in the custom editor (one tab per file, like a click); folders in a panel.
      if (!((await vscode.workspace.fs.stat(uri)).type & vscode.FileType.Directory)) {
        const viewType = OPTION_EXTS.has(path.extname(uri.fsPath).toLowerCase()) ? VIEW_TYPES[1] : VIEW_TYPES[0];
        await vscode.commands.executeCommand('vscode.openWith', uri, viewType);
        return;
      }
      const panel = vscode.window.createWebviewPanel('octant.folder', path.basename(uri.fsPath), vscode.ViewColumn.Active, {
        retainContextWhenHidden: true,
      });
      await render(panel, getServer, uri);
    }),
    vscode.commands.registerCommand('octant.openInBrowser', async (uri?: vscode.Uri) => {
      uri ??= (await vscode.window.showOpenDialog({ canSelectFolders: true, canSelectFiles: true, openLabel: 'Open in Browser' }))?.[0];
      if (!uri || uri.scheme !== 'file') return;
      const s = await getServer();
      // The forwarded port may differ from ours, so `?src=` must use the external base too.
      const base = await externalBase(s);
      await vscode.env.openExternal(vscode.Uri.parse(pageUrl(s, base, uri.fsPath), true));
    }),
  );
}

export async function deactivate(): Promise<void> {
  (await server?.catch(() => undefined))?.close();
}
