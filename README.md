# Optimized Games 2.2.0 — Clean native Windows engine

Rust 1.89+ · Win32 desktop · Windows 10/11. No OpenGL or embedded browser. This is a test release.

## Download

Use the latest successful [Windows V2.2 CI build](https://github.com/RobloxDev2027/Optimized-Games/actions). Extract the ZIP and run Optimized-Games-v2.2.exe. Unsigned binary. Source build: cargo test, cargo build --release.

## Workflow

1. Scan Steam libraries from manifests. Select a game and one to eight configurations. EDIT = known write adapter; VIEW = read-only.
2. Detect hardware or enter CPU/GPU/RAM/threads/VRAM/FPS. Save preferences. Pick a profile and specific goals. Power efficiency caps the requested target at 60 FPS. Manual starts with no enabled goals. Adaptive starts with a conservative profile; compare captures to select further goals yourself.
3. Check/review. Inspect exact old and new values, source lines, explanation, missing keys and file paths. Copy the manual guide if editing yourself. Override selected supported settings with Key=Value; Key2=Value.
4. Close the game, verify ownership and Steam Cloud risk, then apply. Review holds SHA-256 hashes rather than whole file buffers; apply rebuilds and verifies the exact original and proposed bytes before writing. Every backup and recovery journal is prepared before writes. Partial failure attempts verified rollback. Restore the last batch only if hashes still match. Adjacent backups and archived records remain. This is not a crash-atomic OS transaction.
5. Benchmark: import a PresentMon CSV or enter the path of an official trusted PresentMon console EXE in the same field and click Capture BEFORE/AFTER. Specify the exact target executable. Capture delays 5 seconds, runs 30 seconds, uses v1 metrics; only that capture child can be stopped on timeout. Requires a compatible PresentMon version and ETW permissions; no injected overlay. CSV import supports Application, ProcessID, SwapChainAddress, MsBetweenPresents and optional busy times. Single stream, 100+ valid frames, 0.1% low requires 1000+. Compare repeat captures from identical scenes. Recommendations are signals, not causal proof.
6. System snapshot: CPU, RAM, WDDM engine/adapter memory and NVIDIA counters if available, app working set/private commitment. Check release queries the official GitHub latest-release endpoint and provides the release and CI URLs. No automatic binary installation.

## Coverage and limits

MWIII cod23 CST, BO3 players/config.ini, Unreal GameUserSettings.ini are the supported write adapters. Newer COD, VDF, JSON, XML, TXT and other formats can be discovered or inspected read-only; unknown game keys are never guessed. PCGamingWiki lookup plus Steam community and web search links are research only. No registry edits, process injection, OS tweaks or automatic downloaded rules. Hardware classification remains heuristic; AMD/Intel VRAM may require manual entry. Live overlay, full automatic adaptive tuning and automatic verified updates are not yet complete. No guarantee of FPS or RAM improvement.

## Architecture

- core.rs: adapter rules, parser, audit models and validation.
- core/discovery.rs: bounded Steam/game file discovery.
- core/hardware.rs: hardware queries and memory counters.
- core/storage.rs: bounded IO, backup hashes, replacement and recovery.
- core/research.rs: bounded online lookup.
- engine/settings.rs: profiles, preferences and single-instance OS file lock.
- engine/review.rs: compact multi-file review and read-only format inspection.
- engine/transactions.rs: process checks, journal, backup and restore.
- engine/benchmark.rs: streamed CSV parsing, comparison, optional timed capture.
- engine/diagnostics.rs and engine/research.rs: on-demand snapshots and research/update status.
- native.rs: Windows controls and event handling.

Previous preferences/backups retain their paths and formats. No V1 renderer or alternate legacy execution path. Measure idle RAM, startup and game performance on actual Windows hardware.

References: https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md · https://doc.rust-lang.org/std/fs/struct.File.html · https://docs.rs/native-windows-gui/1.0.13/native_windows_gui/

## V2.1.1 maintenance
Node 24 Actions: checkout v7.0.1 and upload-artifact v7.0.2 pinned by commit. CI resolves dependencies once and uses the same lockfile for tests and release; the lockfile is included with the build, not committed yet. Build checksum and Rust version are included. Pending transactions block later applies until restored, corrupt journals block writes, and a second process check runs before replacement. Existing completed journals deserialize with pending=false. Discovery rejects malformed manifest IDs, unsafe Windows directory names and duplicate traversal. Stale reviews and power-cap overrides are regression tested. No claim that every possible bug is fixed.

## V2.2 Infinite Warfare (partial adapter)
Steam AppID 292730, exact install-relative players2/config_mp.cfg only. Numeric setcl parser preserves unrelated lines, BOM and CRLF. Community-documented tessellation (-463063685, 1_Near/2_All) and high-quality depth of field (-455519957, 0/1); optional GPU-workload-only anti-aliasing reduction (-1934945552, observed Filmic SMAA T2x and None), omitted if clarity is selected. No guesses for unknown IDs or FPS unlock. Resolution, refresh rate, mouse, hardware IDs and other settings remain unchanged. Unsupported values block preview. Report distinguishes unsupported/unverified, partial match, profile match and proposed changes. Sources: https://steamcommunity.com/app/292730/discussions/0/276237094317379380/?ctp=5 and https://www.pcgamingwiki.com/wiki/Talk:Call_of_Duty:_Infinite_Warfare. Community mapping only; validate in-game after applying. No full IW7 optimization claim.
