"""Output-checked, process-level benchmark of the checked i64 arithmetic loop."""
import os
import pathlib
import platform
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
LIMIT = 10_000_000
MOD = 1_000_003
SUFFIX = '.exe' if os.name == 'nt' else ''
BIN = pathlib.Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / 'target' / 'release' / ('luar' + SUFFIX)
RUSTC = os.environ.get('RUSTC', 'rustc')
SAMPLES = 9


def timed(cmd):
    start = time.perf_counter()
    raw = subprocess.check_output(list(map(str, cmd)), cwd=ROOT, timeout=120)
    return time.perf_counter() - start, raw.decode('utf-8').strip()


def report(label, times):
    print(f'{label}: {len(times)} runs, median {statistics.median(times)*1000:.2f} ms, '
          f'min {min(times)*1000:.2f} ms, max {max(times)*1000:.2f} ms')


def run(work):
    lua, rust = (work / 'arithmetic.luar', work / 'arithmetic.rs')
    demo = (ROOT / 'examples' / '08_optimize.luar').read_text(encoding='utf-8')
    assert demo.count('workload(50000)') == 1
    lua.write_text(demo.replace('workload(50000)', f'workload({LIMIT})'), encoding='utf-8')
    rust.write_text(f'''fn main() {{
    let mut result = 0_i64;
    for i in 1_i64..={LIMIT} {{ result = (result + i * i) % {MOD}; }}
    println!("{{result}}");
}}\n''', encoding='utf-8')
    executables = {name: work / (name + SUFFIX) for name in ('LuaR', 'Rust')}
    build = {'LuaR': [BIN, 'build', '--release', '-o', executables['LuaR'], lua],
             'Rust': [RUSTC, '--edition=2021', '-C', 'overflow-checks=yes', '-C', 'opt-level=3',
                      '-C', 'debuginfo=0', rust, '-o', executables['Rust']]}
    expected = str((LIMIT * (LIMIT + 1) * (2 * LIMIT + 1) // 6) % MOD)
    print(f'OS: {platform.platform()}'); print(f'CPU: {platform.processor() or platform.machine()}')
    cpuinfo = pathlib.Path('/proc/cpuinfo')
    if cpuinfo.is_file():
        print(next((row for row in cpuinfo.read_text().splitlines() if row.startswith('model name')), ''))
    print(timed([RUSTC, '-vV'])[1])
    print(f'Checked i64 arithmetic; {LIMIT} iterations; expected stdout: {expected}')
    for cmd in build.values():
        print('Build:', [str(x) for x in cmd])
    for name, cmd in build.items():
        timed(cmd)  # warm up toolchain and process caches
        report(f'{name} build', [timed(cmd)[0] for _ in range(3)])
    results = {name: [] for name in build}
    for sample in range(SAMPLES + 1):
        names = list(build)
        if sample % 2:
            names.reverse()
        for name in names:
            dt, value = timed([executables[name]])
            if value != expected:
                raise RuntimeError(f'{name}: got {value!r}, expected {expected}')
            if sample:
                results[name].append(dt)
    for name, times in results.items():
        report(f'{name} execution (including launch)', times)
    print('PASS all executions matched; timings are workload- and host-specific.')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='luar-bench-') as folder:
        run(pathlib.Path(folder))
