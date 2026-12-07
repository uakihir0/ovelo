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
launcher Activity lifecycle on a supervised worker; guest failures are recorded
under the app data/diagnostics area instead of taking down the host process.

## Current scope

This is a compatibility layer, not an emulator and not a certified Android
environment. In the current tree:

- Real APKs install and launch; guest dex code executes through an interpreter,
  with selected native/JNI libraries also loading and running.
- Guest Activities, Views, menus, dialogs, text input, SQLite/Room,
  `SharedPreferences`, intents, resources, themes, and layout inflation are
  modeled deeply enough for a growing set of real apps.
- Some Compose apps render and accept input, but composition timing,
  coroutine-driven state progression, and measure/render fidelity remain active
  work.
- GLES is a compatibility shim that can render selected libGDX/KorGE-style
  workloads through the CPU/2D pipeline. It is not a full EGL/GLES/Vulkan GPU
  stack.
- WebView is partial: simple content and host-backed overlays exist, but there
  is no general Chromium-compatible WebView.
- Camera, microphone, sensors, Bluetooth/NFC, telephony, DRM, Play Integrity,
  and most hardware-backed media paths are unavailable or deliberately silent
  in the current development environment. The dev VM used for the current
  probes has no audio hardware.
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
| `ovelo-dexrt` | DEX runtime/interpreter, object heap, exceptions, monitors, JNI bridge, Android/JDK compatibility surface |
| `ovelo-elf` | ARM64 ELF loading, relocations, and Bionic-compatible shims |
| `ovelo-jni` | JNI support types used by the runtime/native boundary |
| `ovelo-ui` | Text layout, CPU raster surface, GLES/EGL/Vulkan object-model shims |
| `ovelo-framework` | Host-modeled Android framework objects and services |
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

Requires a stable Rust toolchain on macOS. `ovelo-host` builds only on macOS
(`aarch64-apple-darwin`); most other crates are platform-independent.
