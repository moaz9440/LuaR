const fs = require('node:fs/promises');
const os = require('node:os');
const { execFile } = require('node:child_process');
const exec = require('node:util').promisify(execFile);
const path = require('node:path');
const { downloadAndUnzipVSCode, runTests } = require('@vscode/test-electron');

async function main() {
    if (!process.argv[2] || !process.argv[3]) throw new Error('Usage: node test-desktop.cjs VSIX COMPILER');
    const [vsix, compiler] = process.argv.slice(2).map(p => path.resolve(p));
    await Promise.all([fs.access(vsix), fs.access(compiler)]);
    const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'luar-editor-'));
    try {
        const profile = path.join(temp, 'profile');
        const extensions = path.join(temp, 'extensions');
        const workspace = path.join(temp, 'workspace');
        const harness = path.join(temp, 'harness');
        await Promise.all([workspace, harness, path.join(profile, 'User')].map(dir => fs.mkdir(dir, { recursive: true })));
        await fs.writeFile(path.join(profile, 'User', 'settings.json'), JSON.stringify({
            'luar.compilerPath': compiler, 'telemetry.telemetryLevel': 'off', 'workbench.startupEditor': 'none',
        }));
        await fs.writeFile(path.join(harness, 'package.json'), JSON.stringify({
            name: 'luar-smoke-harness', publisher: 'luar-local', version: '0.0.0', engines: { vscode: '^1.85.0' },
        }));
        const test = path.join(harness, 'test.cjs');
        await fs.copyFile(path.join(__dirname, 'test-desktop-suite.cjs'), test);
        const version = '1.99.3';
        const vscodeExecutablePath = await downloadAndUnzipVSCode(version);
        const dirs = ['--user-data-dir', profile, '--extensions-dir', extensions];
        const cli = path.join(path.dirname(vscodeExecutablePath), 'resources', 'app', 'out', 'cli.js');
        const args = [...dirs, '--skip-welcome', '--skip-release-notes', '--disable-workspace-trust', workspace];
        await exec(vscodeExecutablePath, [cli, ...dirs, '--install-extension', vsix, '--force'], {
            env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' }, timeout: 60000, windowsHide: true,
        });
        if (process.platform === 'win32') {
            // Use native argument handling so paths with spaces aren't split by cmd.exe.
            const result = await exec(vscodeExecutablePath, [...args, '--disable-updates',
                `--extensionDevelopmentPath=${harness}`, `--extensionTestsPath=${test}`], { timeout: 90000 });
            process.stdout.write(result.stdout);
            await fs.access(path.join(workspace, '.luar-smoke-ok'));
            return;
        }
        await runTests({
            vscodeExecutablePath, extensionDevelopmentPath: harness, extensionTestsPath: test,
            launchArgs: [...args, '--disable-gpu'],
        });
    } finally {
        await fs.rm(temp, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
