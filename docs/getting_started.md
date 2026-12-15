# Install and run LuaR 0.1.0

## Linux x86-64 (verified)

Install Rust and Cargo 1.75 or newer, a host C linker (`cc`), and Python 3.8+ for editor features. Bash and GNU binutils are required for the full Linux verifier. Extract the archive into an empty directory using `cpio -id --no-absolute-filenames < /path/to/LuaR-progress-20261215.cpio` and enter `LuaR`.

```sh
cargo build --release --locked
./target/release/luar run examples/01_hello.luar
cargo test --locked
tools/verify.sh
python3 tools/verify_native.py
```

The included `dist/linux-x86_64/luar` was built with glibc 2.39. If it doesn't run on your distribution, build from source. To install on your PATH, run `cargo install --path . --locked`. All binaries still invoke an installed `rustc`; set `RUSTC` to its executable if it's not on PATH.

## Windows 10/11 x86-64 (candidate; native execution not yet verified)

The intended host is `x86_64-pc-windows-msvc`, not WSL. Install the Visual Studio 2022 Build Tools workload **Desktop development with C++**, including the MSVC x64 toolset and a Windows SDK. Install Rust with rustup, and Python 3.8+ (a current version with `py -3` or `python.exe` available is preferred). Reopen PowerShell to pick up PATH changes. The archive is uncompressed `newc` CPIO: use a current Windows 7-Zip build (`7z x .\LuaR-progress-20261215.cpio` with `7z.exe` on PATH) and then enter the `LuaR` directory. There is no packaged Windows compiler.

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustc -vV
cargo test --locked
cargo build --release --locked
.\target\release\luar.exe check examples\01_hello.luar
.\target\release\luar.exe run examples\01_hello.luar
.\target\release\luar.exe build --release examples\01_hello.luar
& .\.luar-build\release\01_hello.exe
.\target\release\luar.exe test
python tools\verify_native.py
cargo install --path . --locked
```

`rustc -vV` should report `host: x86_64-pc-windows-msvc`. If the linker cannot be located, try the **Developer PowerShell for VS 2022** and check the installed workload. For results comparable to the CI job, use `rustup override set 1.75.0-x86_64-pc-windows-msvc` in the project (remove the override with `rustup override unset`). Do not interpret the Linux-hosted Windows target check as a Windows run result.

Default Windows artifacts use `.exe` for executables and `.obj` for object files; include `.exe` yourself when setting `-o`. Linux default object files use `.o`. Both hosts default to `.luar-build/debug` or `.luar-build/release`. `luar clean` only removes a marked project-local directory; links and junctions are not valid managed output locations. These guards are for ordinary projects, not a sandbox for untrusted workspaces. An explicit `--target` needs matching Rust libraries and linker/SDK; runnable non-host executables are outside this verification. MSVC debug PDB publication is not supported by the current driver.

## Visual Studio Code

Use a local, trusted desktop VS Code window (extension manifest requires 1.85 or later; smoke tested on Linux with 1.99.3). Use **Extensions: Install from VSIX…** and select `dist/luar-preview-0.1.0.vsix`. Run `luar version` in the integrated terminal. If the compiler isn't on PATH, set the machine-level user setting `luar.compilerPath` to its absolute path (`/home/you/.cargo/bin/luar` on Linux, `C:\Users\you\.cargo\bin\luar.exe` on Windows), then reload the window. Open a `.luar` file to enable highlighting, compiler diagnostics, completion, formatting, and same-document lexical hover/definition. For runtime output use `luar run examples/01_hello.luar` in the terminal.

If highlighting works but diagnostics do not, inspect **View → Output → LuaR** and check that `rustc` and Python are available on the extension host. Linux defaults to `python3`; Windows tries `py -3` and then `python` when the launcher is absent. `LUAR_PYTHON` overrides this with a Python executable path, not a command line. Start or restart VS Code with that environment variable if needed. The server needs write access to the source directory for short-lived validation copies that preserve sibling imports. Semantic rename, inferred-type hover, UNC-file URIs and a VS Code debugger are not included.

To rebuild the VSIX (Node.js 22 recommended): `cd editors/vscode`, `npm ci`, `npm run package -- -o ../../dist/luar-preview-0.1.0.vsix`. From the project root the real desktop test is `node editors/vscode/test-desktop.cjs dist/luar-preview-0.1.0.vsix target/release/luar.exe` on Windows (use `target/release/luar` on Linux, optionally under `xvfb-run -a`). It installs into a temporary profile and does not modify the normal editor profile.
