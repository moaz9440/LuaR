const vscode = require('vscode');
const { LanguageClient } = require('vscode-languageclient/node');
const path = require('node:path');
let client;

async function activate(context) {
    const command = vscode.workspace.getConfiguration('luar').get('compilerPath', 'luar').trim();
    if (!command || (command !== 'luar' && !path.isAbsolute(command))) {
        vscode.window.showErrorMessage('Set luar.compilerPath to an absolute path, or use luar on PATH.');
        return;
    }
    client = new LanguageClient('luar', 'LuaR', { command, args: ['lsp'] }, {
        documentSelector: [{ scheme: 'file', language: 'luar' }],
    });
    context.subscriptions.push(vscode.workspace.onDidChangeConfiguration(event => {
        if (event.affectsConfiguration('luar.compilerPath')) {
            vscode.window.showInformationMessage('Reload the VS Code window to use the new LuaR compiler path.');
        }
    }));
    try {
        await client.start();
    } catch (error) {
        vscode.window.showErrorMessage(`Could not start LuaR. Check luar.compilerPath, Python 3.8+, and the LuaR Output panel. ${error.message}`);
    }
}
async function deactivate() {
    if (client?.isRunning()) await client.stop();
}
module.exports = { activate, deactivate };
