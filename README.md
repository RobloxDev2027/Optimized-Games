# Optimized Games 2.0.0 — Windows native rewrite (test release)

Rust, native Win32 controls, no embedded web browser, no OpenGL renderer. This is an engineering test release; performance goals are not verified measurements.

## Download / build
[Windows Actions builds](https://github.com/RobloxDev2027/Optimized-Games/actions). Select a successful Windows V2.0 run and download the x64 ZIP artifact. Extract and run Optimized-Games-v2.0.exe. The binary is unsigned. Windows 10/11 and MSVC runtime may be required.

```powershell
cargo test
cargo build --release
```

## Setup and review
- Steam manifests and registry-based library enumeration; optional extra Steam root. Enter an optional exact config file/directory and refresh. Session-only discovery cache, bounded search, explicit refresh.
- Enter CPU, GPU, RAM GiB, logical threads, VRAM GiB, FPS (30–240), or detect. Save preferences in LocalAppData/OptimizedGames/settings.json. Display mode and utilization are available in System snapshot; VRAM detection is NVIDIA-specific when nvidia-smi is installed.
- Ten profiles and eleven independent goals. Select one to eight files, check them, review exact old/new lines with explanations, copy manual guide. Overrides use Key=Value; Key2=Value and must correspond to selected adapter rules and conservative validated ranges.
- Close game, verify file ownership, accept cloud risk and confirm before apply. Process scan is best-effort for unknown executables and may miss processes with inaccessible paths; failure to query blocks writes. No process is killed. Preflight all files, apply per-file verified backups, persist last transaction, attempt rollback of completed files if another fails. Not a crash-atomic transaction; adjacent backups survive failures. History and last batch are local. Restore requires verification and refuses newer external edits.
- Supported write adapters: MWIII cod23 CST (main, MP/BR/SP), BO3 players/config.ini, Unreal GameUserSettings.ini known keys only. New COD files and other formats can be discovered; JSON/XML get read-only syntax inspection; VDF/other text read-only. No arbitrary remote rules or unsupported writes.
- Research uses PCGamingWiki and provides Steam community and web-search URLs; no autonomous scraping or automatic internet-sourced config writes. No game injection, registry changes, anti-cheat modifications, or system-wide tuning.

## Benchmark
Capture BEFORE and AFTER with Intel PresentMon separately (same game/scene/resolution/length/settings). Enter CSV path and exact executable (e.g. cod.exe), import BEFORE and AFTER, compare. Requires Application, ProcessID, SwapChainAddress, MsBetweenPresents columns; one process/swap chain only, optional MsCPUBusy/MsGPUBusy. Reports average presented FPS, slowest-1% and slowest-0.1% reciprocal mean frame time (0.1% requires 1000 frames), P99 interval and optional busy times. Not displayed FPS or input latency. Recommendations are signals, not guaranteed bottlenecks. Use repeat captures, then manually choose keep/restore. Live overlay and bundled capture are not included.
- [PresentMon capture documentation](https://github.com/GameTechDev/PresentMon/blob/main/README-CaptureApplication.md)
- [Native Windows GUI](https://docs.rs/native-windows-gui/1.0.13/native_windows_gui/)
- [MWIII community configuration guide](https://jordantbh.tv/cod/mw3/settings/pc/configuration/)

## Performance and limitations
The native UI replaces the previous egui/OpenGL stack; no periodic renderer or telemetry polling. Worker operations notify the event loop only on completion. Buffer caps, session caches and checksum-only undo limit retained allocations. Measure startup and working set on real Windows hardware. No automatic updater or remote rule download, integrated live overlay, exhaustive adapter coverage, or guaranteed FPS/RAM improvements. V2.0 is a test release, not a claim of feature-complete production readiness.

### V2 hardening pass
All batch backups are now prepared and verified before any config write. A persistent recovery journal and archive are written before the first replacement. Restore accepts unchanged original files during partial-transaction recovery, but rejects external edits. This is still not an OS-level crash-atomic transaction. Research automatically starts on an empty discovery result and is session cached; switching away from review clears approval. WDDM GPU engine/adapter memory snapshots are best-effort, not whole-GPU utilization. Added parser stress round trips and mixed-capture rejection tests.
