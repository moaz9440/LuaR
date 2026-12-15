const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const vscode = require('vscode');

async function until(fn) {
    const until = Date.now() + 30000;
    while (Date.now() < until) {
        const value = await fn();
        if (value) return value;
        await new Promise(resolve => setTimeout(resolve, 250));
    }
    throw new Error('Timed out waiting for LuaR language server');
}

exports.run = async function () {
    const extension = vscode.extensions.getExtension('luar-local.luar-preview');
    assert.ok(extension, 'installed VSIX not found');
    const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, 'héllo smoke.luar');
    await fs.writeFile(uri.fsPath, 'local level = 1\nlevel = "bad"\n');
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.equal(doc.languageId, 'luar');
    await vscode.window.showTextDocument(doc);
    await extension.activate();
    await until(() => vscode.languages.getDiagnostics(uri).find(d =>
        d.source === 'luar' && d.range.start.line === 1 && d.range.start.character === 8 &&
        d.range.end.character === 13 && d.message.includes('mismatched types')));
    await until(async () => {
        const result = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', uri, new vscode.Position(1, 0));
        return result?.items.some(i => i.label === 'level' || i.label?.label === 'level');
    });
    await fs.writeFile(vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, '.luar-smoke-ok').fsPath, 'ok');
    console.log('PASS installed VSIX: real desktop activation, native compiler diagnostics, and completion');
};
