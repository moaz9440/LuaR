const assert = require('node:assert/strict');
const Module = require('node:module');
const path = require('node:path');
const directory = process.argv[2];
let started, stopped, state;
let command = process.platform === 'win32' ? 'C:\\trusted tools\\luar.exe' : '/trusted tools/luar';
const errors = [];
const fake = {
    workspace: { getConfiguration: () => ({ get: () => command }), onDidChangeConfiguration: () => ({ dispose() {} }) },
    window: { showErrorMessage: (msg) => errors.push(msg), showInformationMessage() {} },
};
const old = Module._load;
Module._load = function (key, ...rest) {
    if (key === 'vscode') return fake;
    if (key === 'vscode-languageclient/node') return { LanguageClient: class {
        constructor(id, name, server, options) { state = { id, name, server, options }; }
        async start() { started = true; }
        async stop() { stopped = true; }
        isRunning() { return started && !stopped; }
    } };
    return old.call(this, key, ...rest);
};
(async () => {
    const extension = require(path.join(directory, 'extension.js'));
    const spec = require(path.join(directory, 'package.json'));
    assert.equal(spec.contributes.languages[0].extensions[0], '.luar');
    assert.equal(spec.capabilities.untrustedWorkspaces.supported, false);
    await extension.activate({ subscriptions: [] });
    assert.deepEqual(state.server, { command, args: ['lsp'] });
    assert.deepEqual(state.options.documentSelector, [{ scheme: 'file', language: 'luar' }]);
    assert.equal(started, true);
    await extension.deactivate();
    assert.equal(stopped, true);
    command = './relative/luar';
    await extension.activate({ subscriptions: [] });
    assert.equal(errors.length, 1);
    console.log('PASS packaged VS Code activation, trusted absolute command, document routing, and shutdown (mock client)');
})().catch(error => { console.error(error); process.exitCode = 1; });
