# Optimized Games — V1.2.0

Experimental Windows x64 native Rust desktop application. No administrator privileges required for normal use. No browser runtime, game injection, registry edits, game executable patches, or downloaded configuration scripts.

## Test build

Open [GitHub Actions](https://github.com/RobloxDev2027/Optimized-Games/actions), select a successful **Windows V1.2** run and download the Windows x64 artifact. Extract the ZIP and run Optimized-Games-v1.2.exe. The executable is unsigned. If no successful build exists, use the source build below.

Requires Windows 10/11, a working OpenGL driver, Steam, and the Visual C++ runtime if not already installed.

## Source build

Install Rust stable and the Microsoft C++ Build Tools with Desktop development with C++. In the repository directory:

    cargo test
    cargo build --release

Output: target/release/optimized-games.exe.

## Workflow

1. Steam discovery reads the registry and libraryfolders.vdf, then appmanifest files in each library. No whole-drive scan. Optional manual Steam root supports nonstandard locations.
2. Open Settings. Detect CPU/GPU/RAM via Windows CIM or enter them manually. NVIDIA VRAM uses nvidia-smi when available; otherwise enter dedicated VRAM manually. Set logical threads and desired FPS.
3. Select the game and its configuration candidate. Discovery searches bounded game-related directories, Steam userdata, common Documents/OneDrive and AppData locations, and a few aliases.
4. Choose Performance, Balanced, or Quality. The hardware tier is a conservative heuristic, not a measured FPS prediction. Preview lists proposed changes.
5. Exit the game, confirm ownership of the selected file, apply with a timestamped adjacent backup. Restore the last in-session edit or manually copy the backup after exiting the game. External edits invalidate the preview/restore instead of being overwritten.
6. If no candidate is found, an online PCGamingWiki search starts automatically. Only the game title is sent. Results and possible paths are evidence, not executable instructions. Browser web search is available; use an exact local path to retry.

## Write adapter coverage

- Black Ops III (Steam AppID 311210): exact players/config.ini path; supported existing integer graphics values and FPS cap only.
- Unreal Engine GameUserSettings.ini: existing integer keys in [ScalabilityGroups] only; confirm the file belongs to the selected game. No arbitrary engine commands.
- Other INI, CST, TXT, VDF, CFG, XML, JSON and related files: discovery/research only. MWIII has a versioned CST adapter; CS2 remains discovery-only. Shared Call of Duty HQ manifests can represent multiple titles.
- UTF-8 text only; no new keys, no duplicate keys, no blind replacement, no save files, no game executable changes. No automatic config imports.

## Limitations

V1 does not benchmark games, guarantee FPS, enumerate every possible config location, persist hardware settings, or automatically scrape every website. Search API availability and game-specific path aliases vary. Close games before changing settings and beware Steam Cloud synchronization. Test on a noncritical game first. The adjacent backup survives app restarts. Windows CI tests run before building the release artifact.

## References

- PCGamingWiki API: https://www.pcgamingwiki.com/wiki/API
- BO3 config example: https://steamcommunity.com/app/311210/discussions/0/405693392908701310/
- Unreal scalability: https://dev.epicgames.com/documentation/unreal-engine/scalability-reference-for-unreal-engine
- eframe: https://docs.rs/eframe/0.31.1/eframe/


## V1.1 update
- MWIII / Call of Duty HQ: existing keys in options.4.cod23.cst and BR/MP/SP variants under players, using the numeric version suffix. Preview each file individually. No newer COD format support yet.
- Eleven independent goals with inline effects and tradeoffs. Three quick profiles. Goals unsupported by an adapter may have no effect. The color option chooses SDR sRGB only on supported MWIII settings; it is opt-in. Reflex requires NVIDIA hardware. No network tuning or guaranteed performance improvements.
- Configuration health reports matching, differing, and unavailable keys; missing keys are not inserted. No write or backup for an already-matching file. Unrecognized values and duplicate target keys stop the preview. Exact original bytes and comments are preserved outside selected values.
- Cached game-name filtering and virtualized visible rows reduce UI work for large libraries. Applying transfers the preview buffer instead of cloning it. First UI update timing is displayed; actual startup and working-set improvements still need Windows measurements.
- Sources: https://jordantbh.tv/cod/mw3/settings/pc/configuration/ and https://es.scribd.com/document/793380630/options-4-cod23 (community config example; actual versions vary).


## V1.2 — review workspace and diagnostics
- Separate Setup, Review & manual, and Research screens; longer explanations; target FPS on the setup screen.
- Review shows exact file, line number, original value, suggested value, reason and replacement line. Copy one line, the complete manual guide, or the file path; open the parent folder. Matching settings can be shown as well. Unsupported keys are never added. Manual instructions are a snapshot: recheck before editing, close the game, preserve encoding, and create your own backup.
- Disk-backed undo retains paths and SHA-256 digests, not the full configuration in memory. Both current and backup file digests are checked before restoring; newer edits are not overwritten. Reads are bounded to 2 MiB.
- Steam scanning begins after the first UI update; scan and file buffers are released when changing context. On-demand Windows memory counters show working set and private committed bytes in MiB. No forced trimming or polling. Driver and UI allocations remain; actual startup and RAM savings require a same-system comparison.
