"""Cross-platform native smoke suite. Run after cargo build --release --locked."""
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
WINDOWS = os.name == 'nt'
SUFFIX = '.exe' if WINDOWS else ''
BIN = pathlib.Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / 'target' / 'release' / ('luar' + SUFFIX)


def invoke(cmd, cwd=ROOT, env=None):
    return subprocess.run(list(map(str, cmd)), cwd=cwd, env=env, capture_output=True,
                          text=True, encoding='utf-8', errors='replace', timeout=120)


def check(cmd, *, stdout=None, reject=None, cwd=ROOT, env=None):
    result = invoke(cmd, cwd, env)
    if reject is not None:
        ok = result.returncode != 0 and reject in result.stderr
    else:
        ok = result.returncode == 0 and (stdout is None or result.stdout.rstrip('\n') == stdout)
    if not ok:
        raise RuntimeError(f'{cmd!r}: status {result.returncode}\nstdout: {result.stdout}\nstderr: {result.stderr}')
    return result.stdout


def suite(work):
    hello = work / 'héllo world.luar'
    hello.write_text('print("Hello from LuaR!")\n', encoding='utf-8')
    expect = 'Hello from LuaR!'
    check([BIN, 'version'], stdout='luar 0.1.0')
    check([BIN, 'check', hello], cwd=work)
    check([BIN, 'run', hello], stdout=expect, cwd=work)
    check([BIN, 'run', ROOT / 'tests/fixtures/modules/entry.luar'], stdout='modules ok')
    check([BIN, 'check', ROOT / 'examples/03_strict.fail.luar'], reject='mismatched types')
    check([BIN, 'test'])
    print('PASS native version, paths with spaces and Unicode, check, run, imports, and fixtures', flush=True)

    host = next(line.split(': ', 1)[1] for line in check([os.getenv('RUSTC', 'rustc'), '-vV']).splitlines()
                if line.startswith('host: '))
    if WINDOWS and host != 'x86_64-pc-windows-msvc':
        raise RuntimeError(f'expected native Windows x64 MSVC toolchain, got {host}')
    workload = ROOT / 'examples/08_optimize.luar'
    for profile in ('debug', 'release'):
        check([BIN, 'build', '--' + profile, '--target', host, workload], cwd=work)
        exe = work / '.luar-build' / profile / ('08_optimize' + SUFFIX)
        check([exe], stdout='671627', cwd=work)
    check([BIN, 'build', '--emit=obj', hello], cwd=work)
    obj = work / '.luar-build' / 'debug' / ('héllo world.obj' if WINDOWS else 'héllo world.o')
    if not obj.is_file() or obj.stat().st_size == 0:
        raise RuntimeError('native object not produced')
    explicit = work / ('hello output' + SUFFIX)
    for _ in range(2):
        check([BIN, 'build', '-o', explicit, hello], cwd=work)
        check([explicit], stdout=expect)
    original = hello.read_bytes()
    check([BIN, 'build', '-o', hello.with_suffix('.LUAR'), hello], cwd=work, reject='may not overwrite')
    if hello.read_bytes() != original:
        raise RuntimeError('source output guard failed')
    check([BIN, 'clean'], cwd=work)
    managed = work / '.luar-build'
    if managed.exists() or not explicit.exists():
        raise RuntimeError('clean removed the wrong outputs')
    managed.mkdir()
    check([BIN, 'clean'], cwd=work, reject='refusing to remove')
    check([BIN, 'build', hello], cwd=work, reject='refusing to use')
    outside = work / 'preserve this'
    outside.mkdir()
    sentinel = outside / 'keep.txt'
    sentinel.write_text('hello', encoding='utf-8')
    managed.rmdir()
    (outside / '.luar-owned').write_bytes(b'LuaR build outputs\n')

    def link(path):
        if WINDOWS:
            ps = 'New-Item -ItemType Junction -Path $env:LUAR_LINK -Target $env:LUAR_DEST -ErrorAction Stop | Out-Null'
            check(['powershell.exe', '-NoProfile', '-NonInteractive', '-Command', ps],
                  env=dict(os.environ, LUAR_LINK=str(path), LUAR_DEST=str(outside)))
        else:
            path.symlink_to(outside, target_is_directory=True)

    def unlink(path):
        path.rmdir() if WINDOWS else path.unlink()

    link(managed)
    try:
        check([BIN, 'clean'], cwd=work, reject='refusing to remove')
        check([BIN, 'build', hello], cwd=work, reject='refusing to use')
    finally:
        unlink(managed)
    managed.mkdir()
    (managed / '.luar-owned').write_bytes(b'LuaR build outputs\n')
    profile_link = managed / 'debug'
    link(profile_link)
    try:
        check([BIN, 'build', hello], cwd=work, reject='linked or invalid build profile')
    finally:
        unlink(profile_link)
    if sentinel.read_text(encoding='utf-8') != 'hello' or set(p.name for p in outside.iterdir()) != {'keep.txt', '.luar-owned'}:
        raise RuntimeError('managed-directory link guard failed')
    print(f'PASS native {host} debug/release output, object, publish, and clean guards', flush=True)

    # The first run checks default discovery; the second explicitly selects Python.
    env = dict(os.environ)
    env.pop('LUAR_PYTHON', None)
    protocol = [sys.executable, ROOT / 'tools/test_lsp.py', BIN, work]
    for python in (None, sys.executable):
        if python:
            env['LUAR_PYTHON'] = python
        print(check(protocol, env=env), end='', flush=True)
    env['LUAR_PYTHON'] = str(work / 'no-such-python')
    check([BIN, 'lsp'], env=env, reject='cannot start LUAR_PYTHON')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='LuaR native ü ') as work:
        suite(pathlib.Path(work))
    print('All native smoke checks passed.')
