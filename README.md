# ovelo

Android app compatibility runtime for macOS on Apple Silicon.

Ovelo launches unmodified Android APKs in native macOS windows without booting
an Android guest OS and without a host JVM. Guest dex bytecode runs in a Rust
runtime and is connected to a host-modeled Android framework, UI, storage, and
input layer.

See [`docs/compat.md`](docs/compat.md) for the current real-APK compatibility
snapshot, [`docs/investigating.md`](docs/investigating.md) for investigation
methodology, and
[`docs/macos-android-compat-runtime-design.md`](docs/macos-android-compat-runtime-design.md)
for the current architecture note. The historical v0.1 design is archived under
`docs/archive/` and is not a statement of current capability.

## Usage

```sh
ovelo inspect  <apk> [--json]             # manifest/features/ABIs/dex inventory
ovelo install  <apk> [splits...] [--json] # verify signature, commit to store
ovelo run      <package>                  # launch the installed app in a window
ovelo diagnose <apk> [--json]             # compatibility report + ledger entry
ovelo gate     <binary|.app>              # sign/entitlements/notarization check
ovelo disas    <apk> <class> [method]     # disassemble dex bytecode
```

`install` verifies an APK Signature Scheme v2 block when one is present and
otherwise falls back to the v1/JAR signing chain. v3/v3.1 blocks are detected
for reporting but are not independently verified yet. Installed packages live
under `~/.ovelo/store/`. `run` merges the package's `classes*.dex` files into
one VM, runs startup initializers and `Application.onCreate`, then drives the
launcher Activity lifecycle on a supervised worker. Rust panics in that worker
are contained and recorded under the app data/diagnostics area, but this is not
strong process isolation: native guest libraries run in-process, and fatal
native calls such as `exit` or `abort` can still terminate the host.

## Current scope

This is a compatibility layer, not an emulator and not a certified Android
environment. In the current tree:

- Real APKs install and launch; guest dex code executes through an interpreter
  plus Cranelift AOT for eligible integer-typed methods, with selected
  native/JNI libraries also loading and running.
- Guest Activities, Views, menus, dialogs, text input, SQLite/Room,
  `SharedPreferences`, intents, resources, themes, and layout inflation are
  modeled deeply enough for a growing set of real apps.
- Some Compose apps render and accept input, but composition timing,
  coroutine-driven state progression, and measure/render fidelity remain active
  work.
- GL support is partial and split by path: dex-side GLES compatibility is
  interpreted/flattened through the CPU/2D pipeline, while selected native
  renderers can forward GL calls to macOS OpenGL through a CGL/FBO bridge.
  Neither path is a complete EGL/GLES/Vulkan implementation.
- WebView is partial: simple content and host-backed overlays exist, but there
  is no general Chromium-compatible WebView.
- Camera, microphone, sensors, Bluetooth/NFC, telephony, DRM, Play Integrity,
  and most hardware-backed media paths are unavailable, partial, or modeled as
  absent. In particular, `AudioRecord` currently returns valid silent input
  rather than capturing the host microphone.
- GMS-dependent apps, Flutter/Dart UI, heavy native engines, DRM/streaming,
  banking, and AAA games are out of scope for the current runtime.

Compatibility claims change quickly. Treat `docs/compat.md` as the current
orientation document and `docs/archive/` as historical evidence only.

## Workspace layout

| Crate | Role |
| --- | --- |
| `ovelo-error` | Shared error taxonomy (`PKG_SIGNATURE`, `DEX_UNSUPPORTED`, `ABI_SYMBOL`, `GPU_FEATURE`, `SERVICE_MISSING`, `POLICY_DENIED`, `HOST_CRASH`) |
| `ovelo-apk` | APK/ZIP inspection, binary manifest/resources, signature verification, install records |
| `ovelo-dex` | DEX format parsing, structural verification, and disassembly helpers |
| `ovelo-dexrt` | DEX runtime/interpreter plus Cranelift AOT, object heap, exceptions, monitors, active ELF loader/JNI bridge, Android/JDK compatibility surface |
| `ovelo-elf` | ARM64 ELF loader prototype present in the workspace; the active runtime loader currently lives in `ovelo-dexrt` |
| `ovelo-jni` | JNI support prototype present in the workspace; the active JNI bridge currently lives in `ovelo-dexrt` |
| `ovelo-ui` | Text layout, CPU raster surface, BufferQueue/window primitives; some EGL/Vulkan objects are prototype shims while active dex GL handling lives in `ovelo-dexrt` |
| `ovelo-framework` | Host-modeled Android framework objects, guest UI integration, and services used by the CLI/runtime |
| `ovelo-host` | macOS windowing, presentation, input/IME translation, `.app` launchers |
| `ovelo-cli` | `inspect` / `install` / `run` / `diagnose` / `gate` / `disas` CLI |

## Install / build

Tagged `v*` releases publish an ad-hoc-signed `Ovelo.app.zip` asset through
GitHub Releases. Because it is not notarized yet, building the CLI locally is
currently the most reliable way to run development builds.

```sh
cargo build --workspace
cargo test --workspace
```

Requires a stable Rust toolchain. The supported host integration and app-run
path target macOS on Apple Silicon. Some crates have non-macOS compile
fallbacks, but windowing/presentation and guest native-code execution are not
supported cross-platform runtime targets.
