# Building and testing Nihime

Run these commands from the repository root. Packaging requires Python 3.9 or later to collect third-party notices. For document handling, see the [editing guide](editing.md).

## Run from source

Use a current stable Rust toolchain with edition 2024 support. `Cargo.lock` pins the renderer and the rjtd revision.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/document.jtd
cargo run --locked --release -- --blank
```

## Optional local rjtd checkout

The standard build already includes JTD saving. To test changes in a local rjtd checkout, pass the folder containing `crates/rjtd-model`. The helper copies the lockfile into a temporary build directory and overrides the three existing rjtd dependencies for that invocation. Use absolute paths for file arguments.

```sh
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd cargo run --locked -- --blank
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd scripts/build-macos.sh
scripts/with-local-rjtd.sh /path/to/rjtd/rjtd scripts/build-web.sh
```

Packages built with the helper go in `dist/local-rjtd/`. The helper changes the engine revision only. See [deferred JTD operations](development.md) for the editing features that still need format evidence.

## Platform builds

### macOS

```sh
./scripts/build-macos.sh
open dist/Nihime.app
```

The script builds for the current architecture and creates `dist/Nihime-macOS.zip`. The app is ad hoc signed for local use. It has no Developer ID signature or Apple notarization. The bundle includes an alternate Open With handler plus Quick Look preview and thumbnail extensions for JTD, JTT and JTTC. Finder registration and extension availability depend on macOS. The build does not set default applications. Some synced folders add Finder metadata. For a strict signature check, unpack the ZIP in an unsynced directory.

### Browser

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version '=0.2.131'
./scripts/build-web.sh
./scripts/preview-web.command
```

Set `WASM_BINDGEN` to use an existing matching CLI. Serve `dist/web` as a static site over HTTP. The preview command starts a Python 3 server bound to a free loopback port and opens the browser. Pass `--no-open` to print the URL only. Stop the preview with Ctrl+C.

### Linux and Windows

Build on the target OS. `./scripts/build-linux.sh` stages a portable tarball with desktop, MIME and icon files. The desktop entry expects `nihime` in PATH. `.\scripts\build-windows.ps1` creates a ZIP. In the extracted Windows folder, `.\FileTypes.ps1 Add` and `.\FileTypes.ps1 Remove` opt into or remove the current user's Open With entry. These scripts do not change the default application. The [desktop workflow](../.github/workflows/desktop.yml) builds and checks the archives on Windows and Linux. Run it manually on the release commit before tagging.

## Tests

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown -- -D warnings
node --test tests/web.cjs
```

The browser test expects a built `dist/web`, Node, Playwright and Chromium. For a local rjtd checkout, point `OPENJTD_WEB_DIR` at `dist/local-rjtd/web`. Set `CHROMIUM` to select the browser executable. It runs a temporary loopback server, simulates composition, and uses test doubles for the print panel and direct file writes. See [optional local checks](editing.md#optional-local-checks) for document fixtures and Quick Look.

## GitHub Pages

[Open Nihime](https://openjtd.github.io/nihime/) to run the published editor. Press **F1** for the deployed source revision, license and third-party notices.

The [web workflow](../.github/workflows/pages.yml) checks pushes and pull requests targeting `dev` and `main`. Only `main` in `OpenJTD/nihime` publishes `dist/web`. The separate `editor-lab` branch is excluded from push deployments. The site uses relative URLs under `/nihime/`, which is also the mount point used by the browser test.

Local web builds require Python 3 to collect license texts from the locked WebAssembly dependency tree. When updating wasm-bindgen, update the CLI version and Linux archive checksum in the workflow together.
