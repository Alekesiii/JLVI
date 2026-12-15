# Changelog

## JLVI 0.6.3 — changes since 0.6.2

### In short

- **vodka v0.7.5.** JLVI now builds on vodka v0.7.5 (which contains v0.7.4) instead of v0.7.3: the falling rain fix, an optional Rain Fix, a reworked Reflex 2 Frame Warp (off), CPU, streaming, ray-tracing and audio work, hardening adapted from Beer-by-Foxhound, Japanese, and the DLSS 5 25% preset, with every JLVI fix kept.
- **Your shader cache is kept.** Neither the shader translator nor the shader cache key changes from 0.6.2: no shader is translated again and cached pipelines are reused. Only the warm pipeline list is refreshed once on the first start, because the program changed.
- **vodka-rdna v1.4.1-pre.1 and pre.2 (layer side).** Long-run card memory telemetry, XeSS extras for Intel Arc, a diagnostic mode with minidumps (off), script hooks (supported, empty list), and AMD-only FSR fixes. On an NVIDIA card, every new path is off.
- **Defaults unchanged.** The four settings turned on in 0.6.2 stay on. Rain Fix, Frame Warp, Neural Rendering and the diagnostic mode stay off. `LARP_RT_DEFER_UNMAP` stays `never`.

### vodka v0.7.4 and v0.7.5 merged

JLVI 0.6.3 contains vodka v0.7.5 in full (`926b76c`, with v0.7.4), merged into JLVI 0.6.2 (`f6e78c8`). Every JLVI fix is still present: the signature check (exact strings in `crates/` and `apps/`) finds 26 of 26. Ray-tracing tiles are still never unmapped while their buffer lives (`LARP_RT_DEFER_UNMAP`, default `never`). vodka's full list of changes and contributors is kept in `CHANGELOG.md`. In short, v0.7.4 and v0.7.5 bring this to the layer:

- **Falling rain.** Rain streaks that were missing on promoted shaders are back. The copies of GPU-written weather particle counters in `HostList::card_srv_padded()` and `HostList::card_constants_at()` are now ordered by scoped enhanced barriers, and raw views of typed buffers are handled in `draw.rs`.
- **Rain Fix (optional, off).** `LARP_RAIN_FIX=1` keeps rain falling with non-mission wet weather presets, and missions and cutscenes keep their own weather. It can be changed live in F10 ("Rain Fix override", which by default follows the variable). Ported by vodka from skuza-oss/vodka [#2326](https://github.com/skuza-oss/vodka/pull/2326), originally #1652.
- **Reflex 2 Frame Warp (experimental, off).** vodka adds adaptive controller and mouse prediction, pairing with DLSS Frame Generation, an exact status in F9 and F10, and a reach setting, all adapted from [tomk134/vodka-fw](https://github.com/tomk134/vodka-fw). "Reflex 2 Frame Warp" and "Frame Warp reach" (1.0° to 4.0°, default 1.9°, `LARP_FRAME_WARP_MAX_DEG`) now appear in F10, in JLVI's own overlay style. Frame Warp works only once you turn it on and supply NVIDIA's `nvngx_latewarp.dll` (in `dlss\` or `streamline\`). JLVI does not ship this DLL. `scripts\get-runtimes.ps1 -Components DLSSLATEWARP` can fetch NVIDIA's signed copy, but only when you ask for it, and it is not in the default list.
- **CPU and command recording.** Command-list state is lock-free and translation is dispatched directly. List counters are sharded and barrier groups live on the stack. A promoted-stage cache is added, along with a yielding record-read spin (larpcity #1419), lock-free host heap bitsets (larpcity #888) and a replay fast path. Render phases are scheduled by dynamic longest-first popping. Lighting and phase 11 are split, and the critical-path render phases get a priority boost (`LARP_LPT_DYNAMIC_POP`, `LARP_RT_PHASE_BOOST` and `LARP_SUBRENDER_BOOST_PRIORITY`, all on; each says its state in the log). Most of this is adapted from larp-more-better and cuddlyblanket/larp-frontier. Release builds use one code generation unit.
- **Streaming.** The streamed textures' late reads now run on a pool of readers, one per texture address. A read the layer releases while it is being read is cancelled, and the drain and the readers keep a texture's reads in order. JLVI's `LARP_UPLOAD_UNRESERVE` (larpcity #3732, on) now rests on this: a cancelled read gives its upload bytes back. Other streaming changes:
  - DirectStorage fixes worker starvation, shards its index, skips the CRC32 above its cap, and adjusts the priority of its leading workers.
  - The DirectStorage staging floor now follows the PC's memory on every card (64 MiB from 14 GiB, 96 MiB from 20 GiB). With `LARP_ADAPTIVE_IO` (on AMD by default), vodka-rdna's larger floor applies.
  - The stream pager yields on refusal and keeps a bounded pool of warm pages.
- **Memory and ray tracing.** Each kind of heap now has its own lock. Title views use a sequence lock. Ray-tracing heap structures are read in one pass with a small live cache and batched publishing, and the watch table is a three-level radix tree.
- **Audio.** Audio no longer crackles on 8-core/16-thread processors. The XMA heap is shared-read, the XApu slots are lock-free, and an AVX2 XMA FFT gives bit-exact results. Opus workers scale with the processor. EcoQoS throttling is disabled by default (`LARP_DISABLE_ECOQOS=0` to opt out), and the mixer keeps its timer opt-out when it falls back.
- **Hardening adapted from [Beer-by-Foxhound](https://github.com/readmet3xt-lab/Beer-by-Foxhound) (GPL-3.0-or-later).**
  - Alt+Enter fullscreen hardening and recovery.
  - A 5120×2160 lighting split.
  - The controller View + Menu chord to open F10.
  - Process and system memory figures (`ram_mb`, `committed_mb`, `pc_ram_free_mb`, `pc_commit_free_mb`) in the 30-second card memory summary.
  - Named camera-hook crash logging.
  - `settings.ini` and `bindings.ini` writes retried when an antivirus holds the file.
  - A skipped-shader breakdown in `prepare-shaders`.
- **Controls.** Gym clicks are now told apart from safe drilling (adapted from @Strykus, #1084). The `V` binding is now described as Map / View.
- **DLSS 5 Neural Rendering.** A 25% model resolution is added and workstation RTX cards are supported (#2255). It stays off by default.

Where vodka and JLVI differ, JLVI chooses:

- **Ray-tracing post-build size copies.** vodka v0.7.4 scopes the barrier after these copies to the buffers copied into. JLVI keeps the global barrier of vodka v0.7.3 and JLVI 0.6.2, which its map-loss validation ran with, because title memory is placed and may alias. Every other scoped barrier of vodka v0.7.4 is taken.
- **`LARP_HEAP_DIRECT`.** JLVI keeps its default: on with an AMD card, off on any other. vodka now has it off everywhere, so on an NVIDIA card the result is the same.
- **Upload heap growth.** JLVI's `LARP_UPLOAD_GROWTH_GATE` (off) and its own heap take are kept on top of vodka's per-kind locks.
- **Thread priority.** The relay threads no longer lower a thread that is already above normal, such as one raised by `LARP_RECORD_PRIORITY`. `LARP_THIN_PRIORITY` accepts JLVI's `highest` and vodka's new `normal-unthrottled`.
- **DirectStorage worker panics.** JLVI's guard is kept: a request whose worker panics fails, the worker lives on (MiniXS #628), and vodka's adaptive worker priority is applied around it.
- **AMD Anti-Lag 2** stays out of F10, as in JLVI 0.6.0. Frame Warp and its reach are listed in F10, as in vodka.

### Ported from vodka-rdna v1.4.1-pre.1 and pre.2 (layer side)

From [VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna) (GPL-3.0-or-later) `9cd83d0` (v1.4.1-pre.1) and `20b03d5` (v1.4.1-pre.2), by VGLALALA (@ddxsuperman). Each commit names its source. These ports change no translation, no translator source and no shader cache key on any card, and no file of `larp-shader` is touched. The new variables are runtime-only for the warm pipeline list.

- **Card memory summary, long-run fields.** `placed_textures`, `placed_hosted`, `placed_hosted_mb`, `idle_lists`, `pooled_allocators` and `loose_windows` are added beside the figures vodka v0.7.4 added. No field is reported twice.
- **XeSS extras (`LARP_XESS_EXTRAS`, Intel Arc, experimental).** XeSS gets three additions:
  - the title's reactive mask, used as XeSS's responsive mask;
  - the Ultra Quality Plus preset (up to 1.35×);
  - the layer's sharpening, applied after XeSS.

  When the variable is unset, the extras are on with an Intel adapter and off on any other, so XeSS on NVIDIA is the same as in 0.6.2. `1` or `0` decides on any card.
- **Diagnostic mode (`LARP_DIAGNOSTIC`, off).** When on, the log becomes more detailed (`info,larp=debug`, with thread and source line). A crash report then names the thread and lists the modules loaded outside System32, and a minidump (`MiniDumpWriteDump`) is written to `LARP_CRASH_DUMP_DIR`, or beside the crash log if that is not set. `LARP_CRASH_LOG` receives panics that happen before the title's crash log exists. When off, the log and the reports are the same as in 0.6.2.
- **Script hooks (`LARP_SCRIPT_HOOKS`, supported, empty).**
  - The variable takes a `;`-separated list of absolute paths of `.dll` or `.asi` files, each in its own folder.
  - Each file is loaded with `LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH)`, so the DLLs beside it resolve from its own folder.
  - Only the listed files load, and no folder is searched. If the variable is unset or empty, nothing loads and nothing is logged; a test checks this.
  - The `mods` folder still loads only with `LARP_MODS=1`. `LARP_NO_MODS=1`, which JLVI's launcher always sets, turns off the `mods` folder only; the listed hooks still load.
- **FSR.** `LARP_FSR_VERSION` (for example `3.1` or `4.0`) pins the FidelityFX upscaler version; unset, the newest available is used as before. On AMD cards only, the upscaler's resources, aliased copies included, are resolved before the title's transitions.
- **`LARP_KEEP_SRV_LAYOUT=1` (off; for trials on AMD only).** The title's shader-resource layout is kept on the host, which preserves DCC/HTILE compression, and the layer's in-list copies set their reads around it.
- **Already in JLVI, not ported again:**
  - an explicit `LARP_MIP_BIAS` is never added on top of a DLSS bias;
  - the RX 7600M XT (`0x73F0`) counts as RDNA 3;
  - `LARP_HEAP_NONUNIFORM` applies to RDNA 2 only;
  - the face-rig guard applies to AMD under Wine only;
  - the owned-copy slab changes.
- **Not ported:**
  - the four-copy HUD-less ring of the FSR frame-generation proxy, because JLVI has no such proxy path;
  - the deferred swap of the bottom-level structures an in-place top-level rebuild holds, because it touches ray-tracing lifetimes, the area of the map-loss fix, and needs a measured change of its own;
  - the Chinese F10 texts;
  - vodka-rdna's launcher defaults (`lazy_pipelines` on, a `pipeline_workers` setting). The layer's defaults are unchanged.

### Settings

All settings that were on by default in 0.6.2 are still on: `LARP_RECORD_PRIORITY`, `LARP_MIPS_UPLOAD_STREAM`, `LARP_RESIDENCY_PRIORITY` and `LARP_TEXTURE_AT_CACHE`. vodka v0.7.4 has its own versions of `LARP_RECORD_PRIORITY` and `LARP_TEXTURE_AT_CACHE`, which it leaves off; JLVI keeps them on. `0` (or `off`) turns each one off.

These stay off unless you turn them on: `LARP_RAIN_FIX`, Reflex 2 Frame Warp (`frame_warp` in `settings.ini` or F10), DLSS 5 Neural Rendering, `LARP_THIN_PRIORITY=highest`, `LARP_DIAGNOSTIC`, `LARP_KEEP_SRV_LAYOUT` and `LARP_FSR_VERSION`. `LARP_XESS_EXTRAS` is on only with an Intel adapter. `LARP_SCRIPT_HOOKS` loads nothing unless you give it a list.

### Not taken

As in earlier JLVI versions, vodka's and vodka-rdna's launchers (with their runtime downloads and updaters), the Linux launcher and the packaging are not taken. `jlvi.exe` still has no updater, no telemetry and no network code of its own.

### Credits

skuza and every vodka v0.7.4 and v0.7.5 contributor named above and in vodka's `CHANGELOG.md`; tomk134 (vodka-fw); the Beer-by-Foxhound authors; @Strykus; VGLALALA (@ddxsuperman) and the vodka-rdna contributors; and the larpcity, larp-more-better, larp-frontier, MiniXS, larp-amd and Revive authors they credit.

## JLVI — changes from vodka

JLVI started from vodka v0.5.5 (commit `8c65543`) and has merged vodka v0.6.0 (`88d765f`, see [vodka v0.6.0 merged](#vodka-v060-merged)), then v0.6.1 and v0.6.3 (`a3afc7a`, `b419376`, see [vodka v0.6.1 to v0.6.3 merged](#vodka-v061-to-v063-merged)), then v0.7.0 (`ad61e45`), then v0.7.1 (`0585b40`), then v0.7.3 (`8ae22b0`, which contains v0.7.2). Version 0.1.0 in `Cargo.toml`; no JLVI release has been published yet. This entry lists what JLVI changes; the vodka history it builds on follows below, unchanged except for removed links.

Every port names its source commit in its own commit message. The gains reported upstream were measured on other PCs: JLVI states none of them as its own, and each change is meant to be measured on your PC, one at a time.

### Identity and safety

- **New identity:** the program is now `jlvi.exe` (the Cargo package stays `larp`), its build marker `JLVI-BUILD-ID`, the release folder and archive `dist\jlvi-win64` and `jlvi-win64.zip`.
- **No vodka launcher:** `launcher\` (vodka's Tauri launcher with its automatic updates and update mirror) is not part of JLVI, nor is `scripts\publish-mirror.ps1`. JLVI's own launcher lives in a separate repository and never updates itself.
- **No automatic updates, no network access by JLVI itself:** `jlvi.exe` has no network code of its own (no updates, no telemetry); the title under it reaches loopback only (`larp-hle` `net.rs`). The optional `scripts\get-runtimes.ps1`, run by hand, is the only part that downloads anything (pinned SHA-256 digests).
- **No mods by default:** the `mods` folder is loaded only with `LARP_MODS=1` (vodka loaded it unless `LARP_NO_MODS=1`, which still turns it off).
- **README:** in English, with a French translation (`README.fr.md`), JLVI's safety rules, the switches JLVI adds and full credits.

### Ported from larpcity

- **Heap pass:** recording threads claim the heap pass's frame before `WHOLE_PASS` instead of blocking on it (larpcity `7605b88d`, #5664).
- **Object detail distance held:** the title's LOD start-up overwrote the world LOD scale that `lod_scale` writes; the value is now put back every frame, and the log says so (at most 16 lines). Adapted to vodka's `lod_scale` key and to its `draw_scale`, which may scale the value written (larpcity `58a733cb`, `68ea643b`; #1937, #4079).
- **`insertq` runs natively:** on a processor without SSE4a, each `insertq` with immediates was an illegal-instruction exception. Where one first faults, it now becomes a call to SSE2 code doing the same work; `LARP_PATCH_INSERTQ=0` emulates every execution as before (larpcity `d540178c`, `db509d57`; #5559, #5616).
- **`monitorx`/`mwaitx` patched in place** where they fault, alongside vodka's fence-wait detour; exceptions are counted by kind (`clzero`, `monitorx`, `mwaitx`, `clwb`, `insertq`, `extrq`, `rdpid`, `rdpru`) on an info line from 1024 on; `LARP_PATCH_WAITS=0` emulates each time (larpcity `491a9eb2`, #4581).
- **The 15-byte `clzero` loop runs natively (JLVI):** the title's other zeroing loop (`mov rax, cur; add cur, 40h; clzero; cmp cur, end; jb`), which took one exception per 64-byte line, is emulated whole in one exception and, where it first faults, becomes a call to a thunk without `clzero` that keeps every register and flag the loop keeps; `LARP_PATCH_NATIVE=0` leaves it to emulation. `thunk_for` tells the pass at load what each console instruction of the title becomes.
- **No rewrite of title code while it runs, by default (JLVI):** once the pass at load rewrote the sites (from a scan or the saved list), a site that still faults is only emulated, never rewritten in play; `LARP_PATCH_AT_RUNTIME=1` rewrites at the first fault as before, and `LARP_NATIVE_EAGER=0` brings that back too. The `native:` line says `runtime_patch=on|off`.
- **Rewrites of running code made safe (JLVI, natif-verif):** a thread that faulted on an `insertq` while another replaced it could read a mix of old and new bytes that still decoded as an `insertq` with other immediates and emulate it (silent corruption of the destination); the handler now resumes any thread whose site is marked as being replaced, whatever its bytes decode to. A site rewritten in place while other threads run it is written in three steps (an `int3` over its first byte, the rest, then the first byte, every core serialized between them with `FlushProcessWriteBuffers`), a thread stopped on that `int3` resumed on the new bytes. The layer's instructions and thunks checked against reference models written from AMD's manuals (`console_insn/verif.rs`).
- **The `native:` line (JLVI):** every illegal-instruction exception the vectored handler resolves is counted, by instruction (`insertq`, `extrq`, `movntss`, `movntsd`, `clzero`, `monitorx`, `mwaitx`, `clwb`, `rdpid`, `rdpru`, `other`) and by site (RVA in the game's executable, a fixed table of 256 sites keeping the most frequent), without a lock or an allocation; an info line every 5 s and one at the end of the game give the rate, the hottest sites and the sites rewritten at load or at first use. `LARP_NATIVE_STATS=0` stops the lines.
- **Console instructions rewritten at load** (JLVI, natif-chargement): on a processor that lacks them, the sites of `insertq`, `extrq` (immediate forms), `monitorx`, `mwaitx`, `clwb` and the 15-byte `clzero` loop are found before the title runs, by following its code from the functions its `.pdata` declares (and the leaf functions they call), and rewritten at once, so that they never raise an exception, not even the first time (`insertq`, the waits and the 15-byte loop with natif-instructions' native forms and thunks, the ones the handler of the first fault places; the two `insertq` that cross 16 bytes, which no compare-exchange covers, included); an ambiguous site, one only a doubtful path reaches, or one with no native form stays with the handler of the first execution. The list of sites is kept per executable (by SHA-256) in the cache and used at the next starts without scanning, each site's bytes checked before it is written; the log says `native: patched_at_load=N from=scan|list in X ms skipped=S reasons=...`. `LARP_NATIVE_EAGER=0` goes back to the first execution.
- **Short record lists:** a table's list is built whole when the list before it is short of records, avoiding a panic (larpcity `adeaab51`, #3844).
- **Mip lock** released before reading upload memory (larpcity `13d9b4f1`, #4448).
- **Range allocator:** the title's `slot_ensure` runs whole under the allocator's own lock, and the free-node check rejects the `-1` link; both sites compare the title's bytes before writing (larpcity `7c24b49b`, PR #709 by deebsy, itself from VIctory-xmem PR #466 by vMohammad24; as carried by our earlier larp-based build). Since the vodka 0.6.3 merge, vodka's port of the same fix is kept instead.
- **Upload buffers** retired once each, `slots_showing` batched (larpcity `0605797f`, #5399).
- **Heap creation after out-of-memory:** pooled heap creation is retried after a transient out-of-memory instead of being turned off for the rest of the run (larpcity `f6c29944`, #4620). Since the vodka 0.6.1 merge, vodka's own retry (`Growth`) does it instead, to the same effect.
- **Saves:** moving the old save layout keeps the old folder when a blob cannot be read or copied; listing and commit failures are logged (larpcity `71db8143`, #1760; same fix as larp-amd `126c170`).
- **Device removal diagnostics:** with `LARP_D3D12_DRED`, a thread that does not submit and sees the device removal also collects the DRED data, so the first failure keeps the fault address and breadcrumbs (larpcity `1072b960`, via our earlier build).
- **Descriptor reads:** `read_record` no longer spins forever behind a preempted writer: it sleeps 1 ms after 2048 spins (larpcity `f63a6f58`, `6ee60623`, `a9d77b86`, via our earlier build). Since the vodka 0.6.3 merge, vodka's parked readers (4096 stripes, woken by the last writer) do it instead.
- **Small copies of title memory:** a read of title memory in place of 1 KiB or less (`safecopy`: buffer refreshes, the fed heap, rectangle expansion) is copied by a leaf SSE2 routine, with no `rep` start and no saved register; above 1 KiB vodka's AVX2 routine copies as before. A fault in it still goes to the failure return, and the kernel reads the range. `LARP_SAFECOPY_SMALL=0` leaves it out (larpcity `8c61cff6`, #4774 by shreezzz).
- **Hot guarded blocks, adaptive:** `LARP_GUARD_HOT=adaptive` lets a block the title writes again soon after its guarding rest unguarded for 1.75 times the time between the title's presents (20 to 200 ms); a value that is not `0`, a positive number of milliseconds or `adaptive` now keeps the default and is logged. The default stays off on Windows (larpcity `12419e16`, #5857; the rest of that merge is for Linux, Wine and AMD and is not taken).
- **Cutting large submissions:** vodka's split of a submission into groups (GIMZZY's `sendprep`) gains the three rules of larpcity's: whole 64 KiB pages, no copy read in place by the card refreshed on both sides of a cut, and a later copy's refreshes checked joined (`Batch::add` joins them into one range, which could bring a stale page back over what the group before wrote on the card). Two cut-off counters join the `send as prepared` line (`non_carded_twice`, `widened_refresh`). `LARP_SENDPREP_STRICT=0` keeps vodka's rules; vodka's settings are unchanged (larpcity `e1a64d2c`, #3326).
- **Emulated zeroing loops:** where a `clzero` loop is still emulated, the end of the writable memory is first asked of `QueryWorkingSetEx` before a `VirtualQuery` that walks the title's large blocks; a run of pages is kept in its own per-thread entry. `LARP_RESIDENT_QUERY=0` asks `VirtualQuery` alone (larpcity `20517945`, #4991).
- **Console lines that cannot be written:** in the crates that run beside the title (`larp-hle`, `larp-gpu`, `larp-loader`, `larp-shader`, `larp-tracy`, `larp-ultrawide` and the program itself), `println!`, `eprintln!` and `eprint!` drop a line that cannot be written (a log file on a full disk, a closed pipe) instead of panicking, which from a hook the title calls ended the game. The panic report goes to the crash log first, and a failed write to the standard error no longer stops it (larpcity `e59310e2`, `08ecc819`; #2755, #6110).
- **Descriptor tables, sizes:** a table's list is also built whole when the list before it has words or places of another size than the table's (the build from it reads and writes both by an entry's index); the warning gives the places' count. `LARP_TABLE_SIZE_CHECK=0` leaves the check out (larpcity `fe21e45c`, the follow-up of #3844 that our port had missed; adapted to vodka 0.6.3's `stand`, which takes a table's entries earlier, under the rewrite guard).
- **XAsync work tied to its call:** the work `XAsyncSchedule` queues now holds the call that scheduled it, not only the block's address: a call canceled or completed elsewhere while its work waits no longer runs, or aborts, the next call made on the same block; a task discarded without running gives its reference back (larpcity `9670f4c6`, #4913).
- **Upload bytes of a dropped texture read:** a late texture upload that a release drops while the texture thread reads it gives back the upload bytes it counted against the bound (a drain's epoch keeps a late undo from taking newer bytes), and an upload dropped before its read cuts and counts nothing; `LARP_UPLOAD_UNRESERVE=0` keeps the old count (larpcity `aad14254`, #3732, by Zeref).
- **Scratch chunks:** a command list grows through one 1 MiB scratch chunk between its first 256 KiB chunk and 4 MiB ones; `LARP_SCRATCH_MIDDLE=0` keeps the old sizes (larpcity `7605b386`, #6050, by vanya890).
- **Stop after a device removal:** where mip streaming stops at a branch of the title's that is not transcribed (also reached after a lost device), it first says the removal's context and waits 5 s if the host device was removed, so the thread that submits logs the device-removed data; otherwise it stops at once, as before (larpcity `bf2956e3`, by lysergia25).
- **F10 key names on any layout:** F10 -> Controls and its "Bound" note show a punctuation key as the active keyboard layout prints it (`Ù`, `)`, `$`, `!` on AZERTY; `Ö`, `#` on QWERTZ) instead of its US name; `bindings.ini` keeps the names, so a file means the same keys on another machine (larpcity `9084603b`, #6054, by mihalij and Triv89; `VK_OEM_8` added by JLVI).

### Ported from MiniXS

- **Card heaps of 32 MiB under a 9 GiB budget** (an 8 GB card) instead of 128 MiB, so less memory lies unused in partly taken heaps; the size chosen is logged once (MiniXS `8aec7e9`, `429399a`).
- **DXR guards:** TMin and rsqrt guards in two replacement shaders (MiniXS `f8cf6cc`).
- **Incremental descriptor sweep:** each stage sweep walks a quarter of the table pages from a cursor instead of every page, and runs before the submission lock (larpcity `e33e369`, #3986 by Zeref, as carried by MiniXS `81345dc`, #522).
- **`LARP_RELAY_PRIORITY=normal`** keeps the `larp-relay` and `larp-land` threads at normal priority, as an option for A/B measurement; the default is unchanged and each thread logs the priority it got (MiniXS `b33d725`).
- **Tight alignment of placed textures:** where the runtime (Agility SDK 1.618 on; JLVI loads 1.620) and the driver have D3D12 Tight Alignment, a streamed texture that is no render or depth target is placed with it when that takes less than at 64 KiB or on 4 KiB: its piece is cut to the size and alignment the driver answers. Pieces aligned under 64 KiB and of 128 KiB at most stay in the small textures' pool. The log says at the start whether the device has it, and the budget's line counts the textures so placed; a texture moved by vodka 0.6.0's heap compaction (`larp_d3d12ma_relocate`) is made again with the same flag, at the size it had; `LARP_TIGHT_ALIGNMENT=0` does not ask for it (MiniXS `f3e870ae`, v2.1.2-rc.4, from VictoryX-dev/Revive #67 and #86 by Szabolcs05).
- **Automatic stream target fitted to the output and ray tracing (`LARP_AUTO_STREAM_FIT`):** without `--stream-budget`, on a card under 10 GiB, the streaming categories were lowered toward a third of the card's budget whatever the output size and ray tracing: 2393 MB on an 8 GB card (7181 MB of budget), about the 2400 MB stream pool that MiniXS measured going past such a card's budget at 3840x2160 with ray tracing, into the PC's shared memory. That third is now held at or under MiniXS's continuous budget for the same budget, output pixels (`LARP_RESOLUTION`, else the swap chain's once made, else 1920x1080) and ray tracing (unless `LARP_RT=off`): 2087 MB there; at that budget 1080p, 1440p and 4K without ray tracing keep the third, as do 6 GB cards (MiniXS's floors never raise it). An explicit `--stream-budget`, as the JLVI launcher passes (`--console series-s --stream-budget 3977`), is never changed, and cards of 10 GiB and more stay unlowered, as before. The log says when the fit lowers the target. `LARP_AUTO_STREAM_FIT=0` keeps the third; it is runtime-only for the warm manifest (MiniXS `b42c54b2`, v2.2.0-rc.2, PR #637 by Androtim; the formula from MiniXS v2.1.0-rc.3, #500, its large floor after larpcity #5690). The rest of v2.2.0-rc.2 does not apply: the `pin()` and `centered_rect()` guards are in MiniXS's borderless-windowed mode (#613), which JLVI does not have, and its `NOTICE` edits are MiniXS's own.

### Game features ported from MiniXS v2.1.2

Each is off, or at the behaviour it had, unless asked; each variable is a runtime-only setting of the warm manifest.

- **Keyboard layout:** `LARP_KEYBOARD_LAYOUT` / `KeyboardLayout` in `bindings.ini` / F10 -> Controls. `auto` (the default; `qwerty` too) reads the file's letters as the keyboard prints them, as before; `physical` reads them as places on a US QWERTY keyboard, Windows' layout telling which letter is there (`MapVirtualKeyExW`, the window's layout), so a file written for QWERTY keeps W/A/S/D under the same fingers on AZERTY or QWERTZ; `azerty` and `qwertz` do the same with a fixed swap. `M` stays the map's key as printed. Only letters move, in the bindings, the native actions' keys and the key prompts; F10 shows keys as printed and writes a key bound there as its US place. MiniXS reads by place by default; JLVI only on request, so a file the launcher adapted to AZERTY keeps working (MiniXS `c3edca5c`, #587, inspired by larp-amd `42f2cf5` by iceboerg00).
- **Field of view:** four live rows, `fov_third_on_foot`, `fov_third_vehicle`, `fov_first_on_foot`, `fov_first_vehicle` (settings.ini, F10's picture page, and `LARP_FOV_*`), 80 to 120 horizontal degrees at 16:9 by 5, the title's own at default. The call that makes the main viewport from the camera's frame is redirected and the copy's field of view widened, eased between views, less for zoomed views and not for cutscenes; the title's own frame is not written. `LARP_FOV=0` leaves the hook out. Game build 1.0.2.1 only (MiniXS `c3edca5c`, #587, larpcity PR #3929).
- **Scroll-wheel scope zoom:** `ScrollScopeZoom` in `bindings.ini` / `LARP_SCROLL_SCOPE_ZOOM` / F10 -> Controls: aiming a sniper's or marksman's rifle on foot (the equipped weapon read from the player's weapon component), each wheel notch is one D-pad Up or Down press, and neither a `WheelUp`/`WheelDown` binding nor the native weapon switch. Off by default in JLVI, on in MiniXS: the wheel meets JLVI's native weapon switch and it is not yet checked in play (MiniXS `c3edca5c`, #587, larpcity PR #3931).
- **`LARP_REFLEX_SLEEP=0`** skips the driver's sleep before each game tick, the Reflex mode and its markers kept (MiniXS `f3e870ae`, #577).
- **`LARP_GAMEPAD_HIDE_CURSOR=1`** hides the cursor over the game window while a pad is used, until the mouse moves 4 px, clicks or scrolls, F10 opens or the focus leaves (MiniXS `179d80e6`, #553, where it is on by default). Since JLVI 0.5 (with vodka 0.6.3), vodka 0.6.2's own implementation of the same switch is the one kept (`LARP_HIDE_PAD_CURSOR`, off by default): `LARP_GAMEPAD_HIDE_CURSOR` is read only where `LARP_HIDE_PAD_CURSOR` is unset, and MiniXS's `padcursor` is gone (the two would have fought over the window's cursor).
- **F12 screenshots** with `LARP_SCREENSHOT_DIR=<folder>`: the frame shown, at full size, read back at its present and written by a thread of its own as `jlvi-YYYYMMDD-HHMMSS.png` (8-bit, HDR10 and scRGB back buffers); unset, F12 is not taken (MiniXS `17f7bb7b`, #499).
- **Launcher sync:** `LARP_LAUNCHER_SYNC=1` lets F10 change an option a variable fixes, and writes the F10 changes of the run to `f10-sync.json` (`LARP_F10_SYNC_PATH`, else beside the data folder) with their `settings.ini` keys and the values their variables take, for the launcher to apply and delete (MiniXS `77c43734`, #580; the `env` object is JLVI's).

### Ported from larp-amd

- **Tiles after copies:** the graphics queue waits for sent copies before mapping or unmapping the tiles of the pieces' buffers (a D3D12 debug-layer race seen before a page fault); `LARP_TILES_AFTER_COPIES=0` leaves it out (larp-amd `be97eb5`).
- **Log on a thread of its own (`LARP_LOG_ASYNC`):** a thread that logs formats its line and queues it; the `larp-log` thread writes the queue, in order, so a frame no longer waits for the disk the launcher's log file is on (a hard disk on some PCs). The queue is bounded (16,384 lines or 8 MiB): past 15/16 an ordinary line is counted as lost and a `log: N lines lost here` line marks the place, warnings keeping the last 1/16; no thread ever waits for room. An `error` line is written at once by its own thread, after the lines queued before it, since an `abort` follows several. The queue is written before a crash report, a panic's message, the title's `exit` (and `main`'s return), `TerminateProcess` and the end of a suspended title, even after the writer thread was ended. The crash log's panic hook (larpcity `08ecc819`, #6110), which replaces the hooks before it without calling them, writes the queue first too. `LARP_LOG_ASYNC=0` writes each line where it is made, as before; the switch is runtime-only for the warm manifest. After the idea of larp-amd PR #1020 by TheDragonClaw-dev (not merged), written anew: its warnings waited for the queue, and it had no bound.

### Ported from MiniXS v2.2.0-rc.1

From MiniXS v2.2.0-rc.1 (Androtim, PR #633, `d690c55b6`). None of these changes a shader or a pipeline: the translation cache stays as it is. The new runtime-only names change the warm manifest's identity once, at the first start.

- **Pipeline wait budget of the newest frame:** a recording thread still on an older frame when a newer one has begun no longer resets the frame's 500 ms budget; it waits for nothing in it. Before, it and the next thread of the newer frame each reset the count and could each wait a whole budget, so one frame could wait several half seconds while pipelines were being made (MiniXS `bacad74d9`, #627 by PEVsufferer). JLVI does the same for the waits past the budget (`wait_lasting`), where the older thread shares what the newest frame has left of its 4 s instead of beginning that allowance again: its draw's loss would last.
- **DirectStorage worker kept after a panic:** a read, or the landing of a read into a streamed texture's buffer, that panics fails its request (`E_FAIL`) and is logged with the job; the worker lives on, the request's staging is freed once, its status entry is written and its queue can close. Before, the worker died with the job: later reads could wait for its staging forever and closing the queue hung (MiniXS `07c375a09`, #628 by PEVsufferer, from larpcity #4371 by s3lverd, `549c408e` and `095657f4`).
- **Warm manifest kept across more runtime settings:** `LARP_DLSS_PATH`, `LARP_FSR_PATH`, `LARP_XESS_PATH`, `LARP_STREAMLINE_DIR`, `LARP_MFG_UNLOCKER` (folders and files libraries are loaded from) and `LARP_CAPTURE_FRAMES`, `LARP_CAPTURE_FULLRES`, `LARP_CAPTURE_SCENE`, `LARP_CAPTURE_WORLD`, `LARP_CAPTURE_WORLD_EVERY` (frame captures) after MiniXS `cf12d973b` (#626 by PEVsufferer), and `LARP_GUARD_HOT`, `LARP_SEND_AS_PREPARED`, `LARP_SEND_AS_PREPARED_PARTS`, `LARP_SEND_AS_PREPARED_MIN_WEIGHT` (guards of title memory and split submissions, found when reading larpcity's changes) are runtime-only: each was followed to where it is read and reaches no translation, root signature, description or static sampler. Since JLVI 0.5 they are in the one list (`RUNTIME_ONLY`, vodka's slice), each name once, with a test; vodka 0.6.2's test that kept `LARP_MFG_UNLOCKER` in the identity now has it among the runtime settings.
- **`GetCachedBlob`:** a blob whose pointer is null or whose size is 0 or over `isize::MAX` is read as no blob instead of building a slice from it (upstream larp #3518, `013de34b`, by Zeref and ExzoTikStyle; MiniXS `4bba8c456`).
- **Readback copy of a missing subresource:** `copy_into_block` records no copy for a subresource the texture does not have, where it took the path of a layout needing no barrier (upstream larp #2259's sequel, `2447376c`; MiniXS `2e04abd3e`).
- **Idle windows in card memory go sooner when the card is tight:** a host copy of a window of title memory mapped in the card's memory, idle and held by nothing, is let go after 2 seconds instead of 5 to 10 while the card's use and the streamed textures' reserve reach the target (where the textures' store starts dropping what it keeps); windows in the PC's memory, and every window on a card with room, wait as before (larp-amd PR #106 by hereweareagain12345-afk, `440a533`, not merged there). The rest of that PR was already in JLVI through vodka and MiniXS (size-segregated texture heap pools with best-fit placement, the quarter-by-quarter descriptor sweep with batched retirements, `PLACED_RAW` kept to diagnostics builds); its higher placement cap on 10 GB+ cards is left out: JLVI keeps four fifths of the budget there, so the streamed textures keep their reserve.
- **BCPack decoded by the fast-bcpack crate:** the DirectStorage workers unpack BCPack textures with [fast-bcpack](https://crates.io/crates/fast-bcpack) 0.2.0 (by Sergey Aksenov, MIT OR Apache-2.0, no dependencies; AVX2 picked at run time with a scalar fallback; pinned exactly, its checksum in `Cargo.lock`), a CPU-only change. JLVI keeps its own decoder beside it, on the same `bcpack-tables.bin`: `LARP_FAST_BCPACK=0` decodes with it as before, `LARP_BCPACK_OLD_BC7=1` (an A/B of that decoder) does too, and a stream the crate refuses is decoded by it as before, so nothing JLVI decoded is lost. Checked bit for bit (`crates/larp-formats/src/bcpack/fast_tests.rs`): every valid stream JLVI's decoder takes as given decodes to the same bytes with the crate, whatever bytes follow it (streams of the crate's encoder, which ends lanes in the legal states of the console's format: over eleven million blocks of every format in a release run, about half a million in every test run), and so do damaged and random streams wherever both take them; both give GDK `BCPackDecompress`'s bytes on Darner's BC3, BC5, BC6H and BC7 cases. The crate also decodes valid streams JLVI's decoder refuses because it asks for bytes past their end (larpcity #1855's BC1 and BC4 streams, to GDK's output); when such a stream is followed by other bytes, JLVI's decoder read them and got the last blocks wrong, the crate does not. JLVI's own test encoder ends lanes with a pad symbol the format does not allow: the crate refuses those streams and they go to the fallback. The decoded-texture store (`cache\dstorage`) is emptied once by this update, and again whenever `LARP_FAST_BCPACK` is changed, so a run never serves the other decoder's results. Upstream, the crate's author measured 4.5 times less BCPack worker time on a Ryzen 5 3500X against larp's decoder; JLVI's decoder already had AVX2 lanes: the single-thread micro-benchmark `bcpack_fast_against_in_tree_throughput` (release build) has the crate ahead on compressible streams, as textures are, and behind on short fragments of nearly incompressible data; measure it in play on your PC (larp-amd PR #855 by SergeAx, `47b22e6`, `e50df3c`, `748c106`, `d8dc4f8`, not merged there).

### Ported from our earlier larp-based build

- **High-performance adapter:** the host device is created on the first high-performance hardware adapter with enhanced barriers, in DXGI's high-performance order, and the log names it; a laptop with an integrated GPU beside an NVIDIA card gets the NVIDIA card whatever the default adapter is (larp-amd served as a reference).

### Ported from vodka's open pull requests (off by default)

Five pull requests of vodka that were open, not merged, on 12/12, aimed at the CPU's work. Each is behind a switch that is off unless set to `1` (`on`, `true`, `yes`), until a measurement in play on JLVI shows a gain; unset, the code runs as vodka 0.6.3's. None changes a pipeline key, a blob's name, a shader's hash or a cache file: each switch is runtime-only for the warm manifest, and tests compare the keys with vodka 0.6.3's.

- **Relay batches reused (`LARP_RELAY_REUSE`):** the relay thread stops at the first flight the card has not run instead of copying every queued fence first, swaps its empty buffer with the line when everything is landable, and reuses its list of pending writes (vodka PR #678 by Altroo, `c90d5b9`).
- **A drain's slots made on a second thread too (`LARP_DRAIN_ASIDE`):** a `larp-drain-mirrors` thread makes the slots a texture drain wrote while the submission's thread sends the rest ahead of its lists, then both share what is left; every slot is made before the lists are sent. JLVI gives the thread the relay threads' priority (above normal unless `LARP_RELAY_PRIORITY=normal`), so a submission does not wait on a preempted helper (vodka PR #949 by MrHumanRebel, `ba71fa8`, from LarpCity PR #5698's `f873512e`).
- **Blend texts reused in pipeline keys (`LARP_BLEND_TEXT_REUSE`):** the last four blend descriptions of the creating thread keep their text; a description equal field by field prints the same text (vodka PR #725 by Altroo, `75ef069`).
- **Identical graphics states shared during replay (`LARP_REPLAY_SHARED_STATES`):** one copy of each identical stream of `created-pipelines.bin`, its decoded state shared by the pending pipelines while in use; the save index decodes keys straight from its record buffer (vodka PR #701 by Altroo, `d8e7675`). The reader's new form (one buffer per stream, `Arc` states) is used either way; only the sharing is switched.
- **Shared shaders resolved once during replay (`LARP_REPLAY_SHADERS_ONCE`):** each stored container read into its own buffer, its BLAKE3 hash kept from that reading, handed to the shared table once (vodka PR #698 by Altroo, `1935118`). Unset, `created-shaders.bin` is read whole and each reference is hashed again, as in vodka 0.6.3.

### Warm pipeline manifest

- **Kept across runtime settings:** 79 more variables (thread placement and priorities, pipeline workers, the title's CPU patches, mods, input, sound, storage, presentation, overlays, watchdogs and reports) are runtime-only, each traced to show it reaches no translation, root signature, pipeline description or static sampler. A settings A/B no longer throws the manifest away and measures a start that translates again. Variables that do affect translation (screen effects, `LARP_MIP_BIAS`, `LARP_DENORMALS`, `LARP_DATA_DIR`, output size and upscaler family…) stay in the identity, and a test guards that list. Follows larpcity `443a1fa7` (#5011), `f882d559` (#5003) and `ec83def5` (#5890).
- **The switches of the larpcity ports of 12/12:** `LARP_GUARD_HOT`, `LARP_SENDPREP_STRICT`, `LARP_RESIDENT_QUERY` and `LARP_TABLE_SIZE_CHECK` are runtime-only too (page protections, the cuts of a submission, the loader's memory queries, a table's list at a bind: none reaches a translation, a root signature, a description or a static sampler).
- **The switches of vodka's open pull requests:** `LARP_RELAY_REUSE`, `LARP_DRAIN_ASIDE`, `LARP_BLEND_TEXT_REUSE`, `LARP_REPLAY_SHARED_STATES` and `LARP_REPLAY_SHADERS_ONCE` are runtime-only (the relay's buffers, which thread makes a slot, how a key's text is made, how replay reads the same records: none reaches a translation, a root signature, a description or a static sampler).
- **Screen effects of `settings.ini` in the identity:** depth of field, vignette, dark edges and heat haze change the translation of the programs they touch. Set from `settings.ini`, a change used to leave the identity as it was, so the next start skipped pipelines whose blobs were of the old translation and had them made by the driver in play. They now enter the identity by the value the translations use, whatever asked for it.

### Thread placement

- **Background threads on the E-cores (`LARP_CORES_BG`):** on a hybrid processor whose title threads are bound to the P-cores (`LARP_CORES=fast`, the default), the pipeline workers and blob writers (in play) and the DirectStorage decompression and store threads run on the E-cores, found by the efficiency class Windows reports, never by processor number. While the title waits for its pipelines, the pipeline workers go back to every processor. No thread that runs title code, no frame thread and no host-library thread moves. `LARP_CORES_BG=0` keeps the previous behaviour; nothing moves without E-cores, with `LARP_CORES=title` or `free`, or with fewer than 4 E-core processors in the process. `LARP_CORES` and `LARP_CORES_BG` are runtime-only for the warm manifest. After MiniXS #608.

### Native functions

- **State block reset done natively (`LARP_NATIVE_FUNCS`, off by default):** the title's routine at +0x4E8AA10 zeroes 0x7400 bytes in five `clzero` loops, which the layer runs as five calls to a thunk of eight 8-byte stores a line (a block on 32 bytes through an exception). With `LARP_NATIVE_FUNCS=1` the whole routine is replaced by `larp_game::native::state_reset`: the same checks, the same bytes zeroed in one `rep stosb`, the same registers and flags on return. Placed only for the 1.0.2.1 build and only when the routine's bytes hash to the build's (what the loader's two passes at load wrote over its loops, the 12-byte ones' and the 15-byte ones', put back first: both run before the placement). Proved equal to the title's code, run with the loader's thunks and exception handler, on 2 000 000 random blocks and every wrapping address of the top 32 KiB (`LARP_TEST_TITLE_EXE`); runtime-only in the warm manifest. Off until a measure in play shows a gain.

### Fixes

- **Card lost at the entry into the world (`LARP_SHADER_LOOP_BUDGET`, on by default):** JLVI 0.4 and 0.5 lost the card (`DXGI_ERROR_DEVICE_HUNG`/`REMOVED`) 45 to 96 s after the start, at the entry into the world, in 8 of 16 starts. As larpcity #2974 and vodka #1056 found, the 32 `Gather_Classified_*` compute programs of the world's lighting run loops that never meet their exit then, and each loop's limit (4,096 passes per entry) multiplies with nesting. Every counted loop of a compute program now also spends from one budget per invocation (65,536 passes, `0` off), as in larpcity PR #3007 (not merged there) with its review's fixes: an invocation-private counter, shared by the two console lanes of a lane-paired host thread and stored once, refused if they would store different values. Not where a group barrier can follow a loop: such a program is translated as before. The budget's code is left out of the translator's identity and only the compute programs that loop are keyed by it, so the first start translates those again and keeps every other cached translation.
- **Diagnostics build:** `cargo build --profile diag -p larp --features diagnostics` compiles again (a borrow error in `draw.rs`, a stale helper in the copy-back tests). New `scripts\check-diagnostics.ps1` runs `cargo check --workspace --all-targets --features diagnostics`, since neither `cargo test` nor the release build compiles that configuration.
- **Fence wait without an event:** a blocking `SetEventOnCompletion(value, NULL)` no longer creates the host D3D12 device while settling; it only uses a host that already exists. Two `larp-gpu` tests that failed now and then in parallel runs no longer do, and a new test covers it.

### vodka v0.6.0 merged

vodka v0.6.0 (tag `v0.6.0`, `88d765f`, 25 commits from `8c65543`) is merged with `git merge`, keeping every JLVI port and every vodka change. Where both sides did the same thing, one implementation is kept:

- **E-core placement, one implementation:** vodka 0.6.0 added its own binding of the same background threads (`LARP_BG_ECORES`, `bind_background_ecores`) through the same callback as JLVI's `LARP_CORES_BG`; merged as they were, both would have registered, only the first would have run, and the DirectStorage workers would have been moved by both. JLVI keeps its own (the reason logged when nothing moves, move counters, the store's writes, tests on a 4P+4E layout) and takes from vodka the DirectStorage worker count capped to the E-core processors, the frame-thread count for the 12-thread guards (`set_frame_threads`), and `LARP_BG_ECORES`, read where `LARP_CORES_BG` is unset. Threads held for the title's pipelines still go back to all of the process's processors, the mask a Windows thread starts with (vodka restored the thread's previous mask).
- **Placed-buffer heaps:** the retry after out-of-memory (#4620) stays; vodka's heaps of their own for fixed tiles (#5692, 4 MiB) are added; the card's buffer heaps take the smaller of JLVI's rule (32 MiB under a 9 GiB budget, MiniXS) and vodka's (64 MiB on a card under 10 GiB, #5691); the upload, read-back and shared heaps take vodka's.
- **Fixed on both sides, kept once:** upload buffers retired once each (#5399, in vodka's form, which also retires the GPU detiling scratch), and a fence wait that created the host device (JLVI's `host_made`, with its test).
- **Relay priority:** `LARP_RELAY_PRIORITY=normal` stays; without it, vodka 0.6.0's default applies: above normal on every CPU, MMCSS "Games" only with `LARP_MMCSS_RELAY=1` (unchanged on CPUs with 12 hardware threads or fewer).
- **Warm manifest:** vodka's 15 new runtime-only names and its `LARP_FRAME_WARP` prefix join the jalon 208 list (126 names), each checked against where it is read.
- **Off by default:** Frame Warp (`frame_warp = on` in `settings.ini` only), `LARP_SUBMIT_AHEAD`, `LARP_HEAP_DIRECT`, `LARP_OBJECT_DIRECT`.
- **Not taken:** the changes to vodka's launcher and update mirror (not part of JLVI) and the installer step of `build-release.ps1`. `scripts\vodka-setup.nsi` is kept unchanged but not built: it installs vodka's launcher, which JLVI does not ship.

### vodka v0.6.1 to v0.6.3 merged

vodka v0.6.1 (tag `v0.6.1`, `a3afc7a`) is merged with `git merge`, keeping every JLVI port and every vodka change; where both sides did the same thing, one implementation is kept. Its texture streaming work is iPixzl's, adapted by vodka (thanks to iPixzl and to skuza).

- **Texture streaming (vodka 0.6.1, after iPixzl, #680):** shared texture upload arenas made ahead, one heap creation at a time per kind with upload heaps made ahead and a bounded reserve of upload heaps, asynchronous residency of new read-only textures, the allocator's answers for a description kept and its heap search narrowed. Each is on by default and turned off at run time with `=0` or `off` (`LARP_UPLOAD_ARENA_SHARED`, `LARP_UPLOAD_ARENA_AHEAD`, `LARP_HEAP_GROW_ONE`, `LARP_UPLOAD_HEAP_RETAIN`, `LARP_ASYNC_RESIDENT`, `LARP_MIPS_READ_POOL`, `LARP_TEXTURE_ALLOC_INFO_CACHE`, `LARP_TEXHEAP_FAST_SEARCH`); the log says each one's state once (`perf: ...`).
- **Nightclub fog (vodka 0.6.1, #663, #675):** the replacement of the nightclub lighting shader is retired; the layer ignores the file 0.6.0 left.
- **Heap creation after out-of-memory, one implementation:** vodka 0.6.1's `Growth` (a pause of one second after out of memory, refused for good on any other failure, one creation at a time per kind) replaces JLVI's port of larpcity #4620 (`HeapCreation`); the four tests of that port are kept by name and rewritten on `Growth`. JLVI's heap sizes stay (`heap_size_of`: 4 MiB for fixed tiles, the card's 32 MiB under a 9 GiB budget, 64 MiB under 10 GiB, else 128 MiB).
- **Tight alignment and the allocator's answers together:** the cache's key holds the description's flags, so a texture asked with tight alignment is never taken for the same one without it; tight alignment's own question to the driver goes through the cache too.
- **Warm manifest:** the eight new switches are runtime-only (each followed to where it is read); the list is now a slice, its length no longer kept by hand.
- **Not taken:** the changes to vodka's launcher (not part of JLVI).

Then vodka v0.6.3 (tag `v0.6.3`, `b419376`, ten commits from `a3afc7a`: v0.6.2 and v0.6.3) is merged the same way. v0.6.2 is never taken alone: v0.6.3 restores the 16-pixel alignment of scaled DLSS that v0.6.2 dropped (lines on reflective surfaces, #807).

- **Smoother zoom (vodka 0.6.2):** a short-lived cache of decompressed blocks (`LARP_INFLATE_CACHE_MB`, by default 192 MB with 15 to 23 GB of RAM, 512 MB from 24 GB; `0` turns it off), a pool of read buffers for the mips, larpcity #5698 (rendering threads no longer wait on unrelated texture updates, by MrHumanRebel), #4910 (a larger streaming history, by s3lverd) and #5400 (small shadow buffers in shared slabs, `LARP_SHADOW_SLABS`, by qwe4559999).
- **Descriptor reads, one implementation:** vodka's 4096 stripes and parked readers woken by the last writer (`wait_for_writer`) replace JLVI's port of larpcity `f63a6f58`, `6ee60623` and `a9d77b86` (2048 spins, then 1 ms sleeps). `read_record` is vodka's; JLVI's test of it keeps its name, rewritten on the parking.
- **The title's 16-bit range allocator, one implementation:** vodka 0.6.2 ported the same fix JLVI had from G7 (larpcity PR #709 by deebsy, after VIctory-xmem PR #466 by vMohammad24); merged as they were, both would have been in `apps/larp/src/hooks.rs`. JLVI keeps vodka's, which also checks the entry bytes of the allocator's lock and unlock before any change.
- **Kept from JLVI, adapted:** the mip lock released before reading upload memory (larpcity #4448: vodka 0.6.2 still copies under the lock), the short record lists of #3844 (`names_the_same`, built whole), with vodka's persistent descriptor tables read under one lock (`table_reading`) and the list's entries swapped once, and #5664.
- **Also from vodka 0.6.2 and 0.6.3:** less memory when saving pipelines, video memory taken back after a DLSS mode change, F9 shows video memory use, target and budget, fixes for crashes on texture data and simultaneous allocations, frame generation reports a failed restart, the first menu answers keyboard, mouse and pad during the start-up compilation (where the render phase barrier is in place), saved key bindings reloaded during play, vehicle radio and horn, pad prompts, duplicate pad input, clicks on return to the game, the van door minigame (Joldibaev, #683), `prepare-shaders` progress (Altroo, #690), replacement shaders compiled in parallel at build time, "Off" shown as "Game Default (TAAU)".
- **Off by default in JLVI:** vodka 0.6.2's experimental Series S DLAA up to 2560x1440 (opt in with `LARP_SERIES_S_DLAA=1`; otherwise Native on Series S is answered as Quality, as before 0.6.2); vodka's `LARP_HIDE_PAD_CURSOR` (off by default in vodka too).
- **Thread placement unchanged:** vodka's new threads (`larp-upload-heaps`, `larp-upload-arenas`, `larp-upload-release`, the mips' burst workers, `bindings-watch`) are not moved onto the E-cores.
- **Warm manifest:** `LARP_DLSS_PRESET`, `LARP_XESS_FG` and `LARP_ASYNC_COMPUTE` (required by vodka's own test), and `LARP_INFLATE_CACHE_MB`, `LARP_INFLATE_STATS`, `LARP_SHADOW_SLABS`, `LARP_ALIAS_LET_GO` and `LARP_HIDE_PAD_CURSOR` (each followed to where it is read) are runtime-only. The screen effects stay in the identity by value (JLVI's `effects`, jalon 212).
- **Not taken:** vodka's launcher (13 languages, save import, portable mode, PC Setup, crash notices, DLSS preview), its Windows CI workflow, pull request template, `scripts\check.ps1` and `scripts\tests\build-release.ps1` (they build vodka's launcher); `build-release.ps1` stays JLVI's.
- **Credits:** iPixzl (texture streaming, adapted by vodka), skuza and vodka's contributors (Altroo, Joldibaev, rinsrevenge, Kal0s-design, deebsy, vMohammad24 and the others named in vodka's history below), and larpcity's s3lverd (#4910), qwe4559999 (#5400) and MrHumanRebel (#5698).

### Ported from vodka's open pull requests on video memory

Five pull requests of skuza-oss/vodka that were still open (not merged into vodka) on 12/12, written against v0.6.3 (`b419376`) for cards of 6 to 8 GB. Each is credited to its author and to the LarpCity work it carries; each ported commit names the PR and its head commit. The pure leak fixes are on by default; every change of strategy is behind a switch that is off until a measure on a long game says otherwise. None changes a translation, a root signature, a pipeline description or a static sampler: every switch is runtime-only for the warm manifest, and no shader or pipeline cache is invalidated.

- **Video memory leaks (PR #961, weedeater-png, `e7695f3`), on by default:** a host list's reset clears its card fills, declared writes and closed ranges, which were never cleared again once their dirty bit was taken back (they grew with each use of a pooled list, held their copies, and a later flight's landing released stale closed ranges a second time); finished small lists give back the copies they named (each second and when one is taken); the submission's plan is cleared on every return; idle host lists count their card constants, indirect arguments and budget words against their byte cap; a view-heap slot that stops showing a structure (written with another view, made null) or whose heap ends lets go of the top level it showed at once.
- **Same PR, off by default:** `LARP_RT_SLOTS_LET_GO` (the slots of a top level the title ended let go of it at once and show the empty one until a build there), `LARP_ALIAS_RESET_PLACED` (a frame reset also clears the slots that keep host copies of a superseded alias-pool placement: placed buffer views and views of objects that ended late), `LARP_PLACED_TEXTURES_LET_GO` (the textures made for placed views, kept for the run before, let go of their host copies when their memory is released, their object ends or their alias-pool placement is superseded). JLVI's changes to the PR: only the textures that may be let go keep their host copy behind a lock (every other texture keeps the lock-free lookup), the release from `poolheap::place` is deferred to the once-a-second sweep (it ran under the texture's own lock), and slots left as they are keep their structure.
- **8 GB texture heaps (PR #971, weedeater-png, `8d32e55`), off by default:** `LARP_TEXHEAP_TIGHT` (32 MiB texture blocks under a 10 GiB budget, where an 8 GB card took 128 MiB; empty blocks let go at or over the card's target; the compaction looks pool by pool, moves sparse heaps into the fullest sparse one, never places a move in the heap it leaves, and passes a stuck heap over; no texture made early while the card may not grow) and `LARP_FIXED_CHUNK_HEAPS` (geometry chunks and structure slabs of 4 MiB or less in the fixed 4 MiB heaps, their idle spare let go under pressure). Kept with MiniXS's tight alignment (a moved texture keeps it) and JLVI's 32 MiB card heaps.
- **Compaction on a thread of its own (PR #947, MrHumanRebel, `24d1e18`, from LarpCity PR #5698), off by default:** `LARP_COMPACT_THREAD` (the kept store's trim and the texture heaps' compaction on `larp-mip-compaction`, moved textures placed with no lock held, moves made where nothing changed meanwhile). Off, the same steps run on the submission's thread under the tried lock, as before.
- **Geometry chunk heaps (PR #945, MrHumanRebel, `5b94da1`, from LarpCity PR #5692), off by default:** `LARP_GEOMETRY_CHUNK_HEAPS` (1 MiB geometry chunks in 16 MiB heaps of their own, a piece put where its chunks have memory, chunks moved out of emptier heaps into fuller ones, idle chunks unmapped after 250 ms past the target). JLVI adds a wait of the graphics queue for the copy queue's sent writes before the moves, as for its other tile mappings (larp-amd `be97eb5`).
- **Interface targets at half size (PR #944, MrHumanRebel, `aa6dddd`, from LarpCity PR #5694), off by default:** `LARP_UI_HALF` (on a card under 10 GB with a display of 1080 lines or fewer, the 4K interface targets and depth target at 1920x1080, the draws into them halved). A 2560x1440 display is never halved.
- **Tests:** each PR's tests are kept (adapted to the switches), and JLVI adds a test per switch that its default keeps the path of before; each was seen failing on the code before the fix or on a mutation, then passing.

### Ported from vodka-rdna (AMD Radeon fork of vodka)

[VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna) (GPL-3.0-or-later), forked from vodka v0.5.5 and merged with vodka v0.6.1; vodka 0.7.0 had already taken its Radeon support up to its v1.2.3. Ported on 13/12 up to its v1.4.1-pre.1 (`9cd83d0`); each commit names the vodka-rdna commit, its author (VGLALALA / Sting Zhang, lalatarkas, and the projects they cite: larp-amd by iceboerg00, ReVictory-RDNA3, port-gellhorn, larp-nomesh-patch, SousaTrashBin/larp, VictoryX-dev/Revive, AMD's Anti-Lag 2 SDK under MIT). Rule: **an NVIDIA card keeps JLVI 0.6.0's paths**. An AMD-only change runs only on an AMD host; a change for every card is behind a switch that is off on NVIDIA unless asked (a "vendor" switch is on by default on AMD, as vodka-rdna, and off elsewhere; `1`/`0` decide on any card); a pure fix with a test is on. Every switch says its state in the log at the start.

- **Translation cache kept on NVIDIA:** vodka-rdna's AMD translator code sits on `// @amd` lines and in files outside the translator's sources; it is keyed on AMD hosts only (`hash_amd_settings`), so NVIDIA and Intel cards keep every cached translation (proof against 12e39f1: the identity text of the 43 key files is unchanged).
- **DirectStorage (`add5f88`), on:** a read Windows refuses for want of a resource (errors 8, 14, 1450-1453, 1455) is made again after a wait, 1.5 s at most per request (issue #16: hundreds of failed reads, then the title's assertion). `LARP_DSTORAGE_RETRY=0` turns it off.
- **Card memory past the system's budget (`9cd83d0`, `LARP_VRAM_OVER_BUDGET`, vendor):** the streaming pressure may rise to 4 (not 2) while the card's use is past the OS budget, and every card heap empty for a second goes (8-10 GB cards paging at 5-7 fps).
- **Low-4GiB address guard (`9cd83d0`, `LARP_LOW_VA_GUARD`, off on every card):** a reservation below 4 GiB at launch, let go when a 32-bit `XMemVirtualAlloc` fails, which is then made again (warm starts ending at frame 0 on `0x80000003`).
- **Ray tracing on AMD (`9cd83d0`, `aa1e59c`, `6b35050`):** global UAV barriers on what the title wrote (`LARP_RT_GLOBAL_BARRIERS`, vendor); the first tracing frames held back, 60 on AMD (`LARP_RT_HOLD_FRAMES`); in-place updates keep `ALLOW_COMPACTION` on AMD only, as D3D12 asks.
- AMD: five pixel programs that removed the device (0x887A0006) leave at their kill by default, and SCC joins are no longer widened on AMD (`e48536b`, larp-amd PR #419).
- AMD: NaN/Inf-safe fast float math (0x19, no FAST_MUL_LEGACY) on RX 6000/7000, full fast math kept on RX 9000; `LARP_AMD_FAST_FP=1/0` forces either (`91aa79c`, `c9d5ed1`, `72a4ee1`).
- AMD: branches on a negated condition are rewritten on the plain condition, and the classifiers' tile flags default to R32_UINT on AMD (`6b35050`, larp-amd 5414ec2).
- AMD: a test repeated behind a "not found" join is folded (ped and animal RT skinning; `1d86ea3`, larp-amd PR #1026).
- AMD: the breakable-glass prepass is no longer made on RX 6000, where the startup precompile hung (`1d86ea3`, #41, #47).
- Tools: `LARP_PIPELINE_TRACE=<file>` notes each pipeline begun and ended; `LARP_HOST_WAVE=32|64` forces the translation's wave width (`c469a5f`, `1e96b93`).
- AMD Anti-Lag 2 on Radeon cards (`3844904`, `1d23ea2`; AMD Anti-Lag 2 SDK, MIT): the driver delays each game tick and gets the frame-generation markers. On by default on AMD and paused while frame generation runs (`LARP_ANTILAG_WITH_FG=1` keeps it). Set with `anti_lag` in settings.ini or `LARP_ANTI_LAG`; not shown in the menus. Never used on other vendors.
- FSR frame generation fixes, vendor switches: drawn at the back buffer's real size with bars (`LARP_FG_FIT`, `c9f396f`); old pictures and feature released on a change (`LARP_FG_LET_GO`, `00ca6b0`); cadence guard against stalls and hitches (`LARP_FG_CADENCE`, `1007597`); reset on unmarked camera jumps (`LARP_FG_CAMERA_CUT`, `82f9bf4`); own presents at interval 0 with tearing (`LARP_FG_PRESENT_NOW`, `feb5033`); a late pacer shows only the newest due picture (`LARP_FG_TAKE_DUE`, `4bc17a6`).
- `LARP_FSR_FG_VERSION` picks the FidelityFX frame-generation provider independently of the upscaler (`afcc18f`, lalatarkas).
- Even frame starts after a missed tick, and FSR 2x paced from GPU completion (`LARP_EVEN_PACING`, vendor; `c4c4647` by lalatarkas and `72a4ee1`).
- The layer's own swap chain has 3 buffers on AMD and keeps 2 elsewhere; `LARP_SWAP_BUFFERS=2..4` on any card (`e501110`, from larp-amd b4cab91).
- `LARP_4K_UI_PLANE=1` keeps the HUD as a separate plane with FSR frame generation at 3840x2160, with its back-buffer budget (`1e6f8c4`, lalatarkas).
- Fed heap in CPU-visible card memory (`LARP_HEAP_DIRECT`): unset, on for AMD cards (`5b8061e`, Revive #106), off elsewhere as before.
- `LARP_WAIT_SPIN_US=<1..200>`: the title's non-alertable WaitForSingleObject(Ex) poll briefly before blocking; off (not hooked) by default (`5b8061e`, Revive #106).
- Adaptive reads and uploads (`LARP_ADAPTIVE_IO`, vendor): DirectStorage staging floor by system RAM and capped default workers, spare upload arenas kept 60 s, late texture reads on a per-texture sharded pool; `LARP_DSTORAGE_STAGING_MB`, `LARP_STAGING_IDLE_MS`, `LARP_TEXEVENT_THREADS` apply on any card when set (`ff63505`, Revive #107).
- Tighter owned-copy slabs on cards under 10 GiB (`LARP_COPY_SLAB_TIGHT`, vendor); `LARP_COPY_SLAB=0` places every owned copy on its own (`9cd83d0`, `72a4ee1`).
- Sharper textures on AMD: the title's secondary LOD bias (`LARP_SECONDARY_BIAS`, vendor) and anisotropic samplers at 16x (`LARP_ANISOTROPY`; raised blobs are named apart, no name changes on NVIDIA) (`abd7f39`, after SousaTrashBin/larp).
- Shadow draws wait for their pipeline instead of being skipped (`LARP_SHADOW_WAIT`, vendor) (`35afbfb`, after SousaTrashBin/larp 908203b).
- `LARP_D3D12_DRED=hw` without auto-breadcrumbs when `LARP_DRED_HW_LIGHT=1` (`4a4dec9`).
- `LARP_FRAMETIMES=<file>`: every present interval written, for benchmarks (`2ca7a69`, ReVictory-RDNA3).
- Skip the title's Bink movies on request, the intro movie included: `LARP_SKIP_INTRO=1`, or `LARP_SKIP_BINK=1|all` (`9b0b63d`, MiniXS). Off by default.
- `LARP_DEFER_UPSCALER_RESET=1` keeps F10 upscaler and render-scale changes for the next start (`3c38fcc`, lalatarkas). Off by default.
- Resolution offers 5120x1440, 3840x1600 and 2560x1080 through the hosted any-resolution patches (`58caaa3`).
- `LARP_PIPELINE_LIST=1`: a fresh cache takes a shipped list of the title's pipelines, and `prepare-shaders` stores the containers it names from the user's own game files (`792daea`). Off by default.
- **Not ported yet:** the deferred swap of the BLAS a rebuilt-in-place top level holds (`9cd83d0`, a pre-release), the slotfree release hold with its t255 guard (`1d86ea3`, larp-amd PR #209), committed ray-query fields read only after a hit (`18c5722`), RADV wave64 facial animation (`50865a8`, Linux), the FSR frame-generation swap-chain proxy (`04d66b4`) and HUD-less capture (`cc81af5`, `4d0c6d9`), pacing from GPU completion (`9cbe23f`), DCC/HTILE kept on SRV layouts (`098203d`), the game's "Default" bindings (`19f5131`) and the Chinese F10 menu (`72a4ee1`).

### Ported from vodka-rdna v1.4.1-pre.1/pre.2 (JLVI 0.6.3)

[VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna) (GPL-3.0-or-later) `9cd83d0` (v1.4.1-pre.1) and `20b03d5` (v1.4.1-pre.2), by VGLALALA, layer side only (`crates/`, `apps/`); its launcher and scripts are not part of this entry. Each commit names its source. The rule of the earlier vodka-rdna ports holds: **an NVIDIA card keeps JLVI 0.6.2's paths**, and no translation, translator source or shader cache key changes on any card (no file of `larp-shader` is touched).

- **Card memory summary, long-run fields:** `placed_textures`, `placed_hosted`, `placed_hosted_mb`, `idle_lists`, `pooled_allocators` and `loose_windows` beside the fields vodka v0.7.4 added; the line keeps its own `ram_mb` (working set), vodka-rdna's private working set is not added, and a test checks that no field is named twice.
- **XeSS extras (`LARP_XESS_EXTRAS`, Intel Arc, experimental):** the title's reactive mask as XeSS's responsive mask (made readable as for DLSS), the Ultra Quality Plus preset up to 1.35x, and the layer's sharpening after XeSS. Unset, on with an Intel adapter and off on any other, where XeSS is JLVI 0.6.2's; `1`/`0` decide on any card. The XeSS context's line says `extras=`.
- **Diagnostic mode (`LARP_DIAGNOSTIC`, off):** the log's default filter `info,larp=debug`, up to `TRACE` when `LARP_LOG` asks, each line with its thread and source line; an unhandled exception's report names the thread, lists the modules loaded outside System32 (and the graphics drivers) and writes a minidump (`MiniDumpWriteDump`) to `LARP_CRASH_DUMP_DIR`, else beside the crash log; a panic always has its backtrace. `LARP_CRASH_LOG` takes the panics before the title's `crashes.log` is named. Off, the log and the reports are JLVI 0.6.2's. The three variables are runtime-only for the warm manifest.
- **Script hooks (`LARP_SCRIPT_HOOKS`, supported, empty):** a `;`-separated list of absolute paths of `.dll` or `.asi` files, each kept in a folder of its own, loaded with `LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH)` so the DLLs beside each one resolve from its folder first. Only the listed files load: no folder is searched; unset or empty, nothing loads and nothing is said. Independent of `LARP_MODS` (the `mods` folder still loads only with `LARP_MODS=1`) and of `LARP_NO_MODS`: `LARP_NO_MODS=1`, which JLVI's launcher always sets, turns off the `mods` folder only, and the listed hooks still load (vodka-rdna turned both off).
- **FSR on request and on AMD:** `LARP_FSR_VERSION` (`3.1`, `4.0`, a whole version) pins the FidelityFX upscaler provider, read as `LARP_FSR_FG_VERSION`; unset, the runtime's newest as before. On an AMD card, the upscaler's host resources (aliased copies among them) are resolved before the title's transitions to the dispatch's states; elsewhere the order is JLVI 0.6.2's.
- **`LARP_KEEP_SRV_LAYOUT=1` (off, `098203d` made opt-in by `20b03d5`):** the title's SHADER_RESOURCE layout is kept on the host (DCC/HTILE compression on AMD) instead of being widened to GENERIC_READ with COPY_SOURCE, and the layer's copies inside a title list (a cast view's copy, the pass recorder) bracket their reads from the layouts that list set, or are not made. Frame generation's input copies were bracketed already. Other readers of the layer are not covered: for trials on AMD only.
- **Already in JLVI, not ported again:** an explicit `LARP_MIP_BIAS` is never added to a DLSS bias (JLVI's samplers have one bias policy, `mip_bias`, off unless set); the RX 7600M XT (`0x73F0`) counted as RDNA 3; `LARP_HEAP_NONUNIFORM` by default on one program on RDNA 2 only, keyed on AMD hosts only; the portable face-rig replacement limited to AMD, Wine, wave64 and the portable heap slots; the effective kill policy and RDNA 2 flag in the AMD key (`hash_amd_settings`); the keyboard defaults and the first-key reading of single-key actions; the owned-copy slabs' heap dropped off the lock (#78); and from `9cd83d0` the pressure past the system's budget, the low-4GiB guard, the AMD global UAV barriers around ray tracing and the tighter copy slabs.
- **Not ported:** the FSR frame-generation proxy's ring of four HUD-less copies (JLVI has no swap-chain proxy path to rotate); the deferred swap of the bottom levels an in-place top-level rebuild holds (`9cd83d0`, ray tracing lifetimes, left for a measured change of its own); the Chinese F10 menu texts and the controller preset labels (no such menu here); vodka-rdna's launcher defaults (`lazy_pipelines` on, a `pipeline_workers` setting): the layer's defaults are unchanged.

### Ported on 13/12, evening (larpcity, MiniXS, larp-amd; off by default)

Nine ports on JLVI 0.6.0 (`12e39f1`), merged beside the vodka-rdna ports; each commit names its source commit and author. One is a pure fix and is on; every other change is behind a switch that is off unless set to `1` (`on`, `true`, `yes`): off, the path is JLVI 0.6.0's. Each switch says its state in the log at the start and is runtime-only for the warm manifest; none changes a translation, so no shader or pipeline cache is invalidated.

- **Render targets in a heap of their own (`LARP_COMMITTED_RT_PLACED_TEST`):** a one-sample 2D render target in R8G8B8A8_UNORM, _SRGB, B8G8R8A8_UNORM or R10G10B10A2_UNORM that would be committed is placed at offset 0 of a heap of its own, discarded and cleared to 0 on a queue of its own; a refused step makes it committed as before, and after a failed submission every later one is (larpcity #3285, PR #4573 by Rudra, `512cfb7a63`, `d063ce6aae`). On the NVIDIA driver of that issue, a committed one took three times its allocation size of card memory.
- **Alias copy plans checked (`LARP_ALIAS_CHECK`):** the copy plan of a view the title placed in a texture's memory in another format is checked at each use against the textures under the view now, and made again where their size, format, levels or layers changed (larpcity #1998, `5345a1c960` by egemego).
- **The pipeline hold ends when nothing moves (`LARP_PIPELINE_HOLD_STUCK`):** with pipelines waiting and none made for 180 s, the log says what the workers and the queue are at, and the title's hold for its pipelines ends (larp-amd 4.7.3, `3b762b7915` by iceboerg00; issues 1140 and 1142).
- **The weather hooks' risk said (`LARP_WEATHER_FIX`, unchanged, off):** the switch says its state at the start; when it is on, a warning names the device-removal crashes after which MiniXS v2.2.0-rc.4 removed these hooks (MiniXS PR #668, `c65610be70`, reports by RogueAnubis). Nothing is removed.
- **Windows' memory said at the start (`LARP_MEMORY_CHECK`):** RAM, commit limit and what is left of it, and the page files' sizes, with a warning when their size is fixed and RAM and page file together are under 56 GB (after larp-amd 4.7.3's launcher check, issues 1116, 1149 and 1151; written anew, that code not being published). A read only: nothing the layer does changes.
- **A released resource's kept views retired at once (`LARP_RETIRE_RELEASED_VIEWS`):** when the title releases a resource, its kept views are retired then, outside the views' lock, instead of holding its host copy for up to four sweeps (larpcity #6491, `3384f9f0` by ExzoTikStyle, after #4831 by ZorionTen and Altroo; fixes larpcity #4810).
- **Unsent mip levels read with streaming loads (`LARP_MIPS_UPLOAD_STREAM`):** a level not yet sent to the card is read from its write-combined upload memory with aligned AVX2 streaming loads where the processor and the rows allow (the same bytes in the same order), else as before (larpcity #6555, `fad4e5d2` by vanya890 with owsware).
- **Shader dumps keep the warm manifest (on):** `LARP_SHADER_SAVE=<folder>` is runtime-only, so a run that dumps shaders no longer starts cold (larpcity #6482, `485281ae` by mihalij).
- **WDDM residency priorities by tier (`LARP_RESIDENCY_PRIORITY`):** render, depth, frame-generation and sharpening targets and the card's placed-buffer heaps at HIGH; UAV resources and CPU-visible card memory between NORMAL and HIGH; read-only textures and streamed geometry chunks unchanged; upload, read-back and shared memory at LOW (MiniXS v2.2.0-rc.6, PR #679 by Androtim, `5cdc5e848b`, from larpcity #1450). `LARP_RESIDENCY_ALIAS_POOL` (the alias pool at HIGH, on, larpcity #4650) is runtime-only too now.

### vodka v0.7.1 merged (JLVI 0.6.1)

vodka v0.7.1 (`0585b40`) merged into JLVI 0.6.0 (`2c4f8cc`) with `git merge`. Where vodka now does what JLVI already did, one implementation is kept:

- **Ray-tracing builds past their range:** vodka's `build_write_size` and placement `capacity` replace JLVI's `build_writes` (MiniXS v2.2.0-rc.5, larpcity #6369); the capacity is JLVI's limit (`build_room`: the title's range, and the reserved span when there is one), the refusal keeps JLVI's warning, and JLVI's test runs against vodka's functions on both kinds of card. vodka's AMD rule for updates (`resolved_build_flags`) keeps JLVI's `updates_drop_compaction`. `LARP_RT_DEFER_UNMAP` keeps its default, `never`; vodka's new idle-unmap test uses the pieces' own queue (JLVI 0.5.2, A3).
- **Barrier merge rule** (`access_covers`, vodka #1320): the same line on both sides, JLVI's comment kept.
- **Mouse buttons released** (vodka #1125, MiniXS #671): one reconciliation, which also reads swapped buttons.
- **`LARP_COPY_SLAB`** (vodka #1634, vodka-rdna `72a4ee1`): vodka's reading, JLVI's log line and `LARP_COPY_SLAB_TIGHT`.
- **vodka-rdna ports** (`LARP_AMD_FAST_FP`, the R32_UINT classifier, the glass prepass policy, the two AMD branch folds): vodka's versions; `bitcode/opt/amd_folds.rs` is removed, vodka's `amd_branches` has its passes and tests. JLVI's AMD exclusions of `LARP_KILLS_GO_ON` stay on by default on AMD.
- **Heap pass echo** (vodka's `By::HeapPass`, from the same larp-amd source as `LARP_PASS_NO_ECHO`): vodka's skip always, JLVI's switch (off) on top of it.
- **Low address reservation:** vodka's `reserve_low4g_cushion` (on) is the one reservation; `LARP_LOW_VA_GUARD=1` only makes it earlier.
- **`LARP_RECORD_PRIORITY`:** JLVI's meaning and default (off; on from JLVI 0.6.2) are kept; vodka's render-phase raise is never taken by this variable.
- **`LARP_WARM_MANIFEST_SCOPED`:** vodka now keeps one warm manifest per identity (#1314), so the switch, still read and logged, chooses nothing.

Not taken: `launcher/`, `linux/`, `scripts/publish-mirror.ps1` and their tests.

### vodka v0.7.3 merged (JLVI 0.6.2)

vodka v0.7.3 (`8ae22b0`, which contains v0.7.2) merged into JLVI 0.6.1 (`7caab3a`) with `git merge`. vodka's launcher, its Linux launcher and their tests stay out of JLVI. Where vodka now does what JLVI already did, one implementation is kept:

- **Ray tracing data kept while the GPU can use it** (vodka v0.7.2, after vodka-rdna): vodka's generations, fenced TLAS publication and restored UAV barriers. vodka now makes the barriers around the builds global on every card and lets the view-heap slots of an ended top level go: JLVI's `LARP_RT_GLOBAL_BARRIERS` and `LARP_RT_SLOTS_LET_GO` (vodka PR #961), which did this on request, are removed. JLVI's `rtdiag` breadcrumbs, its oversize-build warning and `LARP_RT_DEFER_UNMAP` (never, by default) are kept.
- **Card memory past the system's budget:** vodka v0.7.2 raises the streaming pressure to 4 and lets empty heaps go after a second on every card; JLVI's `LARP_VRAM_OVER_BUDGET` (vodka-rdna `9cd83d0`), which did this on request, is removed.
- **BCPack:** JLVI already decoded with fast-bcpack 0.2.0 (larp-amd PR #855); JLVI's module is kept (`LARP_FAST_BCPACK=0`, fallback to JLVI's decoder for a stream the crate refuses, which also covers vodka's BC6H/BC7 control fallback). vodka's frozen copy of the old decoder and its parity tests are not taken; JLVI's `fast_tests` compare both decoders.
- **Owned-copy slabs released outside the lock** (vodka #1644, JLVI's A8 port of the same larpcity fix): JLVI's version, with vodka's order (fit checked before a heap is made).
- **Descriptor cleanup:** JLVI's quarter-at-a-time sweep stays the default; vodka's `LARP_STRIPED_SWEEP=1` is available, both through vodka's re-check under the entry's lock.
- **Texture compaction:** vodka's refusal history, limits and deadline, with JLVI's `LARP_TEXHEAP_TIGHT` and `LARP_D3D12MA_DENSER` on top (the denser search also fills vodka's revision snapshot).
- **DirectStorage:** vodka's burst workers and conditional wake-ups, with JLVI's adaptive staging and workers (`LARP_ADAPTIVE_IO`), its E-core placement and its panic-safe job runner.
- **Log file** (`LARP_LOG_FILE`, vodka v0.7.2): written beside JLVI's own log writer thread.
- **Translator priority:** vodka v0.7.3's `Demand` mode is the default (normal priority, raised only for work the title waits on, #2091). JLVI's `LARP_THIN_PRIORITY=highest` (or `2`) stays available, only when asked; it is not the default because a permanent raise is what #2091 removes on CPU-bound PCs.
- **Replacement shader `f0c91b4d2578f5bf`:** vodka's promoted bindings with JLVI's NaN-safe iris maths.
- **Texture compaction thread:** vodka v0.7.3 makes its worker the default; JLVI's `LARP_COMPACT_THREAD` (vodka PR #947) now chooses nothing (`LARP_COMPACT_TEXTURES=1` or `sync` keeps the look on the submission's thread).
- **Placed texture lookups (`LARP_TEXTURE_AT_CACHE`):** each thread's entries are now dropped when JLVI lets placed textures go (`LARP_PLACED_TEXTURES_LET_GO`, vodka PR #961), so an entry let go is never handed out again from the cache; needed now that the cache is on by default.
- **Tests:** vodka's `v072_cache_compat` keeps only its disk-format check (its other checks pin vodka's own translator and replacement digests, which JLVI changes by design); JLVI's loop-budget goldens are taken again on vodka v0.7.3's translator; vodka's translator-sources check leaves out JLVI's `@amd` and `@loop-budget` files, as JLVI's cache identity does.

Four settings are on by default from 0.6.2; each says its state in the log at the start and `0` (or `off`) turns it off: `LARP_RECORD_PRIORITY` (recording and frame threads raised as they start; its author reports crackling sound on some machines), `LARP_MIPS_UPLOAD_STREAM`, `LARP_RESIDENCY_PRIORITY` and `LARP_TEXTURE_AT_CACHE` (which now writes a state line).

vodka v0.7.2's experimental DLSS 5 Neural Rendering stays off unless asked (`neural_rendering = on` in `settings.ini`, or F10). Its openNR loader for RTX 20, 30 and 40 cards loads a third-party DLL (`dlss-nr-compat\nvngx_dlssnr.dll`, pinned by SHA-256) that JLVI neither ships nor downloads.

Version: JLVI 0.6.2.

## Vodka history (v0.7.3 and earlier)

The entries below are vodka's (by skuza). They describe vodka and its launcher; the launcher, the Linux launcher (vodka 0.7.1), its updater, its installer, its mirror and its community links are not part of JLVI.
## 0.7.5 - 1-click Reflex 2 Frame Warp runtime installer

**Upgrading from v0.7.2, v0.7.3, or v0.7.4?** Keep your existing shader cache. v0.7.5 preserves **100% of existing CPU VSH5 shader translations and cached PSO blobs** with **zero full shader rebuild**.

### 1-click Reflex 2 Frame Warp runtime (`nvngx_latewarp.dll`)
- **Get Runtimes integration:** Add `NVIDIA Reflex 2 Frame Warp 310.7` (`dlss-latewarp`, ~0.9 MB, NVIDIA Authenticode-signed `nvngx_latewarp.dll` 310.7.0.0 hosted on `skuza-oss/vodka-runtimes` and verified strictly by SHA-256) to **System -> Get Runtimes** in the launcher and to `scripts/get-runtimes.ps1` (`-Components DLSSLATEWARP`).
- **Automatic recommendation:** Enabling **Reflex 2 Frame Warp** on an NVIDIA RTX GPU now automatically includes `dlss-latewarp` in the launcher's recommended runtimes list so players can install it in one click.
- **Clearer guidance across all 13 locales:** Update the in-game F9/F10 missing-DLL status text, `docs/frame-warp.md`, and all 13 launcher translations to point directly to **Get Runtimes**.

## 0.7.4 - Zero-rebuild CPU & streaming overhaul, falling rain fix, Reflex 2 Frame Warp upgrade, MnK & stability fixes

**Upgrading from v0.7.2 or v0.7.3?** Keep your existing shader cache — v0.7.4 preserves **100% of existing CPU VSH5 shader translations and cached PSO blobs** with **zero full shader rebuild** (only the startup manifest index refreshes quickly on first launch from cached PSO blobs).

### Falling rain particles fix & opt-in Rain Fix
- **Fix missing falling rain streaks on promoted shaders:** Replace legacy D3D12 UAV barriers in `HostList::card_srv_padded()` and `HostList::card_constants_at()` with tightly scoped Enhanced Buffer Barriers (`shader_sync | SYNC_CLEAR_UAV | SYNC_COPY`, `ACCESS_UNORDERED_ACCESS | ACCESS_COPY_DEST` for sources; `SYNC_DRAW | SYNC_ALL_SHADING` for direct-list `DATA_STATIC_WHILE_SET_AT_EXECUTE` destinations — no `SYNC_ALL` or `ACCESS_COMMON` full-GPU drains) so 4-byte GPU-written weather particle counters are visible to `CopyBufferRegion`. Also handle raw-SRV reinterpretation of shape-10 typed buffers in `draw.rs`. Verified live on stock shaders with full airborne rain streaks and splashes.
- **Opt-in Rain Fix (`LARP_RAIN_FIX`, off by default):** Add a live F10 / launcher toggle (all 13 locales) that remaps non-mission seasonal wet weather presets to working rainy presets and keeps falling-rain intensity synchronized with weather blends while preserving scripted mission/cutscene weather and external FX overrides. Cache verified committed memory regions in a 16-slot `MappedCache` (invalidated on root pointer changes) so steady-state weather ticks make zero `VirtualQuery` syscalls and avoid Windows VAD lock contention (**35.90 FPS / 99% GPU** vs **35.80 FPS / 98% GPU** off on `city-spin`). Ported from [#2326](https://github.com/skuza-oss/vodka/pull/2326) (originally [#1652](https://github.com/skuza-oss/vodka/pull/1652) by `@kGierek`, adapted from Enlil / KetcappDev).

### Reflex 2 Frame Warp upgrade (Experimental, off by default)
- **Adaptive controller & mouse prediction:** Replace fixed-gain right-stick calibrators with adaptive `cam_rate` velocity tracking, smooth slow-pan mouse velocity blending, `even`/`span` timing normalization, `slow_fade` deadband, input-delay parity, and hardened reset/reversal suppression. Eliminates `"calibrating camera..."` dropouts on eased controller pans.
- **Sane opt-in defaults & DLSS Frame Generation pairing:** Keep `frame_warp` off by default, while enabling `WITH_FG`, `FG_FIELD`, pure-rotation `ORBIT=0`, `PITCH=0`, and 96 px mirrored `EDGE_PAD` when opted in (all remain env-overridable) on top of VODKA's analytic `RotationField` (`field.rs`), bounded fence-leased `margin.rs`, and strict Streamline tag-failure guards.
- **Live F10, reach control & honest telemetry:** Expose **Reflex 2 Frame Warp** and **Frame Warp reach** (`1.0°–4.0°`, default `1.9°`, `LARP_FRAME_WARP_MAX_DEG`) live in F10 and the launcher, unblock Frame Warp alongside 2×/3×/4× DLSS Frame Generation (keeping FSR/XeSS FG blocked with localized hints across all 13 locales), and show exact `WarpState` status in F9/F10.
- Adapted from [tomk134/vodka-fw](https://github.com/tomk134/vodka-fw) (Build 21, `0ede3b2`, GPL-3.0-or-later). Thanks to `tomk134` (`tomgks#1371`).

### CPU, streaming, ray tracing & audio performance (zero cache rebuild)
- **Command recording & draw hot paths:** Lock-free `List::state` and direct `thin::translate()` dispatch, 16-shard `LIST_COUNTERS`, stack `BARRIER_GROUPS`, `PromotedStageCache` with direct-CBV and cross-slot invalidation, yielding `read_record` spin budget (`128` spins with yield at `64`, adapted from `larpcity/larp#1419`), lock-free `HostHeap` bitsets (`larpcity/larp#888`), and `replay.rs` dirty fast-path.
- **Render-phase scheduling & 8C/16T audio stability:** Restore `Auto` `subrender_workers` in the launcher (preserving 6C/12T core-aware worker scaling), 4,096-slot `track_cell`, and Dynamic LPT scheduling + 4-way Lighting & Phase 11 splits + critical-path priority boost (`ABOVE_NORMAL` default, strictly below `+2` Opus/DSP & `+15` XMA/mixer) with CET-safe stubs and drain guards (adapted from `larp-more-better` / `cuddlyblanket/larp-frontier`, GPL-3.0-or-later). Restore `(logical / 4).clamp(1, 4)` Opus worker scaling and extend streaming/submission guardrails (`mips`, `dstorage`, `sendprep`) through `<= 16T` to eliminate audio crackling and `prep_ms` priority inversion on 8C/16T CPUs.
- **D3D12 host, RT/BVH & memory:** Lock-free `titleviews` seqlock + `SectionIndex`, release `safecopy::Step` elision (`larpcity/larp#1260`), non-target `TARGET_VIEW_EPOCH` filtering, collapsed `Host::submit` scans, `boost_mmcss_games` guard, sharded `heaps::POOLS`, single-pass RT `heap_structures` + 4-entry live cache + batched `publish_builds` + scoped UAV barriers (`larpcity/larp#6757`) + BVH TLS scratch, 3-level 64 KiB `PageBits` radix table in `watch.rs`, and opt-in `LARP_HEAP_DIRECT=1` direct GPU upload path (thanks to `@ddxsuperman` / `VGLALALA/vodka-rdna#79`).
- **Streaming, audio, HLE & build:** DirectStorage fast-driving starvation fix + 16-shard index + over-cap CRC32 skip, 6C/8C-safe FIFO sharded `texevents` + bounded mip/detile pools, Stream Pager refusal yield + bounded LIFO `WarmPool` + off-lock `VirtualFree` (`larpcity/larp#6659`, `#6758`), 32-shard `xmem` registry, shared-read XMA heap + active-slot bitsets + lock-free XApu slots + bit-exact AVX2 XMA FFT/overlap-add, default EcoQoS disable (`LARP_DISABLE_ECOQOS=0` to opt out) with independent `IGNORE_TIMER_RESOLUTION` fallback so the 5.3 ms audio mixer never silently loses timer-throttling opt-out, and release `codegen-units = 1`.

### Controls, display, stability & launcher UX
- **Keyboard & mouse fixes (`#1380`):** Discriminate safe-drilling from weightlifting via the drill control signature (adapted from `@Strykus` PR `#1084`) so gym clicks respond immediately while safe drills keep smooth analog pressure and survive transient F10/pause overlays; clarify the default `V` binding as **Map / View** with Quick Navigation (`D-Pad Down` + `Space`) and `F7` camera hints across all 13 locales; add NPC dialogue prompt/input regression coverage across Standard, Classic, and custom layouts.
- **Hardening & diagnostics (adapted from [Beer-by-Foxhound](https://github.com/readmet3xt-lab/Beer-by-Foxhound), GPL-3.0-or-later):**
  - Alt+Enter DXGI fullscreen hardening & automatic exclusive-fullscreen recovery across both plain and Streamline-wrapped DXGI factories (`b001b2f`).
  - Native 5K2K (`5120×2160`) indirect final-gather lighting split `SPLIT = 6` (`1f0317d`).
  - Controller **View + Menu** chord to toggle the in-game F10 overlay (`58ac30e`).
  - Process & system RAM/commit telemetry (`ram_mb`, `committed_mb`, `pc_ram_free_mb`, `pc_commit_free_mb`) in the 30-second `cardmem` summary (`8605958`).
  - Named camera-hook `abort_lost_return` crash logging to tracing and `crashes.log` (`9b40356`).
  - Atomic `settings.ini` and `bindings.ini` persist retry on transient Windows antivirus `PermissionDenied` locks (`7cfbd14`).
  - Deterministic `prepare-shaders` skipped-shader breakdown by normalized reason with hash prefixes (`3a862ed`).
- **Launcher, DLSS 5 & localization:** Add Japanese (`ja`) localization (bringing total to 13 languages), DLSS 5 **25%** scale preset, workstation RTX DLSS 5 support (`#2255`), and 18 zero-rebuild community PRs covering shader discovery, streaming, Windows checks, and Linux launcher scripts.

## 0.7.3 - Zero-rebuild RTX 40 tile fix, all-RTX DLSS 5, streaming & CPU pacing, unified Linux launcher

**Upgrading from v0.7.2?** Keep your existing shader cache — v0.7.3 preserves all v0.7.2 CPU shader translations and cached pipelines with **zero full shader rebuild** (only the two guarded NVIDIA sun-tile compute pipelines compile once in milliseconds and stay cached).

**Upgrading straight from v0.7.1 via the launcher?** v0.7.3 automatically restores any missing promoted shader sidecar files skipped by the older v0.7.1 updater on startup and before launch.

### RTX 40 dark 16×16 tile hotfix & `shader-replace/` protection
- Route the two affected NVIDIA sun-tile compute shaders (`2f03a2df10503cef` depth processor and `9991e29feaa26e3e` sun-tile classifier) through unpromoted bindings (`lean = true`) on NVIDIA without altering global shader translations or rebuilding the rest of the pipeline cache, keeping v0.7.2's promoted-binding FPS gains everywhere else. Thanks to `@PandaChanMan` (`PandaChanMan#1221`) for isolating `2f03a2df10503cef`.
- Fix promoted-binding runtime cache and write-ordering bugs in `draw.rs` and `host.rs`: expire CPU-padded piece snapshots on GPU writes, use exact range-aware pending-write overlap checks for same-list GPU writes, prevent unrelated barriers from forcing uncached CBV copies, and refresh texture readiness without evicting cached buffer descriptors.
- Harden `shader-replace/` integrity end-to-end: reject incompatible resource dimensions, conflicting shift fields, corrupt bundled DXIL, and mismatched promoted sidecars at runtime; verify the bundled pack against its SHA-256 fingerprint in PC Setup; quarantine stale files with rollback on update failure; auto-restore missing v0.7.2+ promoted sidecars on upgrades from v0.7.1; and use a safe explicit sidecar allowlist for future launcher updates.

### Experimental DLSS 5 Neural Rendering on all RTX GPUs (RTX 20 / 30 / 40 / 50)
- Add a dual native Neural Rendering backend (opt-in, off by default):
  - **RTX 50:** Uses NVIDIA's signed NGX runtime (`dlss/nvngx_dlssnr.dll`).
  - **RTX 20 / 30 / 40:** Uses a strict SHA-256-pinned direct openNR compatibility loader (`dlss-nr-compat/nvngx_dlssnr.dll`, `310.9.16.0`, requires NVIDIA driver 610.88+ and native Windows) with zero global Authenticode weakening and no OptiScaler proxy.
- Wire optional 1-click **DLSS 5 Neural Rendering** downloads into **Get Runtimes**, extracting only the SHA-256-verified DLL for each backend. Updated launcher UI, F10 overlay text, and all 12 translations.
- Thanks to [clshortfuse](https://github.com/clshortfuse/openNR) for openNR, [ShyVortex](https://github.com/ShyVortex/dlss-unlocked/releases/tag/NR-v0.10.11) for the packaged binaries, and `@Git-Uzair` / `@morphberry` for the earlier compatibility investigation.

### Streaming, driving stutter & CPU/frame-pacing improvements
- **GPU detile scratch pool (`#1310`):** Expand card-heap scratch arenas to 16 MiB (covering 4096×4096 BC7 mips), add VRAM-aware burst caps, fix the arena re-pinning livelock across in-flight frames, and trim idle arenas. Add opt-in `VODKA_BATCH_DETILE=1` wave batching.
- **2× faster BCPack decompression (`#470`):** Integrate pinned `fast-bcpack 0.2.0` with byte-identical `dstorage` cache keys and batched `store.rs` writes (16 MiB cap). Thanks to [SergeAx](https://github.com/skuza-oss/vodka/pull/470).
- **DirectStorage & mip maintenance:** Add up to two below-normal overflow burst workers on ≤12-thread CPUs, convert the mip map lock to `RwLock` with atomic kept-byte tracking, default mip compaction to background worker slices with deadline cursor advancement, and offload GPU heap teardown to `larp-heap-release` (capped at 256 MiB pending and bypassed under memory pressure).
- **CPU scheduling & `thin_wait_ms` tail latency (`#2091`):** Switch command-list translator priority to demand-driven inheritance (`PriorityMode::Demand`) so translators stop preempting title workers on CPU-bound rigs, enable early-priority and largest-first dispatch by default (`WORKER_QUANTUM=1`), move `back_list()` off the queue lock, and apply core-aware subrender worker defaults (6 on ≤12T, 7 on 14T, 8 on ≥16T). Matched prologue tests on Ryzen 5 7600 + RTX 3070 measured **+4.4% heavy-scene FPS, −14.3% median p99 frame time, and −34 MiB Bind VRAM** vs v0.7.2.
- **Host D3D12 barriers & descriptor safety:** Fix descriptor sweep publication timestamp ordering, reduce barrier/cleanup allocations, and add opt-in `VODKA_SCOPED_BARRIERS=1` scoped waits (adapted from [@frizzynero](https://github.com/nerofrizzy)'s Whiskey work).

### Audio, Linux & stability
- **Unified cross-platform Linux launcher:** Retire the legacy Python/Tk `linux/launcher.py` and make the shared Tauri `vodka-launcher` the single launcher on Windows and Linux (preserving `run.sh`, `common.sh`, Proton logging, and settings migration). Thanks to [dim-ghub](https://github.com/skuza-oss/vodka/pull/1820).
- **SMT audio stability (`#416`):** Fix XMA buffer lifetime, atomic context updates, independently pinned decoder input ranges, and strict overlap rejection so synchronous audio notifications no longer stall the mixer.
- **Proton/Wine watchdog diagnostics (`#1889`):** Add opt-in `LARP_TITLE_WATCHDOG=lock-retry` backoff and semaphore diagnostics.
- **RDNA review:** Reviewed [vodka-rdna](https://github.com/VGLALALA/vodka-rdna) through `v1.4.1-pre.2` (`20b03d55`) and confirmed existing VRAM pressure and ray-tracing lifetime changes remain covered. Thanks to `@ddxsuperman` (VGLALALA).

## 0.7.2 - Launcher redesign, shader performance, memory use and ray tracing stability

**Upgrading from v0.7.1 on Windows?** Run `VODKA-Setup.exe` or extract the full `vodka-win64.zip`, including `shader-replace/`. The v0.7.1 updater skips the new shader binding files. If you already used it, v0.7.2 automatically uses translated shaders for incomplete replacements. Install the full package to restore all four optimized shaders.

The v0.7.2 launcher includes `.cbvs`, `.srvs`, `.tsrvs` and `.tuavs` in future updates and checks for missing files. The Linux archive includes them too.

### GPU and shader performance
- Bind eligible shader resources directly through the D3D12 root signature. Set `LARP_PROMOTE_BINDINGS=0` to disable promotion. Update four replacement compute shaders and their binding sidecars to match. Thanks to [@frizzynero](https://github.com/nerofrizzy) for the direct bindings and shader work in [Whiskey v0.1.1](https://github.com/nerofrizzy/Whiskey/releases/tag/v0.1.1).
- Share constant buffers across command lists through `CardConstPool`. Keep at most 32 MiB of spare buffers and cache up to 48 lightweight lists per queue type. This avoids roughly 600 MiB of extra Bind VRAM seen with per-list buffers in development tests.
- Recover early depth testing for eligible pixel shaders (`LARP_EARLY_DEPTH_RECOVER`). Select compiler profiles per shader and skip wave and lighting work when no lane needs it.
- Pair lanes in selected shadow shaders. Thanks to [megafist-dragon](https://github.com/skuza-oss/vodka/pull/468) for the local shadow work and @frizzynero for the paired versions.
- Combine adjacent texture transitions and compatible barriers on the same command list (`LARP_TRANSITION_RUNS` and `LARP_COALESCE_LIST_BARRIERS`). Track each depth texture and its color copy separately so writing one pair leaves unrelated copies in sync.
- Read consecutive `s_buffer_load` values in groups of up to four while preserving address wraparound. Adapted from [Arkenoz](https://github.com/skuza-oss/vodka/pull/1088).
- Restore shader compiler settings after a translation failure so the next shader on the same worker starts with its own settings. Thanks to [hodenbaer](https://github.com/skuza-oss/vodka/pull/1505).
- Store promoted bindings in the VSH5 shader cache and check each entry against a BLAKE3 digest before loading it. Upgrading from 0.7.1 rebuilds CPU shader translations once. Keep your existing cache.

### VRAM, memory and streaming
- Check streamed memory releases against the pages actually committed. Thanks to [borxR](https://github.com/skuza-oss/vodka/pull/1689).
- Limit the pager to 64 MiB of returned pages by default on PCs with 16 GiB of RAM or less. Trim spare heaps sooner on systems with less RAM. Thanks to [JamesCicada](https://github.com/skuza-oss/vodka/pull/1675).
- Compact textures only when a fuller heap in the same pool has room for them. Skip repeatedly refused moves without holding up other textures. Thanks to [JamesCicada](https://github.com/skuza-oss/vodka/pull/1675), [hodenbaer](https://github.com/skuza-oss/vodka/pull/1580) and [HailLucifer666](https://github.com/skuza-oss/vodka/pull/1678).
- Let streaming pressure reach level 4 when VRAM use exceeds the budget. This allows nearby textures to drop detail under pressure and releases eligible spare heaps after one second of inactivity. Thanks to [allanmst4-source](https://github.com/skuza-oss/vodka/issues/1905) for the RX 6600M report, [Testgithub-cpu](https://github.com/skuza-oss/vodka/pull/1377), [hodenbaer](https://github.com/skuza-oss/vodka/pull/1541) and [VGLALALA](https://github.com/VGLALALA/vodka-rdna/releases/tag/v1.4.1-pre.1).
- Check for cold NVIDIA driver cache pages after bursts of pipeline compilation during gameplay on Windows. Trimming these pages frees RAM and leaves the cache files on disk intact.
- Set `LARP_DSTORAGE_PRIORITY=match` to let storage workers match the command list translators' priority. Set `LARP_ADAPTIVE_MIP_LIMITS=1` to adjust texture job limits together when frames fall behind. Both options are off by default. Thanks to [marquezinii](https://github.com/skuza-oss/vodka/pull/1276) for the priority change and [adaptive limits](https://github.com/skuza-oss/vodka/pull/1296).
- Add opt-in tests for preloading cutscene and related pipelines (`LARP_CUT_PSO_PRELOAD=1` and `LARP_WARM_SIBLINGS=1`), splitting descriptor cleanup across passes (`LARP_STRIPED_SWEEP=1`) and reusing spare space at the end of upload buffers (`LARP_UPLOAD_TAILS=1`).

### Ray tracing and D3D12 stability
- Keep each generation of ray tracing data unchanged and available while the GPU can still use it. Publish a rebuilt top-level acceleration structure only after its GPU fence completes. Restore missing UAV barriers around geometry decoding, builds and copies. Thanks to [Bebew31](https://github.com/skuza-oss/vodka/issues/1568) for the RX 7900 XTX report.
- Release replaced GPU heaps after dropping the allocation lock so other workers can continue while the driver frees memory. Thanks to [VGLALALA](https://github.com/skuza-oss/vodka/pull/1644), [Yahiake](https://github.com/larpcity/larp/pull/6276) and [VictoryX-dev](https://github.com/VictoryX-dev/Revive/pull/110).
- Thanks to [@ddxsuperman (VGLALALA)](https://github.com/VGLALALA) for the ray tracing lifetime, barrier and VRAM pressure work in vodka-rdna. Reviewed [v1.4.1-pre.1](https://github.com/VGLALALA/vodka-rdna/releases/tag/v1.4.1-pre.1) (`9cd83d07`) and [main at `098203d4`](https://github.com/VGLALALA/vodka-rdna/commit/098203d4).
- Skip compaction of updatable ray tracing structures on NVIDIA under Wine and Proton. Thanks to [lysergia25](https://github.com/larpcity/larp/pull/6204) and [dekrom](https://github.com/larpcity/larp/pull/4021).
- Release DXIL validator COM objects before unloading their DLL. Thanks to [Assaf112](https://github.com/skuza-oss/vodka/pull/1711).
- Use the correct D3D12 layout values when mapping barriers for compute command lists. Thanks to [kench3n](https://github.com/skuza-oss/vodka/pull/1659).

### Experimental DLSS 5 Neural Rendering
- Add Neural Rendering for GeForce RTX 50 cards on native Windows. It is disabled by default and costs FPS and VRAM. Enable DLSS, FSR or XeSS upscaling and supply an NVIDIA-signed `dlss/nvngx_dlssnr.dll` locally. VODKA does not bundle or download the model.
- Render to a separate output texture, handle HDR10 highlights in the conversion shaders and preserve Frame Warp. Adjust Neural Rendering in the launcher or F10 in all 12 languages. GPU timing stays local. Neural Rendering sends no remote telemetry.
- Adapted from [bangforyourbuck-sudo](https://github.com/skuza-oss/vodka/pull/479) with capability checks, debouncing of settings changes and local timing from [somacoder](https://github.com/skuza-oss/vodka/pull/272). Thanks to [Git-Uzair](https://github.com/larpcity/larp/pull/579) and [morphberry](https://github.com/larpcity/larp/pull/3157) for the original work, [Giuseppe Barchetta (giuseppe99barchetta)](https://github.com/larpcity/larp/pull/3190) for HDR and [Jx275](https://github.com/larpcity/larp/pull/5231) for resolution scaling.

### Launcher and Linux
- Guide first-run setup through folder checks, save imports and shader preparation. See what still needs attention on Play, search Settings and check conflicting bindings. The redesigned launcher is available in all 12 languages.
- Check your PC and installed components in System. Preview save slots before importing, back up saves and restore a previous backup from Saves.
- Filter Logs, see recovery steps on Play after a crash and review diagnostics with private details redacted locally.
- Add a Quick Play desktop shortcut, remember window placement between launches and open Fluxer and Ko-fi from the sidebar.
- Share the Windows Tauri launcher with an optional native Linux preview. Platform adapters handle paths, setup and launching through Proton or Wine. Tk remains the default on Linux. In archives that include the preview, run `./vodka-launcher-native` to try it. Adapted from [dim-ghub](https://github.com/skuza-oss/vodka/pull/1820).
- Guard the launcher's Update action while another operation is running. Keep a `last-run.log` when Proton drops console output. Override the log path with `LARP_LOG_FILE`. Thanks to YusufDemirtasGit for the [updater](https://github.com/skuza-oss/vodka/pull/1898) and [Proton logging](https://github.com/skuza-oss/vodka/pull/1890) changes.
- Reuse the warm pipeline list after changing the frame rate cap or memory logging. Thanks to [sanleesam](https://github.com/skuza-oss/vodka/pull/1873).

### Keyboard and controls
- Keep actions reachable when `AutoPadLayout` would assign the same key twice. The launcher and game now read older custom bindings literally unless the file explicitly enables automatic layout changes.
- Keep the current action and prompt until you release a held key if a layout rescan would move it.
- Recover each key separately after closing F10. Limit how long a missed release can block that key while letting unrelated keys work immediately.

### Prologue measurements (diagnostic)

Ryzen 5 7600 and RTX 3070 8 GiB at 1080p with DLSS Quality, hardware ray tracing, a 60 FPS cap and frame generation off. We compared two candidate runs with a saved v0.7.1 run. Times start at the first DLSS frame.

| Scene | v0.7.1 FPS | v0.7.2 median FPS | Second run (F1_02) FPS | Mean GPU busy time per frame, baseline to candidate median |
| --- | ---: | ---: | ---: | ---: |
| Prologue, 15–75 s | 52.07 | 56.42 (+8.4%) | 56.77 (+9.0%) | 19.12 → 16.63 ms (−13.0%) |
| Heavy exterior, 15–40 s | 45.44 | 51.44 (+13.2%) | 52.20 (+14.9%) | 21.81 → 18.53 ms (−15.1%) |

Peak VRAM stayed close to v0.7.1. The second run used 6,880 MiB overall and 144 MiB for Bind, compared with 6,889 MiB and 142 MiB on v0.7.1. The first run peaked at 6,910 MiB overall and 153 MiB for Bind.

**These results are preliminary.** Both runs had outstanding pipelines and the separate visual check dropped an indirect execution. We couldn’t confirm matching rendering. The first run’s 1% low fell from 32.72 to 28.37 FPS and the second reached 33.87 FPS. Peak resident RAM rose from 10,317 MiB to 21,973 and 18,438 MiB. These runs don’t establish a repeatable performance gain.

## 0.7.1 - Particle fix, Linux launcher, shader preparation and stability

### Startup, streaming and audio
- Keep the previous complete texture visible if an in-place detail change runs out of GPU memory or fails to load every requested array slice. A complete later read can restore missing levels.
- Show a launcher hint when repeated zero-filled archive reads precede the matching game crash. Thanks to [sabir00311](https://github.com/skuza-oss/vodka/issues/1346) for the bridge report.
- Reject inconsistent or oversized save reads before returning data to the game. Thanks to [borxR](https://github.com/skuza-oss/vodka/pull/1324).
- Show the missing DLL and function in the launcher when a fatal import error stops Play. Thanks to [YCX81](https://github.com/skuza-oss/vodka/pull/1327).
- Stop before gameplay if Direct3D 12 initialization fails. The launcher reports the device error and distinguishes missing enhanced barriers from a failed capability query.
- Preserve the untouched end of an archive read when a verified retry returns fewer bytes than the failed decode.
- Reserve space for early game allocations on Windows and release it on demand. If Windows denies access to NVIDIA's model cache, skip Streamline initialization and keep DLSS upscaling available. Thanks to [DriifterSelf](https://github.com/larpcity/larp/pull/736) and timorjay (#979).
- Count uncompressed file reads against the streaming memory limit. Reuse bounded scratch buffers and command storage between requests. Thanks to [eyyun](https://github.com/larpcity/larp/pull/1544), [suicidal](https://github.com/larpcity/larp/pull/1984) and [erdtreefaithful](https://github.com/larpcity/larp/pull/339).
- Avoid dropping texture detail while the streaming pool is growing to meet demand. Read back only uploaded texture levels and slices, including when textures move. Skip optional cache cleanup when a streaming worker is busy. Thanks to Ki4o112 (#1199, #962).
- Keep audio decode commands in order, handle overlapping audio buffers and prevent invalid samples from contaminating reverb. Thanks to [JonasGMorsch](https://github.com/larpcity/larp/pull/3858) and [liam-mcelhaney122](https://github.com/larpcity/larp/pull/5132). Crackling on some SMT systems remains under investigation.

### Frame pacing and shader preparation
- Use the same graphics settings for Balanced shader preparation and Play when identifying warm pipelines.
- Keep offline WARP shader validation on the software device when loading draw history and cached shaders.
- Fix a compiler error in two replacement shaders on versions of DXC that reserve the name `matrix`. Thanks to [CreativeNa](https://github.com/skuza-oss/vodka/issues/1323) and [phantrieu2006-blip](https://github.com/skuza-oss/vodka/pull/1343).
- Keep separate lists of warm pipelines for up to eight configurations that share a cache. Switching back to a previous configuration can reuse its list. Thanks to [wh0am-i](https://github.com/skuza-oss/vodka/pull/1314).
- Keep translated shaders usable when the disk cache cannot save them. Prepare Shaders reports incomplete writes, and gameplay keeps the bytecode in memory until a matching copy is available on disk. Thanks to [@frizzynero](https://github.com/nerofrizzy) for the in-memory fallback in [Whiskey v0.1.1](https://github.com/nerofrizzy/Whiskey/releases/tag/v0.1.1).
- On NVIDIA GPUs under Windows, check for cold driver shader cache pages sooner when startup runs low on physical RAM. This leaves the cache files on disk intact.
- Resume preloading graphics pipelines when memory recovers so a brief dip in available RAM no longer pushes all remaining work into gameplay.
- Add [opt-in Frame Warp experiments](docs/frame-warp.md) for camera prediction, screen edges and DLSS frame generation. Frame Warp remains disabled by default. Thanks to [tomk134](https://github.com/tomk134/vodka-fw/tree/02792df2492a711c77b4903384f251dcb30741f6).
- Check for fragmented texture heaps sooner when the GPU approaches its placement limit. Thanks to Arkenoz (#1008).
- Preserve shader precision through divisions and their inputs when computing positions, depth or checks for nonfinite values. Adapted from Arkenoz (#1141).
- Skip redundant zero checks when scaling integer color channels in shaders. Thanks to Arkenoz for identifying the cost of these checks (#1065).
- Reuse buffer address limits across shader reads while keeping bounds checks on each offset.
- Keep the shader scan progress moving while workers process a full queue. Resume discovery when memory recovers, even if a busy driver has yet to finish a pipeline.
- Let rendering workers keep reading existing buffers while another worker allocates a new one. Recheck memory ownership before sharing it and keep alternate views alive while they are in use.
- Let shader workers resume as memory recovers even if other workers are still inside the driver. Report which pipelines are still pending during a long startup. Thanks to hodenbaer (#1201).
- Keep shader preparation controls and errors visible during setup. Check the shader cache subfolder before starting and flag empty scans or a completely failed pipeline pass as incomplete.
- Keep an explicit 40 FPS cap when the game requests a 60 Hz interval at startup or after a display change. Thanks to Anon0ne (#1073, #1023).
- Reset FSR history on the next successful frame after a missed upscale. Discard stale frame generation inputs when recording stops or a command list is reused. Thanks to ilovetoscam (#1143).
- Show when low available RAM or Windows commit capacity limits compilation workers during startup and shader preparation. The limit lifts as memory recovers (#1195).
- Preserve pipeline history after an interrupted write. Reuse warm pipelines when changing resource placement or command recording options. Thanks to Shweepsi (#1188), ilovetoscam (#1097) and mihalij (LarpCity #6192).
- Allow troubleshooting GPU copy allocations with `LARP_COPY_SLAB=0`. The default stays enabled. Thanks to [VGLALALA](https://github.com/skuza-oss/vodka/pull/1634).

### Controls and launcher
- Keep R and Ctrl separate when the Standard on-foot layout temporarily hides reload. The interaction prompt follows your existing binding. No binding reset is needed.
- Use the displayed keyboard buttons on the vehicle radial wheel without triggering lean or handbrake shortcuts.
- Clear scripted trigger pressure and unread keyboard and mouse taps after a brief focus loss, including when the game regains focus between input polls.
- Disable automatic on-foot layout changes in Controls or F10 if your custom bindings already account for the game's pad layout. Vehicle controls remain independent. Preserve quick map clicks when mouse messages arrive late. Thanks to hodenbaer (#1201, #1202, #218).
- Return control after closing F10 even if stick drift or an unrelated held key prevents neutral input. Keep blocking the closing press until release. Thanks to oVolkra (#1118) and chooranBaba (#1078).
- Release mouse buttons when the window misses a button-up event. Show the direct A binding before the sprint shortcut on shared prompts. Thanks to Kal0s-design (#1125) and the reporter of #1137.
- Edit the bindings Play actually uses, preserve Focus when saving older layouts and detect external edits before overwriting them. Thanks to Shweepsi (#1110, #1180).
- Wait for GPU detection when selecting an automatic frame generator. Correct unavailable multipliers and improve translated setup, shader and update messages. Thanks to Shweepsi (#1187, #1181, #1131).

### Radeon
- Add an opt-in check for five pixel shaders linked to Radeon device hangs. Set `LARP_KILLS_GO_ON=rdna-exclusions` to let discarded pixels exit early in those shaders. Thanks to [VGLALALA](https://github.com/VGLALALA/vodka-rdna/pull/63). Hardware validation is pending.
- Skip the car glass shader on RX 6000 during preparation and play to avoid a reported driver hang near the end of startup. Car windows may appear dark or flicker on affected cards. Selected RX 7000 cards keep the shader. Thanks to [VGLALALA and the vodka-rdna contributors](https://github.com/VGLALALA/vodka-rdna/releases/tag/v1.3.0).
- Apply the RDNA 3 shader defaults to the Radeon RX 7600M XT, whose device ID falls inside the older RDNA 2 range.
- Use more conservative lighting math on Radeon while keeping v0.7.0's default optimization passes on RX 9000 devices with IDs `7550` and `7590`. Use `LARP_AMD_FAST_FP=0` to force conservative math on those cards. Thanks to [VGLALALA](https://github.com/VGLALALA/vodka-rdna/pull/76) for identifying the device-specific behavior.
- Adjust shadow classification, animated geometry and ray-tracing updates. Adapted from [larp-amd via vodka-rdna](https://github.com/VGLALALA/vodka-rdna/commit/6b35050b130eefdf4b68892ef5d2a2736d383bab) and [LeagueRaINi's work](https://github.com/iceboerg00/larp-amd/pull/1026).
- Keep buffer views available while the GPU can still read them. Check buffer types and strides before loading data. Thanks to [lemonteaau](https://github.com/iceboerg00/larp-amd/pull/209) and [vodka-rdna](https://github.com/VGLALALA/vodka-rdna/commit/1d86ea3ea2bd69f633267c6d9b104220730f236f).
- Use per-lane resource selection in one shader on RDNA 2 to avoid a reported driver crash. Adapted from [Clancy](https://github.com/ka1qux/clancy-larp/tree/d2050385f5f13f4beded0bcc384a51bb8c446dd9).
- Add a facial animation shader for compatible Radeon Wave64 devices on Proton and Wine. Thanks to [iws322112](https://github.com/larpcity/larp/pull/183), [lanjak](https://github.com/larpcity/larp/pull/5459), [lucasreis1](https://github.com/VGLALALA/vodka-rdna/pull/51) and m0rsec for the matching source and RX 7900 GRE test (#1192). These Radeon changes still need hardware verification in VODKA.

### CPU and rendering
- Keep particle emitters matched to their own textures and positions on 32-lane GPUs by pairing single-wave compute shaders that update multiple group-memory counters in order, eliminating intermittent blinking and wrong-textured particle cards (such as flashing smoke plumes).
- Avoid a possible GPU hang when two halves of a compute wave reach different numbers of barriers in a loop. Keep the existing decal replacement available when those lanes cannot run together. Thanks to [brunofgmag](https://github.com/larpcity/larp/pull/4326), [lysergia25](https://github.com/larpcity/larp/pull/6131), [christopear](https://github.com/larpcity/larp/pull/6131#pullrequestreview-6313566458) and [Yahiake](https://github.com/larpcity/larp/pull/6509). This translator change refreshes the CPU shader cache once.
- Correct the layout of 3D textures that span multiple depth blocks, including cloud textures. Match the depth of each streamed mip level to its source. Thanks to [oVolkra](https://github.com/skuza-oss/vodka/pull/991) for the layout fix.
- Keep an existing complete 3D texture visible when a streaming request leaves part of its replacement unwritten.
- Keep submissions together when the game needs to read a texture back from the GPU. This targets exposure flashes. Thanks to CUWF (#1048).
- Preserve broader GPU memory access when combining barriers. Thanks to Adham (@DoMaBOY, #1320).
- Stop padded fog tiles from taking slots needed by visible tiles. Thanks to [geektechniquestudios](https://github.com/larpcity/larp/pull/2998) and [rinsrevenge](https://github.com/skuza-oss/vodka/pull/404).
- Add an opt-in test for sun-shadow tile flags with `LARP_SUN_TILE_PACK=1`. Thanks to [@frizzynero](https://github.com/nerofrizzy) for the packing correction in [Whiskey v0.1.1](https://github.com/nerofrizzy/Whiskey/releases/tag/v0.1.1). It remains off by default pending visual checks.
- Batch checks for overlapping memory writes and reuse command list storage during submission. Thanks to victorportelada for the batching idea (#1019).
- Size ray-tracing geometry for a full rebuild if an update no longer fits the previous layout. Recheck that the backing memory is available before building.
- Skip redundant buffer descriptor checks while keeping later writes visible. Batch adjacent reads of table constants when a single range check covers them safely. Adapted from [larp-amd](https://github.com/iceboerg00/larp-amd/commit/9fc9808c00c3ed28ab7eeccb53e10101b77e18b3), larp-amd-refined and [SnakeD's work](https://github.com/larpcity/larp/pull/5409).
- Combine repeated GPU checksum work without expanding the ranges copied back to memory. Release idle buffer copies in batches and reuse matching pipeline keys at startup. Thanks to [Xyzstk](https://github.com/larpcity/larp/pull/3392), [ExzoTikStyle](https://github.com/larpcity/larp/pull/6291), ZerefDragnee1l and [mlmarcus](https://github.com/larpcity/larp/pull/2905).
- Allow rendering workers to look up existing memory windows concurrently. Creation and invalidation stay serialized. Adapted from [Jardiim's work in Clancy](https://github.com/ka1qux/clancy-larp/commit/b51bd24aae2f928233ba80d99d30b49026e88532).
- Extend the optional direct-upload paths to the first write on supported hardware. Keep queued uploads when a copy is pending or the GPU cannot map the buffer. Adapted from Clancy's [buffer](https://github.com/ka1qux/clancy-larp/commit/b7352bf0) and [heap](https://github.com/ka1qux/clancy-larp/commit/25f21397) changes.
- Full and Balanced shader preparation now check the replacements selected for gameplay, including screen-effect settings. The original translations stay cached.
- Add two opt-in CPU settings for testing. `LARP_RECORD_PRIORITY=1` raises the priority of threads during render recording within the existing title priority cap. `LARP_TEXTURE_AT_CACHE=1` lets each worker reuse recent texture lookups. Both default to off. Thanks to [ka1qux](https://github.com/ka1qux/clancy-larp/commit/9be9ccfce900fce2cf2a6fd839461632db4b7141) and [Bud-Open](https://github.com/larpcity/larp/pull/1279).

### Water reflections
- Keep full-resolution coordinates when sampling previous water reflections and split large full-resolution dispatches at the GPU group limit. Thanks to PoolBoyVI for the history correction (#1285).
- Keep the scene color used by water separate from other render targets when the GPU memory budget allows. This targets colored dots near waterlines. Thanks to [Clancy](https://github.com/ka1qux/clancy-larp/commit/adae0edb2aa023db6ed8b7077fefecb594787cb6).
- Prepare the game's reactive mask for DLSS and restore its original state after upscaling or Ray Reconstruction. Adapted from [ZerefDragnee1l's work](https://github.com/larpcity/larp/pull/1558). Shimmer in bright nighttime reflections remains under investigation.
- Check the game's invalid-ray flag before using fallback colors and prevent overlapping writes in the full-resolution water pass. This targets bright fringes near water at night. Thanks to TibixDev ([larp-amd #720](https://github.com/iceboerg00/larp-amd/pull/720)).
- Correct the full-resolution water dispatch and tile coordinates at Ultra global illumination, and restore finite reflection ranges for the supported 1.0.2.1 build. Thanks to aqu1nex (#533), Nerr and sov87.
- Keep your shader cache. Shader translations rebuild once after this update. Compatible driver pipeline blobs can still be reused.

### Linux
- Launch from an x86-64 Linux desktop with a dedicated portable archive. Select Proton or Wine, configure graphics, check the installation, install the verified shader compiler and export recent logs. The game runtime still runs through Proton or Wine. Linux gameplay compatibility varies by GPU and driver.
- Prepare shaders from the desktop or terminal in Full, Balanced or Fast mode using the same prefix and cache as Play. The desktop reports skipped shaders and pipeline failures.
- Prefer recent GE-Proton installations across Steam and system directories, then Proton Experimental. Explicit `PROTONPATH` still takes priority. Thanks to HadesX23 (#1103) and XiRIseven (#204).

## 0.7.0 - Camera controls, background saves and experimental Radeon support

### Camera and launcher
- Resize the F9 performance overlay from Graphics or F10 → Picture to keep more of the HUD visible. Thanks to Christopher-Sundeby (#936).
- Accept both `vodka nv-profile` and `vodka nvprofile` so third-party launchers can use either spelling. Thanks to rinsrevenge (#906).
- Suggest verifying game files when repeated `packs.rpf` read failures immediately precede the matching crash (#927).
- Include the interface and tile padding when expanding Series X ultrawide back buffers. At 5440×1440 the output alone exceeded the old budget by 512 KiB (#940).
- Choose 3440×1440 directly in Resolution. VODKA applies the ultrawide fixes automatically. Thanks to pskocir (#933).
- F10 saves Reflection Quality changes for the next launch to avoid a live renderer reset reported before a crash (#931). Ultra remains available.
- Roll back to a previous stable VODKA release from Game & Paths. Verify the download and matching launcher and runtime before replacing files. If file replacement fails or Windows cannot start the new launcher process, the updater tries to restore the previous files.
- Choose Full, Balanced or Fast shader preparation. Show progress during discovery, explain incompatible processors, and offer optional GPU crash details.
- Adjust first-person FOV in Graphics or the F10 menu on the supported 1.0.2.1 game executable. Use Default for the original view. The slider uses horizontal degrees at 16:9.
- Manage native mods and detected VISE plugins and scripts from **Mods**. Check folder conflicts and disable native mods separately.
- Added shortcuts to repair Direct3D 12 or choose a supported game folder when startup fails. Opening the shader cache now waits for folder changes to save. Thanks to Altroo (#602, #634).
- Start on Play, review PC recommendations in the background, and find save imports and shader files directly from Game & Paths. Check required paths before preparing shaders.
- Use consistent switches, keyboard navigation and localized labels. Runtime recommendations follow graphics settings and flag files that need repair.
- Detect incomplete bundled shader packs, retain shader preparation results, and prevent multiple keys on single-key actions. Keep existing save locations and recognize more save folder layouts.
- Increased the default worker stack on Windows to prevent stack overflows during shader translation and gameplay. Thanks to rinsrevenge (#905).
- Scan large shader files in smaller chunks to limit memory use during preparation.
- Windows Setup now estimates its size from the packaged files, skipping scans of installed mods and caches. The updater writes all files before replacement and preserves files changed by another program during rollback.
- Release scripts check for NSIS early, handle bracketed checkout paths, restore unset build variables in PowerShell 7 and stop before pushing to the mirror if GitHub release lookup fails.

### Compatibility preview
- Added experimental Radeon support based on VGLALALA/vodka-rdna, with contributions from SousaTrashBin, ReVictory-RDNA3, shadow9owo and LarpCity. Shader preparation and play use the same adapter policy.
- Backported reflection and ray tracing fixes from vodka-rdna v1.2.3, including work by SousaTrashBin and frontier.
- Restored the car glass shader on selected RX 6000 and 7000 cards. It stays off by default on RX 9000 and unrecognized Radeon cards. Radeon texture remapping now waits for outstanding GPU copies.
- Added a Radeon shader compiler safeguard from iceboerg00 and vodka-rdna. On native Windows, certain read faults in `amdxc64.dll` during shader preparation or play now return a pipeline creation error. Affected effects may still be missing.
- Added experimental Linux command-line support through Proton with umu or Wine with vkd3d-proton. A compute test passed on integrated Radeon graphics under Windows. Gameplay on Linux and Radeon still needs testing.
- CPU shader translations will rebuild once. Keep your existing cache so unaffected driver pipelines can be reused.

### Stability and controls
- Correct the allocation of local ray-traced shadow samples and the handling of shadow masks on GPUs that process 32 lanes at a time. These changes target grainy columns and square blocks in shadows.
- Prepare the Super Resolution fallback when Ray Reconstruction first succeeds and enough GPU memory is available. Discard old reflection inputs on a camera reset.
- Reduce repeated work when checking large NVIDIA shader-cache mappings, preparing graphics descriptors and waiting for command lists.
- Reuse GPU scratch buffers by size within the existing memory limit. Thanks to Altroo (#909).
- Release the audio mixer lock when no output is available. Thanks to SlyWater (#930) and larpcity/larp#211.
- Skip redundant Ray Reconstruction work and refresh its inputs when a complete set of render targets follows an incomplete one. Thanks to Altroo (#695).
- Limit how long upload requests wait for another thread to reserve memory. Thanks to otormund (#677).
- Control aircraft throttle with W/S and pitch with Shift/Ctrl. Press G for landing gear. Rebind these controls from the launcher or F10.
- Reuse command buffers and free pending uploads when a recording is discarded. Avoid reading a released resource when clearing a graphics descriptor (#910).
- Prevent delayed work from running on a newer request after the game reuses an asynchronous operation. Thanks to s3lverd (larpcity/larp#4913).
- Reduce repeated work when uploading data and looking up texture descriptors. Release excess temporary storage after large batches.
- Added an optional memory threshold for extra GPU copies. Thanks to dazacode (#919), larpcity/larp#1162 and Kelvaroq.
- Use smaller texture memory blocks when the GPU budget is tight. This reduces unused space without lowering texture detail.
- Identify crashes inside the AMD shader compiler during shader preparation when Windows reports the faulting module.
- Keep the original crash report when C++ exception details are missing or unreadable, or when the launcher closes its log pipe (#894).
- Include copy time and data volume in individual hitch reports to help investigate frame drops (#315).
- Prevent copied button prompts from reusing character IDs and handle cache folders with missing path components.
- Auto now accepts PlayStation input alongside idle controllers and sends vibration to one controller at a time. Thanks to rinsrevenge (#898).
- Hold and adjust LT and RT independently on the keyboard, including in single-trigger minigames. Use U for LT and O for RT. Add Alt outside detected trigger pairs. Thanks to joldibaev (#667) and fuloskop (larpcity/larp#1579) for the analog trigger work and ideas (#619, #650, #891).
- Driving and motorcycle prompts now account for handbrake, horn and lean bindings. On the standard layout, use **X** for controller X and **E + X** for Right + X. Space remains the handbrake (#920).
- When the launcher detects an existing TrueKeys installation, Play routes mouse input through the game window unless you chose a different route. Thanks to rinsrevenge (#400).
- Choose **Auto**, **Native** or **SDL** under **Controls → DualSense Controller → PlayStation input**. Try SDL if your controller stops responding (#862, #924). Thanks to Altroo (#635).
- Write saves on a separate worker so the game can keep rendering during disk writes. Save operations stay in order and report success only after the files are committed.
- Preserve old saves during migration, keep deleted slots from reappearing and rank imports by the newest readable save. F10 keeps unrelated settings and lets you retry failed saves.
- Limit background pipeline work when memory runs low, check memory separately for used and unseen pipelines, and wake workers that can run queued jobs. Count failed jobs so compilation can finish after a worker error.
- Shut down the game when its window closes or disappears to reduce crashes on exit.
- Apply mouse sensitivity shortcuts only after saving succeeds. Preserve edits made in the settings file.
- Log a warning when save storage or quota checks fail, without including file paths or player identifiers (#942).
- Check each listed save file before pruning an older version. Stop imports with unreadable save containers and show which ones need another backup (#886).
- Allow Shift to trigger repeated taps on foot when assigned to both Run and Auto-Sprint. Keep Enter available for menus.
- Follow the active controller layout for keyboard and mouse play. Keep menu confirmation separate and use N for the horn by default so leaning with Ctrl stays quiet.
- Respect zero Vibration & Haptics Strength and clear queued controller effects. Improve mouse input during long frames.
- Retry failed archive reads and recover short zlib trailers only when the full record and checksum verify. Thanks to ifaftertime for the report (#827).
- Fixed a cause of striped reflections when Global Illumination is set to Ultra. Thanks to MarkPorohnja (#902) and zeldapkmn (larpcity/larp#5225).
- Corrected ray start distances, shader rounding and texture detail queries for array textures. Thanks to Jaerin (#893).
- Extended the indirect lighting dispatch limit to cover native 4K. Thanks to jokinclown1 (#502), KleynArt (#601) and upstream LarpCity. Diagnostic builds flag oversized lighting requests when command lists are reused. Thanks to rinsrevenge (#904).
- Reduced memory use during pipeline preparation, removed redundant work, and fixed stale descriptor handling. Rewrote the tiled shadow shader to address runaway driver memory use on Blackwell. Older and unrecognized packs retain the workaround on Windows drivers 616.00 through 620.99. Thanks to ly05010419 (#939), jstBRA (larpcity/larp#5603) and KleynArt (#585).
- Improved save recovery, storage checks, audio fallback, Windows startup errors and ultrawide output handling. On the supported Series X 1.0.2.1 executable, enable the optional parachute recovery guard with `LARP_PARACHUTE_GUARD=1`.
- Improved driving input, short clicks, trigger minigames, and the accuracy of frame-time and frame-generation readouts.

### Contributors
- Shadow rendering, upscaler fallback and CPU optimizations adapted from Xmarc / recompdev's Tequila v0.2.0. Thanks to Hoernchen (larpcity/larp#3958), megafist-dragon (#468), ZerefDragnee1l (larpcity/larp#3765) and vaststudios (#641, #669).
- Windows ultrawide tests — fromthemoonx (#564). Linux build testing — portastorta.
- Keyboard tap tests — mihalij (larpcity/larp#3596) and byburak3525 (larpcity/larp#3364). Camera research references — ChuangHoward902 and erfet.
- Keyboard flight controls — Altroo (#656) and rinsrevenge (#896).
- Deferred command recording and recycling — Altroo (#844, #889).
- Launcher translations and coverage tests (#842) and log attachment checks from #830 — kstaff123.
- Upload batching and descriptor lookups — Altroo (#758, #870) and parts of mpea3’s overlap handling (#435).
- Texture memory sizing — adapted from huesss (#793), with measurements informed by x0sman (#547) and the hospital report (#871).
- Paths, cache and decoder tests, prompt graphics and crash reporting — kstaff123 (#834, #835, #836, #837, #861).
- Installer, release scripts, updates and save recovery — kstaff123 (#828, #829, #858, #859) and SovietBearz0r (#848).
- Pipeline preparation and shutdown — kstaff123 (#857), Altroo (#743, #854), rinsrevenge (#385, #402) and vaststudios (worker scheduling from #670).
- Shader preparation, diagnostics and launcher fixes — v8816 (#805, #806), Altroo (#737, #804), MaybeMeibeMaybi (#819), rinsrevenge (#411) and kstaff123 (#838, #839, #840).
- Launcher, packaging and saves — Nickollasgarroio (#790), Yoshi-233 (#749, #752, #755, #776), Altroo (#600, #612, #613, #628, #634), druvrmenon (#788) and rinsrevenge (#399).
- Linux and graphics — XiRIseven (#204), freasy (#356), theolindqvistcode (#745, #746), justr4mzi (#527), KleynArt (#585, #591), Robilol (#598), Altroo and outcome (#651), adwen-007 (#729), rison1337 (#443), OmarAlaaeldein (#721), and vaststudios (#641).
- Pipelines and shaders — Altroo (#698, #701, #708, #716, #726, #765, #780, #783), Yoshi-233 (#754, #766, #767, #768, #771, #773, #774) and brunofgmag (#503).
- Input and stability — borxR (#802), LarpCity, aqu1nex (#528, #532), joldibaev (#667), Yoshi-233 (#769), Sans0001010 (#719) and bakdakonusuruz (#556). Some contributions were adapted or used for regression coverage.

## 0.6.3 - First menu input and reflections

- Fixed the first menu ignoring keyboard, mouse and controller input during startup compilation on supported builds. Thanks to the players who reported this in #756 and #781.
- Loading still waits for queued graphics work before gameplay. Unsupported builds retain the earlier startup check.
- Restored 16-pixel alignment for scaled DLSS to address lines on reflective surfaces (#807). At 3440×1440, Balanced now uses 2000×832 again. Native DLAA stays at the selected resolution.
- The shader pack is unchanged. Shader translation cache invalidation is 0%.

## 0.6.2 - Smoother aiming, Series S DLAA and Arabic support

### Smoother camera zoom
- Fixed a recurring hitch when zooming in to aim. The game now reuses recently decoded textures and avoids making rendering threads wait on unrelated texture updates.
- In our 11-zoom test on one PC, the median of the slowest frame per zoom fell from 62.8 ms to 45.1 ms. Over the full 44 seconds, frames slower than 60 ms fell from 14 to zero. We used the same 1080p DLSS Quality settings in both runs. Other causes of stutter can still occur.

### Easier setup
- The launcher follows your Windows display language on first use. Choose a different language in Settings → Game & Paths. Existing language choices stay in place.
- Added Arabic with a right-to-left layout. Translated more settings, PC checks, progress messages and buttons across all 13 launcher languages. Raw logs stay in their original language.
- Shortened setting descriptions. Moved detailed DLSS tuning and the sharpening filter to Advanced.
- Save imports check the new files before moving your saves and keep a backup. A blank `vodka-portable.txt` beside the launcher enables portable settings.
- PC Setup checks the game executable and counts pagefiles across drives. A declined administrator prompt is reported as a failure. The pagefile button changes only the pagefile.
- Crash notices preserve GPU error codes and distinguish internal errors from low video memory. The launcher can recover from a missing custom bindings file. It reloads settings if saving fails.

### Graphics and controls
- Texture streaming improvements include work by s3lverd, LarpCity #4910, qwe4559999, LarpCity #5400 and MrHumanRebel, LarpCity #5698.
- Renamed Off to Game Default (TAAU). This keeps the built-in upscaler. Existing settings stay the same.
- Added experimental Series S DLAA through **2560×1440** with DLSS. If memory checks fail, the renderer uses Quality. Both profiles now use pixel-accurate DLSS sizes. The launcher previews each mode’s input resolution and F9 shows the actual input and output.
- Reduced memory use when saving pipelines and avoided unnecessary work when binding textures. The game can reclaim more video memory after switching DLSS modes. Frame generation now reports when it fails to restart.
- Addressed crashes involving texture data and simultaneous memory allocations. F9 now distinguishes video memory use, target and budget.
- Fixed vehicle radio and horn controls, controller prompts, duplicate controller input and mouse clicks when switching back to the game. Saved keyboard bindings reload during play.
- Keep your shader cache. This update invalidates 0% of translated shaders and leaves replacement shaders unchanged. The warm-start list refreshes for the new executable.

### Other fixes
- Shader preparation reports progress during discovery and skips unrelated files on the second pass (Altroo, #690). Existing shader and pipeline caches remain valid.
- The van door minigame now recognizes mouse movement without holding Alt (joldibaev, #683).
- PC Setup leaves shader removal to its own button. Cleanup and updates preserve notes, backups and unrelated files. The updater checks for missing or empty executables before writing files (rinsrevenge, #398, Altroo, #632 and #637).

### Development
- Added Windows checks for pull requests and local builds, parallelized replacement shader compilation and tightened release package checks. The launcher permits esbuild's install step with pnpm 11 (rinsrevenge, #353).

### Community contributions
Thanks to everyone who contributed fixes, translations and testing. This build adapts work from the following pull requests.

- Altroo — #603, #614, #615, #616, #629, #630, #631, #633, #652, #653, #654, #655, #657, #659, #682, #688
- Anon0ne — #664
- aqu1nex — #529
- bangforyourbuck-sudo — #467, #472
- Bauboy — #558
- cergo666 — #313
- ChildishKauai — #692
- Dark3581 — #345
- Excaliburcccc — #276
- Fentom — #703
- Kal0s-design — #363, #364
- rinsrevenge — #360, #367, #369, #370, #371, #373, #376, #377, #384, #386, #387, #388, #389, #390, #391, #392, #393, #394, #396, #397
- xiuyanawa — #294
- Zerohoon00 — #281

Additional thanks to megumiss for the original Simplified Chinese translation, SlickAmogus for alias-pool work, fromthemoonx for save import testing, and rtho782, deebsy and vMohammad24 for upstream texture and allocation fixes.

## 0.6.1 - Nightclub lighting and aiming stutter

- Fixed bright blocks in nightclub fog by restoring the original lighting shader. Updates also ignore the affected file left by 0.6.0 (#663, #675).
- Reduced texture loading stalls that can cause frame drops when aiming or during gunfights (#680). Thanks to iPixzl for the texture streaming work adapted for VODKA.
- Keep your shader cache. Only pipelines that used the affected shader need to rebuild.

## 0.6.0 - Frame pacing, streaming and cutscene transitions

### Rendering and memory
- VODKA keeps DLSS Super Resolution available while Ray Reconstruction runs. When the first upscale uses Ray Reconstruction and the GPU has enough spare memory, VODKA prepares the fallback early. This reduces the risk of a pause when a cutscene needs Super Resolution. The renderer still checks that lighting and surface data are current.
- Fixed a startup race that could discard previously used graphics pipelines. Lazy Pipeline Compilation now prepares compute pipelines and previously drawn graphics during loading to reduce the risk of the opening cutscene dropping into an unfinished world during a long stall.
- Previously drawn pipelines and shadow casters load ahead of gameplay while memory permits. The runtime checks free RAM and Windows commit headroom before retaining more. Some startup work may take longer in exchange for fewer pipeline builds during play.
- Added GPU texture detiling, sparse texture allocation on supported hardware and compaction under VRAM pressure. Released unused shader data after warmup and reduced redundant graphics barriers.
- Reduced heap creation during busy transitions by allocating textures in larger blocks when VRAM permits. Limited GPU detiling scratch space to 16 MiB. Bursts can fall back to CPU detiling. Optional texture compaction now checks memory pressure before inspecting heaps and skips busy streaming queues.
- Fixed copy-queue and texture mapping races, shoreline color fringes and invalid ray-tracing geometry. Updated the volumetric lighting shader.

### Scheduling and diagnostics
- Fixed a delay where waiting on a CPU fence could start graphics-device initialization before there was any GPU work to finish.
- Adjusted command-list translation priority and CPU power policy. On supported hybrid CPUs, background decompression and in-game pipeline workers can use a separate set of efficiency cores. Worker counts now account for the processors available to the frame threads.
- Added timing details for long frames and reasons for DLSS Frame Generation pauses. The timing fields can overlap across threads. See the README for tuning and troubleshooting.
- These changes target stalls. Results depend on scene, driver, available memory and cache state.

### Installation and cache
- Use **VODKA-Setup.exe** for a per-user Windows install or **vodka-win64.zip** for a portable install. Verify either download with **SHA256SUMS.txt**. Existing portable installations can continue using the launcher updater.
- **Keep your existing cache.** The shader translator is unchanged from 0.5.5. The new executable refreshes the warm pipeline manifest and changed shaders can rebuild affected pipelines. The first launch can take longer.

### Credits
Thanks to the upstream larp and LarpCity contributors, OceanDrive, DarlingLucia, rison1337 for the shoreline fix (#443), and Xmarc / [recompdev](https://github.com/recompdev/tequila) for Tequila's scheduling, pipeline retention and hitch diagnostics work. VODKA adapts those changes with its own memory limits and camera-data checks.

## 0.5.5 — Warm Pipeline Manifest, Red Smoke Compiler Fix, Ray Reconstruction Moiré Fix, 16:10, Languages & Launcher Polish

> **First launch after upgrading (~5–7 min one-time, >92% cache preserved):** Fixing the `narrow_guarded_selects` shader compiler bug triggers a one-time CPU DXIL re-translation and recompiles only the ~5% of pipelines (`~5,520` of `107,356`) whose DXIL actually changed — **over 92% of your existing D3D12 pipeline blobs remain cached on disk**. Every launch after that uses the new **Warm Pipeline Manifest** (`warm-manifest-v1.bin`) and completes startup in **~10 seconds**.

### Startup Speed & Pipeline Caching
- **Near-instant warm launches via `warm-manifest-v1.bin` (ported from `larpcity/larp`):**
  - Persists a validated mapping from title pipeline keys to on-disk blob hashes (`crates/larp-gpu/src/pipeline/manifest.rs`), skipping ~97% of already-cached graphics pipelines (`~104,665` of `107,356` in ~70 ms) without re-translating shaders or rebuilding host descriptions (`LARP_WARM_MANIFEST=0|1|verify`, default on).
- **Hide "Compiling pipelines" banner option (#223):**
  - Added **Hide Compiling Pipelines Banner** in **Settings → Graphics** (`LARP_HIDE_PIPELINE_BANNER=1`) to hide the top-of-screen banner while background compilation continues.

### Visual & Shader Fixes
- **Fixed red/orange smoke & explosions at night and indoors (#222 — huge credit to Heyguys34 for isolating `6a17862db2c70793` and the `FOLD` pass):**
  - Fixed a live-arm corruption bug in `narrow_guarded_selects()` (`crates/larp-shader/src/emit/bitcode/opt.rs`) where dead `select` instructions (`uses == 0`) mutated operands shared with live arms during the backward pass, stripping the `Texture3D` volumetric ambient Red channel on `ptfx_PS_alphathreshold_mv_uvdistort` and ~5,500 affected pipeline permutations.
- **Fixed bright screen-door moiré in DLSS Ray Reconstruction (PR #242 by @Jaerin):**
  - Preserved the signed normal-to-view dot product in `crates/larp-gpu/src/rr/convert.rs` and clamped `saturate(abs(NoV))` inside `EnvBRDFApprox2` so back-facing normals no longer collapse to grazing angles.
- **Cleaned retired shader overrides from the release package (#227):**
  - Excluded 13 retired `.dxil` files from `vodka-win64.zip` (now ships 163 active shaders instead of 176).

### Frame Generation & Display
- **Fixed `frame_generator = xess` in `settings.ini` silently falling back to DLSS FG (#265):**
  - `dlssfg::ask_generator()` now retains `3` (`xess`) and `xefg::asked()` falls back to `settings.ini` when `LARP_XESS_FG` is unset.
- **Cleaner DLSS-G re-arm & fewer sync-present mutex skips (#227):**
  - Split `dlssg_rearm()` into a clean two-frame `Off → On` transition to eliminate same-frame duplicate `slDLSSGSetOptions` calls.
- **16:10 resolutions & auto-ultrawide support (PR #233 by @SixEyedVixen):**
  - Added `3840×2400`, `2560×1600`, `1920×1200`, `1680×1050`, and `1280×800` presets with automatic `larp-ultrawide` scaling and proper UI plane backbuffer budgeting.
- **Dynamic Default resolution label (#227):**
  - Resolution dropdown now shows `Default (3840×2160 · Series X)` or `Default (1920×1080 · Series S)` dynamically based on the active console profile.

### Languages, Controls & Launcher Quality-of-Life
- **In-game Language selector + 12-language Launcher UI (#231, building on PR #137 by @megumiss):**
  - Added **Game Language** in **Settings → Game & Paths** (`LARP_GAME_LANGUAGE`, supporting all 13 title locales via `GetUserDefaultLocaleName` and `XPackageGetUserLocale`).
  - Added **Launcher Language** selector supporting 12 languages: English, Simplified Chinese, Traditional Chinese, Spanish, Portuguese (Brazil), French, German, Russian, Italian, Polish, Turkish, and Korean.
- **Auto-minimize launcher while playing:**
  - Automatically minimizes `vodka-launcher.exe` when the game starts and restores it on exit (default on; helps prevent WebView2 from interfering with NVIDIA Instant Replay / ShadowPlay).
- **Configurable Texture Retention Cache Budget in Launcher (#263):**
  - Exposed **Texture Retention Cache Budget (MiB)** (`LARP_KEPT_MIPS_MB`) under **Settings → Advanced** so 16–32 GB GPUs can keep more streamed texture mips resident in VRAM.
- **Right-stick minigame KBM prompts & control-enabled detection:**
  - Replaced `(R)` right-stick prompt glyphs in KBM mode with `Mouse` / directional mouse labels (`crates/larp-game/src/prompts.rs`) and upgraded `native_actions.rs` to check the title's per-control resolved enabled bit (`[control + 0x158] & 2`).

## 0.5.4 — 8 GB VRAM DLSS Frame Gen Hotfix, 32 GB Compile RAM Guard & PC Setup Pagefile Fix (No Shader Recompile)

Drop-in hotfix over `v0.5.3` with **zero shader or pipeline cache invalidation** (all `v0.5.3` compiled shaders and pipelines stay intact):

- **Fixed DLSS Frame Generation shutting itself off past ~7 GB VRAM on 8 GB GPUs:**
  - Accepted `sl::Result::eWarnOutOfVRAM` (`39`) in `slDLSSGGetState` alongside `slDLSSGSetOptions` (`dlssg_result_ok`). Previously, Streamline's non-fatal VRAM warning made `dlssg_state()` return `None`, causing the stuck-FG watchdog to shut off working DLSS Frame Generation every 90 frames.
- **Fixed physical RAM exhaustion / pagefile thrashing during startup pipeline compilation on 32 GB PCs (#239):**
  - `wait_for_commit_headroom` now monitors both virtual commit (`ullAvailPageFile`) and available physical RAM (`ullAvailPhys`), throttling extra bulk compile workers whenever either drops below 2 GiB until both recover above 3 GiB, and caps default 32 GB RAM worker concurrency at 8.
- **Fixed false PC Setup pagefile free-space warning when the pagefile is on a non-`C:` drive (#236):**
  - PC Setup now reads the actual configured drive(s) from Windows `PagingFiles` / `ExistingPageFiles` instead of always checking free space on `C:`.

## 0.5.3 — Stability, Mouse Smoothness, Visual Fixes, GPU Crash Prevention & Faster Startup Compiles

> **Partial pipeline rebuild on first launch:** The mirror makeup shader fix (`larpcity/larp` #3260 + #3261) triggers a quick one-time CPU DXIL re-translation and rebuilds ~6,000 affected pipelines through the GPU driver (~93% of existing pipeline blobs remain cached on disk). Startup worker scaling has also been upgraded to speed up that rebuild.

### Mouse & Camera Smoothness
- **Fixed mouse camera stepping/stutter at locked frame rates:**
  - Spawned a dedicated `HWND_MESSAGE` raw-input thread (`vodka-raw-mouse`, `RIDEV_INPUTSINK`) so raw mouse reports accumulate in real time instead of beating against the title's once-per-frame `PeekMessageA` pump (`LARP_MOUSE_RAW_THREAD=0` opt-out, automatic fallback).
  - Packed `(dx, dy)` into an indivisible lock-free `AtomicPair` and extended multi-camera latch sharing across the same engine tick (`ENGINE_TIME_MS`).
- **Fixed fast mouse-turn motion-vector breakup (#117 — ported from `larpcity/larp` PR #3362 / SASKOMANDO):**
  - Removed the title's ~330 deg/s camera turn-rate clamp (`0x87_52D4`, opt-out `LARP_TURN_LIMIT=1`) so DLSS/XeSS and Frame Generation get accurate motion vectors during quick flicks.

### Visual Fixes
- **Fixed mirror makeup turning faces dark and glossy (#199 — ported from `larpcity/larp` PRs #3260 + #3261 by @iPixzl):**
  - Routed compact pixel exports to the enabled `SV_Target` rows (`CB_SHADER_MASK`) and bounded the decoration blur's scalar table SRV reads so out-of-bounds reads return zero as on console.
- **Fixed blue/red/purple haloing & outlines around water and edges (#215 — ported from `larpcity/larp` #1816 by @hasmangreg & @ivorycrayon):**
  - Bounded host alias-pool overlaps to each pair's common console bytes scaled to host size (`LARP_ALIAS_OVERLAP_LIMIT`, default on).

### Stability, Crashes & GPU Device-Removed Prevention
- **Fixed GPU device-removed (`0x887A0005` / `0x887A0006`) & async-compute illegal state barriers (#206, #165, #220):**
  - Stopped `PreludeWork::Fills`, `card_constants_at`, and `own_use`/`own_back` from emitting graphics-only resource states (`GENERIC_READ`, `PIXEL_SHADER_RESOURCE`, etc.) on `D3D12_COMMAND_LIST_TYPE_COMPUTE` command lists, hardened compute enhanced-barrier sanitization, and added an **Async Compute Queue** toggle in **Settings → Advanced** (`LARP_ASYNC_COMPUTE=0` when off).
  - Ported 11 upstream stability fixes from `larp` / Clancy `v1.7.1`: cross-queue RT ordering (`rt_read`/`rt_write` in `Touch::meet`), `PERFORM_UPDATE` BLAS geometry/flag validation (`#5464`), owned `Shifts<B>` backing buffers + `VIEW_SLACK = 4096` for typed buffer views (`#5488`/`#5522`), post-refresh `HeapPass` stamp publication (`#5504`), relay-merge `write_mapped`/`take_stored` + off-lock shadow retirement (`#5122`/`#5470`), `wcheap` read-lock unlock guard (`#5466`), unaligned `Bytecode` reads in `create_stream` (`#5473`), `QueuedRequest` `IDStorageFile` lifetime pins (`#5461`), and `xasync` completion queue/routine retention (`#5490`).
- **Fixed pipeline compilation worker deadlock on low commit headroom (PR #209 adapted, thanks @Ioneelll):**
  - Moved `wait_for_commit_headroom` before popping work so workers `>= 2` never sleep while holding queued pipelines, exiting cleanly once bulk startup finishes (`COMMIT_LOW_BYTES = 2 GiB`, `RESUME_BYTES = 3 GiB`).
- **Faster & safer startup pipeline compilation (ported from `larpcity/larp`):**
  - Scales startup menu-hold workers up to 100% of logical cores capped by installed RAM (4 on 16 GB, 6 on 24 GB, 12 on 32 GB, 16 on 64 GB, 24 on >64 GB; extra burst threads exit once gameplay begins) and accepts `LARP_PRELOAD_THREADS` / `LARP_PRELOAD_CPU` alongside `LARP_PIPELINE_WORKERS`.
- **Fixed 8 GB VRAM FPS collapse after 15–20 minutes (#210 — PR #186 by @Pharex38):**
  - Restored `D3D12_RESIDENCY_PRIORITY_HIGH` on alias-pool heaps for `<10 GiB` GPUs (`LARP_RESIDENCY_ALIAS_POOL`, default on).
- **Fixed XeSS FG + NVIDIA Reflex sleeper contention (#224):**
  - Automatically pauses raw NVAPI Reflex while Intel XeSS Frame Generation runs its own XeLL pacer (`LARP_REFLEX_WITH_XEFG=1` opt-in override).
- **Fixed DLSS-G stuck recovery & out-of-VRAM error code (#205, thanks @ghosted111):**
  - Corrected `RESULT_WARN_OUT_OF_VRAM` from `24` (`eErrorExceptionHandler`) back to `39` (`eWarnOutOfVRAM`), fed persistent `dlssg_state() == None` failures into stuck-FG recovery, and logged `dlssg_rearm()` results.
- **Fixed MFG-Unlocker 3×/4× detection on RTX 20/30/40 (#198, thanks @ancodctrl):**
  - Detects loaded MFG-Unlocker DLLs so 3×/4× stays selectable on older RTX cards (`LARP_MFG_STREAMLINE_MOST=1` opt-out, while still honoring `stepped_down_max`).
- **Fixed live F10 frame-rate cap changes applying the previous value (#219, thanks @41437y):**
  - `apply_live_fps()` now applies the new interval immediately and guards against stale `SetFrameIntervalX` calls from the title during commit.
- **Fixed DirectStorage audio/streaming slowdown on busy CPUs (#185, thanks @zaafonin):**
  - Restored decompression worker priority to `THREAD_PRIORITY_NORMAL` (while keeping audio threads protected at `HIGHEST` / `TIME_CRITICAL`).
- **Slab backing for oversized ray-tracing BLAS (#158 — RT fix from PR #178 by @Jaerin):**
  - Added dedicated slab backing for oversized bottom-level RT acceleration structures while keeping `LARP_WAIT_PIPELINES` non-blocking by default.
- **Fixed 1 px-short borderless window when tearing is disabled (#207 — PR #196 by @endcerro):**
  - Stopped `LARP_NO_TEARING` and oversized swap chains from forcing the 1 px-short composed borderless mode (`LARP_BORDERLESS_COMPOSED=1` opt-in).
- **Cross-platform release zip entry paths (PR #179 by @endcerro):**
  - Release archives now use forward-slash `/` paths cleanly on Windows PowerShell 5.1.

## 0.5.2 — DLSS Frame Gen Pacing Fix, Explicit VSync, Deferred-List Crash Fix, RT Compaction, Weather Fix & Community PRs (No Full Shader Recompile)

Drop-in update over `v0.5.0`/`v0.5.1` with **zero shader-translator cache invalidation** (all `v0.5.0` compiled shaders stay intact; only the single particle light-atlas replacement shader `2561af9577c47289` recompiles):

- **Fixed DLSS Frame Generation pacing, camera jumpiness, random cut-outs & inflated FPS overlay (#156, #157, #161):**
  - Restored the proven Streamline 2-buffer swap-chain and tagging path (re-enabling RTX 50 hardware flip metering and eliminating the `v0.5.0` sync-present mutex sawtooth), with optional `LARP_SL_BUFFERS` (`2..=8`, default `2`).
  - Expanded the DLSS-G input copy ring (`COPY_SLOTS = 12`), persisted `slDLSSGSetOptions` step-down so Ada/Ampere cards never churn options per present, auto-promoted Reflex `Off -> On` while DLSS FG is active, disabled Streamline debug text, cleanly disabled DLSS-G during `ResizeBuffers`, and replaced fabricated generated-frame counts with a honest 5-present post-rearm grace window.
- **Explicit VSync toggle + Streamline DLSS-G VSync support (#145, thanks @thesedperson):**
  - Added a dedicated **VSync** toggle (`LARP_VSYNC=1`) beside **Allow Tearing** in **Settings → Graphics**.
  - Wired `is_vsync_support_available` from `slDLSSGGetState` and switched presents to `Present(1, 0)` when VSync is on and supported (including Streamline DLSS-G), logging `tearing`, `vsync`, and `sync_interval`.
- **Fixed background / minimized crash in `nvwgf2umx.dll` on deferred list threads (`0xC0000005`):**
  - Pinned every COM object pointer (`Pipeline`, `Resource`, `Heap`, `Signature`, query heaps, barriers, copy textures) recorded into deferred command lists (`thin.rs`) via `IUnknown::AddRef` until translation finishes or drops.
- **Fixed cars vanishing when shot/crashed & RT copy refusals (#158, #66, #164 — PR #154 by @NAJEMWEHBE):**
  - Preserved `Structure::compactable` across in-place RT acceleration-structure updates, kept custom user `LARP_*` environment overrides intact (#57), and added `pnpm` preflight checks to `build-release.ps1` (#128).
- **Fixed 32 GB RAM exhaustion during shader/pipeline compilation (#149, #129 — PR #153 by @NAJEMWEHBE):**
  - Bounded the pipeline blob writer queue (`min(256 MiB, commit_headroom / 8)`) with Condvar backpressure and shared a single D3D12 device across offline shader preparation.
- **Ray Reconstruction descriptor ring & tight-budget VRAM headroom (#114, #99 — PR #150 by @NAJEMWEHBE):**
  - Replaced per-frame `CreateDescriptorHeap` + destroy in RR G-buffer conversion with a persistent shader-visible descriptor heap ring, lazy optional guides, and reserved tight-budget VRAM headroom.
- **DLSS / CPU polish (#67, #88, #40 — PR #151 by @NAJEMWEHBE) & particle light-atlas `precise` restore (#106 — PR #152 by @NAJEMWEHBE):**
  - Monotonic `DLSS_MOST` (never transiently drops 4× on resume), non-finite/non-positive `pre_exposure` sanitization, direct `list7.OMSetDepthBounds` (no per-call `QueryInterface`), zero-alloc stack tag arrays in `streamline::tag()`, and restored 1,721 `precise` qualifiers on `2561af9577c47289.compute.hlsl`.
- **Automatic foreign `shader-replace` safety & PC Setup cleanup:**
  - Automatically falls back to the unreplaced translated shader if D3D12 refuses a root signature or PSO using a foreign/stale `shader-replace` override, and flags foreign shader packs in **PC Setup** with one-click **Remove foreign shaders**.
- **Experimental Dynamic Weather Fix (opt-in, off by default):**
  - Ported from `sov87/larp-weather-fix` & LarpCity PR #3715 (`@sov87`, `@maxdoorman`, GPL-3.0-or-later) with atomic 11-hook install and full rollback on partial failure. Enable under **Settings → Game → Dynamic Weather Fix (Experimental)** (`LARP_WEATHER_FIX=1`).
- **Launcher & XeSS UX polish:**
  - Clarified Intel's hardware 2× cap for XeSS Frame Generation on NVIDIA/AMD GPUs (3×/4× require Intel Arc), auto-clamped 3×/4× to 2× in the launcher for FSR and non-Intel XeSS, and removed the broken `Ray Tracing: Off` toggle (migrating legacy `rt: "off"` configs to hardware RT).

## 0.5.1 — Audio Crackling & Frame-Pacing Hotfix (No Shader Recompile)

Drop-in hotfix over `v0.5.0` with **zero shader-cache or PSO-cache invalidation** (all `v0.5.0` compiled shaders stay intact):

- **Fixed audio crackling regression on 6-core / busy CPUs:**
  - `placement::SetThreadPriority` now always preserves `THREAD_PRIORITY_TIME_CRITICAL` so the game's real-time audio mixer is never clamped down to `ABOVE_NORMAL` on `<=12T` CPUs.
  - Restored `THREAD_PRIORITY_HIGHEST` for `larp-apu` (Opus audio decode) and `larp-dsp` (FFT convolution reverb) on all CPUs so heavy render/translator threads never preempt audio.
- **Fixed frame pacing & micro-stutter across 30/40/60 FPS caps and 8C+ CPUs:**
  - Restored frame-cap `SPIN_MARGIN` from `250 µs` back to `1500 µs` (`1.5 ms`) to absorb Windows `sleep()` timer overshoot for smooth capped frame pacing.
  - Restored `larp-relay` (GPU submit) and `larp-land` (fence landing) worker priority to `ABOVE_NORMAL` on `<=12T` CPUs and full MMCSS `"Games"` on `>12T` CPUs instead of dropping them to `NORMAL`.
  - Ported LarpCity `#5602`: raised `fence_wait_detour` `WaitOnAddress` safety-net timeout from `1 ms` to `25 ms`, eliminating tens of thousands of spurious 1 ms OS timer wakeups per session.
  - Restored DirectStorage decompression workers to `BELOW_NORMAL` priority so streaming bursts never preempt frame submission or audio.

## 0.5.0 — Massive City CPU Speedup (+27%), Intel XeSS 3.0.2 (SR & FG), RTX 50 White Cutscenes Fix & NVIDIA Visual Overhaul

> **One-time shader recompile:** This release includes DXIL compiler optimizations and the RTX 50 auto-exposure fix, so your shader cache will rebuild once after updating (click **Prepare Shaders** before playing). All saves, settings, and runtimes stay intact.

### Major Performance (+27.1% CPU-bound City FPS)
Measured in symmetric alternating A/B runs vs `v0.4.15` on an RTX 3070 + 6C/12T CPU (Series S, RT Hardware):
- **City Spin (CPU-bound, 720p DLSS Ultra Perf):** `30.60 → 38.90 FPS` (**+27.1%**), 1% low `28.10 → 34.80 FPS` (**+23.8%**), median CPU frame prep `9.00 → 5.90 ms` (**−34.4%**).
- **City Spin (1080p DLSS Quality):** `28.70 → 31.20 FPS` (**+8.7%**), 1% low `26.00 → 28.70 FPS` (**+10.4%**), median CPU frame prep `9.60 → 5.10 ms` (**−46.9%**).
- **Prologue (GPU-bound, 1080p DLSS Quality):** `50.20 → 51.40 FPS` (**+2.4%**).
- **What's under the hood:**
  - Multi-threaded deferred command lists + true async compute queue enabled by default, batch-stealing `thin::submitted` with priority promotion, lock-free `HostHeap::make_from` / `resource::hosted` / `DONE_WAITERS`, and `WaitOnAddress` fence waits.
  - Zero-copy standing descriptor table fast path, `byte_views` SRV cache (~2,500 SRVs/frame), `HostList` MRU/dirty-mask tracking, minimal-span `SetRoot32BitConstants`, sharded barrier-aware heap-feed coalescing, O(1) wave-batched `mips_send`, and 128-byte unrolled AVX2 `safecopy`.
  - 6-core scheduler pack (bounded watch backoff, empirical 6-translator default, 4-class DirectStorage priority, ToolHelp32 D3D Background Thread throttling, `NtQuery` overlay telemetry) and 8 GB VRAM shield (cold-residency tuning + fixed `0x887A0001` illegal `SetResidencyPriority` on placed mips).
  - Shader compiler upgrades: OceanDrive `fold_simple_diamonds` + 4-lane descriptor loads, CFG simplification (`#3758`), parallel shader indexing, and cold-compile dedup (`#4434`).

### Intel XeSS 3.0.2 Super Resolution & Frame Generation (2×–4×)
- **Full Intel XeSS 3.0.2 support:** Works on **NVIDIA GPUs** as well as Intel/AMD. Includes **XeSS Super Resolution** and **XeSS Frame Generation (2×, 3×, 4×)** with **1-click Install XeSS** in the launcher (Play, Settings, and Runtimes, verified via pinned SHA-256).
- **Recommended Frame Generation:** In testing on NVIDIA GPUs, **XeSS Frame Generation** currently delivers the smoothest frame pacing and cleanest horizontal camera pans compared to DLSS FG and FSR FG.
- **Streamline DLSS-G overhaul:** Upgraded Streamline swap chains to 4 back buffers (`LARP_SL_BUFFERS`, default `4`), proxied direct command queue + DXGI factory, automatic NVIDIA Reflex On when DLSS FG is active, `use_markers_to_optimize = false`, `VALID_UNTIL_PRESENT` tagging, and validated camera/projection constants (`LARP_SLFG_NO_CAMERA=1` toggle) + Alt-Tab and map-screen auto re-arm (`#67`).

### Visual & Stability Fixes
- **RTX 50 white cutscenes / auto-exposure runaway fixed (PR #142 by @nuntax; fixes #39, #40, #54, #90, #115, #146):** Stops `narrow_raw_loads` from shifting leading components on wide `rawBufferLoad` calls, fixing solid-white 21:9 letterboxed cutscenes on Blackwell / 610.x drivers while keeping trailing-component trimming.
- **NVIDIA black objects, tree model swapping & flickering fixed (#109, #31, #63):** Retired 13 hand-written graphics-stage shader replacements that lacked the `#2811` `USER_ZERO` fix and added automatic stale-shader pruning during launcher updates (all 92 compute replacements remain active).
- **Unbounded commit charge during shader/pipeline compilation fixed (#129):** Throttles bulk pipeline compilation workers automatically whenever Windows available commit headroom runs low (plus `LARP_PIPELINE_WORKERS` override).
- **Ray-traced sunlight leaks indoors fixed (#66):** Applied `fast_trace_flags` only to TLAS ray queries instead of BLAS geometry.
- **Prevent display sleep & zombie headless window (#96, #121):** Keeps the display awake during gamepad play (`SetThreadExecutionState`) and exits cleanly if the game window handle is destroyed externally.
- **20-second stall stack dumps & clearer crash diagnostics (#122, #119, os error 1455):** Captures thread stacks at 20 s (before the title's 30 s watchdog kills the process), classifies `0xC0000005` watchdog exits and Windows pagefile OOM (`os error 1455`) accurately, and moves noisy `RT-HOST` messages off stderr (`#42`).

### New Launcher Controls & Polish
- **World & Performance sliders (applied live):** Draw Distance, Crowd Density, and Traffic Density under **Settings → Graphics** to cut CPU load in the city.
- **Allow Tearing toggle (#145):** Turn Off under **Settings → Graphics** (`LARP_NO_TEARING=1`) if you see horizontal tearing on non-VRR or hybrid laptop displays.
- **20 FPS cap option (#144):** Added `20` to FPS Cap choices (Play, Graphics, and F10 menu) for lower-end CPUs pairing a 20 FPS base with 2×/3× Frame Generation.
- **Subrender Workers clamped to 5–8 (#95):** Matches the runtime bitmask cap so selecting higher values never silently falls back to 5.
- **Launcher fixes:** Clear `Experimental` badges (`#79`), `dataDir` path warning (`#60`), fixed failure banner action buttons (`refineFailureNotice`), and merged community PRs `#74` (window restore) and `#82` (runtime download polish).

## 0.4.15 — Fixed v0.4.14 Package (Correct Game Executable)

- **v0.4.14 shipped an old `vodka.exe`:** the v0.4.14 download had the new launcher but a game executable from before v0.4.12. Ultrawide, DualSense triggers and haptics, DLAA / Ultra Quality, the City CPU Pack, the NVIDIA black-objects fix and the `mods` folder did not work, even though the launcher showed their options. This release ships the right `vodka.exe` with everything listed for 0.4.12–0.4.14. Update and everything works as described; no settings change is needed.
- **Release check:** both programs now carry a build ID, and the release script refuses to package an executable from any other build, so this cannot happen again. `vodka.exe` writes its build ID at the top of its log.
- **VI-Ultrawide credits** are back in `licenses\` (left out of the v0.4.14 zip).

## 0.4.14 — City CPU Pack (+7% FPS), DualSense Adaptive Triggers & Haptics, DLAA / Ultra Quality, Simple F9 Overlay

Drop-in update over `v0.4.13` with **zero shader-cache or PSO-cache invalidation**:

- **City CPU Performance Pack (+2.25 fps / +7.4% median in city A/B benchmark on RTX 3070, even larger on CPU-bound setups):**
  - **8-shard fed graphics heap (`#3859`):** eliminates global mutex contention across worker threads and copies upload bytes outside the lock.
  - **Pager refusal spin-loop backoff (`#3746`):** stops streaming threads from burning a full CPU core when VRAM budget saturates in the city.
  - **Intel `CLZERO` load-time binary patching (`#4648`):** replaces Xbox `clzero` zeroing loops with native x86-64 thunks on Intel CPUs instead of trapping via Windows VEH exceptions.
  - **Multi-threaded row-band texture detile (`#3635`):** splits large (>= 16 MiB) texture detiles across up to 4 threads.
  - **Faster decompression, audio & memory:** `libdeflate 1.27` (3x faster zlib), `libopus 1.5.2`, XMA 2-level O(1) VLC + `quant_table()`, and 256 MB arena page retention (`LARP_ARENA_KEEP`, default 256 MB).
  - **Direct GPU alias copies (`LARP_ALIAS_DIRECT`):** copies same-family aliased textures directly on the GPU; opt-in `LARP_ASYNC_COMPUTE=1` for true compute queue.
- **DualSense adaptive triggers, PS5 rumble, light bar & USB haptics (#48, #52, #55):** ported from LarpCity (`#1525`, `#840`, `#1380`, `#1672`) with launcher controls under **Controls** (adaptive triggers, trigger strength, light bar, USB haptics).
- **Native / DLAA and Ultra Quality upscaler modes (PR #46 by @endcerro):**
  - **Native / DLAA (1.0):** renders at full output resolution (DLAA on DLSS, Native AA on FSR). Series X only (hidden and safely clamped to Quality on Series S).
  - **Ultra Quality (0.77):** 1472x832 at 1080p, between Quality and Native, works on both profiles.
- **Simple F9 Performance Overlay:** pressing **F9** now cycles **Off → Simple** (compact 2-row corner HUD: FPS, frame-gen rate, frame time, and 1% low) **→ Full** (graph, lows, GPU, CPU, busiest thread, RAM, VRAM breakdown, pipelines) **→ Off**. `LARP_PERF_OVERLAY=mini` starts in Simple mode.
- **Controller tutorial pop-ups fix:** detects connected Xbox/XInput controllers at startup (matching PlayStation detection) so tutorial pop-ups show controller prompts instead of keyboard keys.
- **Smarter crash banner & launcher guard (#32):** GPU reset (`0x887A0005`) banners only suggest fixes not yet applied in PC Setup (with 1-click **Apply missing fixes** / **Open Graphics Settings** / **Open Logs Folder** buttons), and the launcher refuses to spawn `vodka-launcher.exe` recursively if mistakenly selected instead of `vodka.exe`.

## 0.4.13 — Ultrawide, CPU in the Overlay

- **Ultrawide support (#35):** new **Ultrawide** toggle in the Graphics page. With it on, the game renders at your monitor's own resolution (21:9 such as 3440x1440, 32:9 such as 5120x1440, or any other shape) with the HUD, menus and loading art laid out for it. This is [VI-Ultrawide](https://github.com/outcome/VI-Ultrawide) v0.1.9 by **outcome**, built into `vodka.exe`; thanks to outcome for it. Options (fixed resolution, FOV, HUD size) are in `ultrawide\uw-options.ini`. Off by default.
- **CPU in the performance overlay (F9):** VODKA's CPU use, the whole PC's, and the busiest thread as a share of one core (shown in orange from 90 %, where that thread limits the frame rate).

## 0.4.12 — Black Textures Fix, PC Setup, Mods Folder

- **Fewer black or flashing cars, faces, props and terrain on NVIDIA (#31, #36, #38):** ported LarpCity's fix (PR #2811) for an NVIDIA driver bug that hands some shaders an older draw's data, which got worse over a session and happens on every VRAM size. The shader cache is rebuilt once after updating.
- **New PC Setup page:** checks pagefile, NVIDIA shader cache profile, the GPU used on two-GPU PCs, hardware-accelerated GPU scheduling, driver, game files, controller remappers, overlays, RAM and disk, and the right settings for your VRAM (Series S; texture detail −2 on 6 GB cards). **Apply all recommended** fixes them in one go. Opens once on first start.
- **Import saves from LarpCity:** PC Setup finds LarpCity saves (or a folder you pick) and copies them in, backing up your VODKA saves first.
- **Mods folder:** `.dll` / `.asi` mods in `mods\` beside `vodka.exe` load before the game starts (ported from LarpCity; `.asi` files beside ViceHook are left to it; `LARP_NO_MODS=1` turns it off).
- **MFG-Unlocker menu no longer pops up on first start:** VODKA already configures it; open it with its hotkey when you need it.
- **Clearer crash messages:** `0xE06D7363` crashes now say what failed with a hint, and crashes while preparing shaders get their own advice (click Prepare Shaders again; it continues where it stopped).
- **NVIDIA only:** VODKA is now stated as NVIDIA-only. AMD users: please use LarpCity's AMD build.

## 0.4.11 — Series S at 4K Crash Fix

- **Series S no longer crashes at start with a 4K output (`0x80000003` at `+0x247af2d`):** switching the console profile to Series S after playing on Series X (which saves a 3840x2160 output), or choosing 4K on Series S, crashed the game right away. VODKA now sizes the title's back-buffer memory for 4K on both profiles.

## 0.4.10 — Update Mirror

- **Updates keep working when GitHub is down:** the launcher checks GitHub first and falls back to vodka's mirror when GitHub cannot be reached or the download fails. Each download is still checked against the `SHA256SUMS.txt` of the release it came from.

## 0.4.9 — Foliage Vertex Explosion Fix

- **No more vertex explosions on palms, plants and ground cover (#16):** the four hand-written mesh shader replacements added in v0.4.6 (`adc5c689`, `89a62261` foliage, `a6a6702e` ground cover, `b7a81f5b` PBR mesh) are no longer shipped, and `vodka.exe` skips them even if an older copy is still in `shader-replace\` (the launcher update only adds files); the layer's own translated shaders are used for them again. The foliage ones mixed up meshlets in packed groups, so some triangles joined vertices from the wrong meshlet. Thanks to @dliedke for narrowing it down.

- **Clearer crash message (#12, #15):** when VODKA itself stops on an internal error, the launcher now says so and shows where, instead of blaming VRAM, the pagefile or the GPU choice.

## 0.4.8 — Borderless Letterboxing on 16:10 & Ultrawide, Community & Support Links

- **Borderless fullscreen keeps the picture's shape (PR #22 by @SixEyedVixen):** on monitors that are not 16:9 (16:10 such as 2560x1600 or 1920x1200, ultrawide such as 3440x1440), borderless mode no longer stretches the 16:9 picture. The game window is sized to the picture and centred, with black bars over the rest of the monitor; the bars hide when the game is minimized and follow the window to another monitor or after a display or scaling change. 16:9 monitors behave as before. `LARP_BORDERLESS_STRETCH=1` brings back the stretched picture. Not applied under Wine.
- **Launcher:** new **Join Fluxer** (VODKA community server) and **Support VODKA** (Ko-fi) buttons at the bottom of the sidebar, above the version card. They open in your default browser.
- **README:** links to the VODKA Fluxer server and Ko-fi.

## 0.4.7 — AMD RX 9070 XT `amdxc64.dll` Crash Fix, Async Opus/DSP Audio Crackling Cure, O(1) XMA Cursor & Fixed Launcher Crash Log Reader

Drop-in stability & audio hotfix over `v0.4.6` built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.7`:

- **AMD RDNA4 / RX 9070 XT `amdxc64.dll+0x861b9f` Crash Fix (Issue #8, LarpCity `#1723`):**
  - `getDimensions` on descriptor-heap buffers now uses a dedicated non-uniform handle (`size_view_handle` in `lower.rs`), `merge()` keeps uniform and non-uniform heap-handle indices apart (`heap_index_kinds` in `opt.rs`), and `fold_uniform_wave_reads` no longer clears `nonUniformIndex` on handles feeding `getDimensions`. Fixes the repeatable `0xC0000005` (`read 0x8`) crash in `amdxc64.dll` during shader compilation on RX 9070 XT (Adrenalin 25.x / 26.x).
- **Audio Crackling Fix — Async Opus Decode & DSP Reverb + O(1) XMA Reads (Issue #7, LarpCity `#3858` & `#3828`):**
  - **Async Opus & DSP Convolution (`apu.rs`, `dsp.rs`, `LARP_AUDIO_ASYNC`, default on):** Moves Opus packet decoding (`1..=4` `THREAD_PRIORITY_HIGHEST` workers) and 1024-frame FFT convolution reverb (`1..=2` `THREAD_PRIORITY_HIGHEST` workers) off the title's real-time audio mixing thread, preventing audio crackles during frame pacing or streaming spikes.
  - **O(1) Sequential XMA Frame Cursor (`xma.rs`, `audio.rs`):** Adds `PacketCursor` to carry the within-packet frame index across sequential XMA reads instead of rescanning from `first_frame_bit` on every frame (`O(N^2)` → `O(1)`).
- **Fixed Launcher Crash Log Lookup (`launcher/src-tauri/src/process.rs`, Issue #9):**
  - Fixed `read_recent_crash_tail` resolving `data\data\7952987A\crashes.log` instead of `data\7952987A\crashes.log`, so exact `0x80000003` offsets (like `+0x2237178` missing/corrupt `appdata0.rpf`) and faulting DLLs are now diagnosed reliably.

## 0.4.6 — Live Mid-Game KBM/PS5/Xbox Button Prompts, Native PS5/DS4 Controller Support (No SDL3 Needed), Crash Diagnostics & LarpCity Stability/Streaming PRs (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.5` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.6`:

- **Live Mid-Game Auto-Switching Button Prompts (`Prompts = auto` — KBM ↔ PS5 ↔ Xbox, ported from LarpCity `#3135`):**
  - Embeds PC key caps, PlayStation symbols, and stock Xbox icons together into a single live Scaleform icon movie (`larp_live.LiveIcon`) with an `ApplicationDomain.getDefinition` detour, so **every prompt already on screen** (HUD, instructional buttons bar, weapon wheel, map, settings, doors, vehicles, QTEs) switches live on the very next frame based on the last active input device, with stick-drift filtering and a 4-count raw mouse motion threshold so bumping the desk doesn't flip prompts.
- **Native Windows HID PlayStation Controller Support (`gameinput/playstation.rs`):**
  - DualSense, DualSense Edge, DualShock 4, and Sony Wireless Adapter now work out of the box over **USB and Bluetooth** with **zero `SDL3.dll` required** (automatically falls back to native HID whenever SDL3 is not installed or doesn't claim the pad), fixing "No controller input" reports on PS5/PS4 pads.
- **Ported LarpCity Stability & Streaming PRs:**
  - **`#3033` (`fence.rs`, `queue.rs`):** Held queue `Wait`/`Signal` entries now retain a COM reference (`FenceRef`), preventing `0xC0000005` use-after-free crashes when a fence is released while queued.
  - **`#3951` (`dstorage.rs`):** Per-worker `ReOpenFile` handle pool eliminates Windows `FILE_OBJECT` lock serialization across storage workers (~4× faster parallel archive reads during loading and driving).
- **Friendly Crash Diagnostics in VODKA Launcher (`launcher/src-tauri/src/process.rs`):**
  - Automatically reads `data\7952987A\crashes.log` on non-zero exit and displays plain-English causes & fixes for `0xC0000005`, `0x887A0005`/`0x887A0006` (GPU device removed), `0xC0000409` (`WaterTarget`/iGPU/pagefile), `0x80000003` (exact `+0x...` game assertion offsets), and exit `78` (unsupported GPU).
- **Known Issue:**
  - **Glass RT reflections (#5):** Jason's body/clothes are missing in glass ray-traced reflections (only hair/cap/beard silhouette appears); tracked in [#5](https://github.com/skuza-oss/vodka/issues/5).

## 0.4.5 — HDR10 Output, Ray Tracing Off Moved to Advanced & Missing `shader-replace` Pre-Launch Guard (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.4` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)** and `vodka-launcher.exe` `0.4.5`:

- **HDR10 Output (`hdr = on` / `LARP_HDR=1`, ported from Darner/bandaid):**
  - Queries Windows HDR display luminance via `IDXGIOutput6` (`XDisplayTryEnableHdrMode`), sets `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` + HDR10 static metadata on 10-bit swap chains, and falls back cleanly to SDR when Windows HDR is off.
  - Handles two-plane HDR10 presentation (Series S HUD plane over HDR10 scene) with sRGB→BT.2020→PQ UI conversion at configurable paper white (`LARP_HDR_PAPER_WHITE`, default 150 nits), PQ-encodes the in-game `F9`/`F10` overlays, and wires `TRANSFER_PQ` into FSR Frame Generation.
  - Selectable via **VODKA Launcher** (**Settings → Graphics → HDR10**), the in-game **F10 → Picture** menu, `settings.ini` (`hdr = on | off`), or `LARP_HDR=1`.
- **Moved Ray Tracing Off to Advanced (`launcher`):**
  - Removed **Ray tracing** from the **Play** screen Quick Settings and moved it to **Settings → Advanced** with a clear warning, since the title relies on hardware RTGI/reflections and turning RT Off causes broken indoor lighting and blown-out bloom.
- **Friendly Missing `shader-replace` Pre-Launch Check (`launcher`):**
  - Validates that the `shader-replace` folder exists beside `vodka.exe` before launching and shows a clear message telling users to extract the full `vodka-win64.zip` archive instead of failing with exit code 1.

## 0.4.4 — Redesigned VODKA Launcher UI (Downhill Revived-Style Shell, Archivo Typography & Interface Scaling) (0% Shader & PSO Cache Impact)

Drop-in launcher update over `v0.4.3` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact; `vodka.exe` runtime is identical to `v0.4.3` Fat LTO `x86-64-v3`):

- **New Downhill Revived-Style Launcher Shell (`launcher/src/shell.css`, `main.ts`):**
  - Clean sidebar rail with the VODKA wordmark and a persistent footer bar holding live status, **Prepare Shaders**, and the **Play / Stop** button.
  - Bundled **Archivo** webfont (`archivo-latin.woff2` / `archivo-italic-latin.woff2`, SIL OFL) and rebuilt layout strictly using the 14 existing theme tokens so every color theme continues to sync seamlessly.
  - Redesigned **Play** screen quick-settings rows, live FPS/stats panel, unified page headers, and cleaner **Settings** tab bar.
- **Interface Size / WebView Zoom (`Appearance → Interface size`):**
  - Added live UI scaling powered by Tauri's `getCurrentWebview().setZoom(...)` (with `core:webview:allow-set-webview-zoom` capability) and updated default window dimensions (`1040×700`, minimum `820×560`, dark `#0c0b0a` background on startup to prevent white flash).

## 0.4.3 — HDR-Safe AMD RCAS/CAS Sharpening (Replacing NIS) + Native Hybrid PC Keyboard & Mouse + PC Key-Cap Prompts (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.2` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `384/384` unit tests passing, and `vodka-launcher.exe` `0.4.3`:

- **HDR-Safe AMD RCAS & CAS Sharpening (`larp-gpu/sharpen.rs`, replaces NVIDIA NIS):**
  - Dropped NVIDIA NIS (`nis/` removed) and added native compute shaders for **AMD FidelityFX RCAS** (default — analytical anti-ringing lobe bounds + single-pixel denoise damping for RT/DLSS) and **AMD FidelityFX CAS** (3×3 contrast-adaptive micro-contrast), selectable live via **VODKA Launcher** (**Settings → Upscaling & Frame Gen**), the in-game **F10 overlay**, `settings.ini` (`upscaler_sharpener = rcas | cas`), or `LARP_SHARPENER`.
  - Both shaders wrap linear pre-tonemap HDR in a hue-preserving perceptual Reinhard transform with a local neighborhood radiance ceiling, eliminating NIS's dark halos, shimmering midtones, and bloom blowups.
  - Default upscaler sharpening is now subtle **`0.2` HDR-safe RCAS** (`Auto (0.2)`), easily adjustable (`0.1`–`1.0`) or disabled (`Off`) live.
- **Native Hybrid PC Keyboard & Mouse Support (ported from `CNF-Mouse-Keyboard`, `Night6767/NativeKeyboardandMouse`, `Darner`, and `larpcity/larp`, GPL-3.0-or-later):**
  - **Surgical Native RAGE Action Bridge (`larp-hle/native_actions.rs`):** Scroll-wheel weapon switching (`WheelUp`/`WheelDown` on foot and in Weapon Wheel, leaving Map zoom & Menus untouched), `H` headlights without ducking, `G` quick-throw / detonate explosives, `X` swap camera shoulder while aiming (suppresses jump), `Ctrl` underwater dive, `RMB` car/boat drive-by aim without braking or opening Weapon Wheel, and **0 ms** instant minigame right-stick detection (lockpicking, hotwiring, fishing).
  - **Per-Seat Driving, Boats, Aircraft & Smart Camera Auto-Center (`larp-hle/vehicle.rs`, `mouselook.rs`):** Land vehicles (`W`/`S` gas/brake, `Shift`/`Ctrl` lean, `Space` handbrake, `LMB` fire, `RMB` aim), boats (`Space` stays boat-to-boat jump), Cinematic Camera (`Space` Auto Drive, `LMB`/`RMB` speed), aircraft (`Q`/`E` rudder yaw, `Space` fire), wheelchair detection, and `VehicleAutoCenter = auto` (1.5 s PC free-look hold, `F8` cycles live).
  - **PC Keyboard Key-Cap & PlayStation Button Prompts (`larp-game/prompts.rs`, `Prompts = auto`):** Replaces on-screen Xbox icons with crisp vector PC key caps dynamically matching `bindings.ini` (switchable to `auto`, `keys`, `xbox`, or `playstation`).
  - **Live `F10 → Controls` Editor & Upgraded Launcher Keybinds Tab (`menu.rs`, `bindings.rs`, `launcher`):** Live in-game rebinding (including `Mouse1`–`Mouse5` and `CapsLock`) with atomic saves, `0xE000` extended scan codes, Settings header/separator hover skip & scroll-edge clipping, controller coexistence without stationary mouse stealing focus, automatic default `bindings.ini` creation, and `Classic` in-game controller scheme reminders.

## 0.4.2 — Borderless Fullscreen Default, Window Modes & Alt-Tab Pipeline Compilation Fix (0% Shader & PSO Cache Impact)

Drop-in update over `v0.4.1` with **0% DXIL shader-cache and 0% PSO-cache invalidation** (all cached shaders, pipelines, saves, settings, and runtimes stay intact). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `274/274` unit tests passing, and `vodka-launcher.exe` `0.4.2`:

- **Window Modes (`Borderless Fullscreen` default + `Windowed`) — ported from `larpcity/larp` (`#116`, `#804`, `#1650`, `#2533`):**
  - Launches into **Borderless Fullscreen** by default with Direct Flip / Independent Flip (MPO), G-SYNC/VRR support, and instant Alt+Tab.
  - Added **Window mode** (`Borderless` | `Windowed`) to the **VODKA Launcher** (**Settings → Graphics**), the in-game **F10 overlay** (live switching, `When::Now`), `settings.ini` (`display_mode`), and `LARP_DISPLAY_MODE` env var, while keeping **Alt+Enter** instant toggling in sync.
  - Added **Per-Monitor DPI v2** borderless placement (`PerMonitorDpiAwareness`) so 125%/150%/200% Windows scaling places borderless windows at exact physical monitor pixels, plus oversized-swapchain / Composed Flip `WM_ACTIVATE` topmost Z-order handling so Alt+Tab never gets trapped behind the game.
- **Fixed Alt-Tab Pipeline Compilation Slowdown on Windows 11 (`larp-hle/runtime.rs`, `larp-gpu/pipeline/make.rs`):**
  - Opted the process out of `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` (Windows 11 EcoQoS / background CPU throttling) in addition to `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`.
  - Opted `larp-pipelines-*` compile workers out of `THREAD_POWER_THROTTLING_EXECUTION_SPEED` and kept them at `THREAD_PRIORITY_NORMAL` during bulk startup/loading pipeline compilation (`HOLD` / `AT_PHASES`), automatically dropping back to `THREAD_PRIORITY_BELOW_NORMAL` once gameplay begins so Alt-Tabbing to a browser no longer starves pipeline builds.

## 0.4.1 — Fixed Warm-Start & Startup Blocky Shadows + DLSS Ray Reconstruction Car-Window & Denoiser Fixes (0% Shader Cache Impact)

Drop-in update over `v0.4.0` with **0% DXIL shader-cache invalidation** (all 25,689 translated shaders stay cached; static-sampler PSO blobs re-save once on first launch via NVIDIA's driver cache). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, `211/211` `larp-gpu` + `larp-game` unit tests passing, and `vodka-launcher.exe` `0.4.1`:

- **Warm-Start Blocky Shadows & Scrambled Static Samplers Fix (ported `larpcity/larp` `#1858` + `#3431`):**
  - Added [samplers.rs](crates/larp-gpu/src/pipeline/samplers.rs) priming all **27** static samplers in a fixed deterministic order right after `D3D12CreateDevice` on Windows NVIDIA and hashing their hardware table places into PSO blob names — permanently fixing warm-start blocky shadows and sampler mismatches across launches.
- **First-30s Blocky / Missing Shadows Fix (`pipeline/host.rs`):**
  - Kept depth-only shadow-map / static shadow-cache passes (`NumRenderTargets == 0`) synchronous while leaving depth-tested color world geometry (`NumRenderTargets > 0`) asynchronous, preventing dropped shadow casters during initial shadow-cache population.
- **DLSS Ray Reconstruction Car-Window Red Artifact & Shadow Grain Fix (`run.rs`, `larp-game`, `dlss.rs`, `rr.rs`, `rr/convert.rs`):**
  - Stopped automatically disabling the title's shadow and reflection spatial denoisers under `ray_reconstruction = on` (eliminating red/salmon car-window reflection blotches, stationary shadow grain, and `-16%` to `-34%` reflective-scene GPU regressions; `LARP_TITLE_DENOISERS=0` / `=reflections` kept as opt-in switches).
  - Wired `DLSS.Input.Bias.Current.Color.Mask` into DLSS Ray Reconstruction (preferring the title's reactive transparency mask with a computed `R8_UNORM` bright-specular reactive fallback).

## 0.4.0 — Open-World Performance Sprint (+19.7% City FPS vs LarpCity v1.2.6-rc.2), DLSS Ray Reconstruction, Lock-Free Recording & Water Foam Fix

Major performance, visual quality, and correctness release built with **Fat LTO (`x86-64-v3`)** and `_Mtx_init_in_situ` verified:

> **Note:** Because `v0.4.0` includes the `#3145` DXIL optimizer and water-foam shader fixes, shaders will re-translate once on first launch (or ahead of time via `vodka.exe prepare-shaders`). Your saves, settings, and runtimes are untouched.

- **Open-World CPU & GPU Performance Sprint (`larp-gpu`, `larp-formats`, `larp-hle`, `apps/larp`):**
  - **Lock-Free Recording & Sharded Hot Maps (`subrender.rs`, `draw.rs`, `list.rs`, `passes.rs`, `texevents.rs`):** Sharded hot lookup maps, cached `DispatchMesh` List7 recording paths, and eliminated recording-thread mutex contention — cutting dense open-world City CPU frame prep by **38.1%** (`3.9 ms` vs `6.3 ms` on `LarpCity v1.2.6-rc.2`).
  - **GPU Queue Overlap & Coalesced Uploads (`host.rs`, `heapfeed.rs`, `fence.rs`, `mips.rs`):** Coalesced graphics uploads, early copy-fence dispatch, deferred detiling, `mimalloc` global allocator, **AVX2 BCPack** texture decompression, and 2-worker XMA audio decoding (`#2458`).
  - **DXIL Shader Optimizer (`larpcity/larp` `#3145`, `#3096`, `#3121`, `#1965`):** Multi-pass bitcode optimizer (`opt.rs`) + updated hand-written compute shader replacements (`111` signed `.dxil` total, including `b1317a69b11072be`).
- **DLSS Ray Reconstruction & RTX 20/30 INT8 Acceleration (`larp-gpu`, `vodka-launcher.exe` `0.4.0`):**
  - Ported **DLSS Ray Reconstruction** (`PR #930`, `rr.rs` + G-buffer conversion) and RTX 20/30 **INT8 DLSS-G acceleration (`dlssg_sm86`)** with full launcher & `scripts/get-runtimes.ps1` support.
- **Expanding Water Foam Bug Fix & Upstream Water/SSR Fixes (`larp-shader`):**
  - **Water Foam Simulation Fix (`bitcode.rs`, `lower.rs`):** Guarded `v_mul_legacy_f32` (`0.0 * ±Inf` / `0.0 * NaN` always returns `0.0`), expanded `strict_fp_insts()` across the full backward dataflow cone of `dx.op.isSpecialFloat.*` / `ORD` / `UNO` and non-finite producers/consumers (`ShallowWaterSim:CS_SweepX/Y/Sweep`, `PS_FoamIntensity`, `PS_InteractionFoam`), and preserved the `< 1.0` clamp in `fract()` under `fast_fp` (`ShallowWaterSim:CS_AdvectionStep`) — fixing the expanding white foam band covering open water.
  - **Upstream Water/SSR Fixes:** Ported `larpcity/larp` `#3251` (`rcp_quantized`/`rcp_rounded`, fixing 4×4 water/glass SSR squares on NVIDIA) and `#3531` (`CS_CullWaterPatchesUsingCalmingInfo` + plane-shot idle LDS read fault). All `148/148` `larp-shader` unit tests pass.

### Benchmark Summary (`v0.4.0` vs `LarpCity v1.2.6-rc.2` — Back-to-Back Warm Runs)
Measured on **RTX 3070 8 GB + Ryzen 5 7600**, Xbox Series S preset, **1920×1080 DLSS Quality (Preset K)**, **Hardware Ray Tracing ON**, **Native / Frame Generation OFF**, 8 workers, `-NoCardTimes`:

| Benchmark | **VODKA v0.4.0** | LarpCity `v1.2.6-rc.2` (`06c7b857`) | Gain |
| --- | ---: | ---: | ---: |
| **City — Median (120 s open world)** | **`30.4 fps`** (`33.0 ms`) | `25.4 fps` (`39.4 ms`) | **+19.7%** (`+5.0 fps` / `-6.4 ms`) |
| **City — Matched Draws (`8.4k–9.1k`)** | **`29.8 fps`** | `26.0 fps` | **+14.6%** (`+3.8 fps`) |
| **City — 1% Low (p99 frametime)** | **`23.4 fps`** (`42.8 ms`) | `20.4 fps` (`49.1 ms`) | **+14.7%** (`+3.0 fps`) |
| **City — CPU Frame Prep** | **`3.9 ms`** | `6.3 ms` | **-38.1%** (`-2.4 ms`) |
| **Prologue — Median (best of 2 `rc.2`)** | **`47.0 fps`** | `43.2 fps` | **+8.8%** (`+3.8 fps`) |
| **Prologue — 1% Low (p99 frametime)** | **`36.2 fps`** | `33.0 fps` | **+9.7%** (`+3.2 fps`) |
| **Prologue — Peak VRAM** | **`6,122 MB`** | `6,414 MB` | **-292 MB** |

## 0.3.2 — Phone/Map/Shirt Streaming Fix, DLSS MIP Bias, Boxon CPU/Bandwidth Turbo, First-Person View & DualSense Touchpad (0% Shader & PSO Cache Impact)

Drop-in update over `v0.3.1` with **0% shader-cache and 0% PSO-cache invalidation** (keeps your entire warm shader/PSO cache, saves, settings, and runtimes). Built with **Fat LTO (`x86-64-v3`)**, `_Mtx_init_in_situ` verified, and **234+ unit tests passing**:

- **Phone/Map Stall & Stuck Low-Res Shirt/Textures Fix (`larpcity/larp` `#2411`, fixes `#2026` & `#2062`):**
  - Preserves the native `3977 MB` total streaming pool on 8 GB GPUs while still scaling category targets (`2416 MB`), reserves large-block costs before allocation, and allows existing small-page slots to be reused at the budget limit — fixing black/delayed in-game phone & map screens and character clothing/world textures getting stuck blurry.
- **Automatic DLSS/FSR Texture Sharpness (`larpcity/larp` `#2018`, `LARP_MIP_BIAS`):**
  - Applies NVIDIA's official `log2(render_w / display_w) - 1.0` sampler LOD bias (`auto`, `auto-soft`, or explicit float; `LARP_MIP_BIAS=0` to disable) while DLSS/FSR is active so textures stay crisp under DLSS Quality.
- **Black Phone Photos & Heap Leak Fixes (`larpcity/larp` `#2259`, `#1836`, `#1903`):**
  - Brackets `copy_into_block` readbacks with `COPY_SOURCE` Enhanced Barriers (fixing black in-game phone camera photos on AMD), evicts per-heap caches when descriptor heaps are destroyed (`#1836`), and computes F9 1%/0.1% frame-time lows consistently in O(N) (`#1903`).
- **City CPU, Write-Watch & Copy-Queue Turbo (`Androtim/MiniXS` `#482` / `CaullenOmdahl/Boxon` + `larpcity/larp` `#1066`, `#1073`, `#1161`, `#1566`, `#1602`, `#1926`, `#2158`, `#2159`, `#2167`):**
  - 64-way address-striped `watch.rs` (`JOURNALS[64]`, `WRITE_WATCH_LOCKS[64]`, two-level lock-free `PUBLISHED` bitmap, off-lock VEH block opening) + single-pass mapped-view alias lookup (`#1926`).
  - 4 KiB sub-page dirty tracking (`LARP_DIRTY_4K`) + 2 MiB `cold_skip` (`LARP_COLD_SKIP`) cutting shadow upload bandwidth, plus hybrid 1.5 ms frame-pacing spin tail (`frame.rs`) and dynamic `avrt.dll` MMCSS `"Games"` worker boost (zero static import).
  - Early copy-fence signaling during prep (`#1161`), preordered disjoint copy streaming (`#1066`/`#1073`), coalesced `heapfeed` copy regions (`#1602`), seqlock `finals` bounds (`#1566`), sorted-cursor RT instance scan (`#2167`), and retained allocator/query capacities (`#2158`/`#2159`).
  - **Measured gains (even before Fat LTO):** Prologue 1% low jumped to **`36.70 fps`** (new all-time record, **+11.30 FPS vs v0.2.2**), `3000–4500` draws broke **`40.70 fps`**, `cpu_med` hit **`2.90 ms`**, and City `7000+` draws 1% low jumped to **`27.60 fps`** (with `LARP_CARD_TIMES=1`).
- **HLE Stability & QOL Pack (`larpcity/larp` `#86`, `#2151`, `#2215`, `#2217`, `#2287`, `#2392`, `#2485`, `#2514`):**
  - **First-Person View Toggle (`#86`):** Toggle first-person camera via **`F7`**, the **`F10` menu**, or `LARP_FIRST_PERSON=1` (diagnostic capture moved to `F6`).
  - **DualSense / DualShock 4 Touchpad (`#2485`):** Touchpad click now maps cleanly to `VIEW` (camera/interaction).
  - **Keep Compiled Pipelines on Exit/Restart (`#2514`)**, zero-alloc keyboard polling (`#2151`), `ID3D12Fence::SetEventOnCompletion(NULL)` blocking (`#2215`), `XTaskQueueTerminate` & `XAsyncGetStatus` race fixes (`#2217`/`#2287`), and `xmem` placeholder joins (`#2392`).

## 0.3.1 — Black Close-Up Terrain & Streamed Texture Fixes (0% Shader Cache Impact)

Fixes black ground/terrain textures appearing up close (and intermittent black placed-texture slots) with **zero shader-cache invalidation**:

- **First-Filled Mip Level View Clamping (`LARP_FILLED_LEVELS`, default ON; `=0` to disable) — ported from `DropItLikeItsHot` (`RicerBoy/DropItLikeItsHot`) / `larpcity/larp` `#764`:**
  - When a placed texture's finer mip levels (`mip 0`/`mip 1`) have unmapped pages that would otherwise sample as zeros (rendering normal from afar on coarse mips, then black up close), views now clamp to the first mip level whose bytes are all present (`shown_from`) and re-check every 8 frames (`filled_watch`) to automatically upgrade the slot once finer mips arrive.
- **Placed Descriptor Remake & Pending Heap Queue Fix — ported from `larpcity/larp` `#939` + `Androtim/MiniXS` `#469` / `#471`:**
  - Fixes a `normalize_placed_desc()` interaction where re-placing a texture of the same shape at the same address reused the prior normalized descriptor key, causing `mirror` / `texture_drain` to skip rebuilding the D3D12 SRV before `unmake_shown` nulled the old texture's slot (black squares/ground patches).
  - `placed_record()` and `texture_drain()` now force `descriptor::remake()`, and `remake()` shares `with_host_or_pending()` so slots written before a shader-visible heap materializes are queued in `heap.pending` instead of silently dropped.
- **DirectStorage Unrun Mip-Read Cleanup — ported from `larpcity/larp` `#2231`:**
  - Calls `larp_gpu::mips::landed(into, false)` whenever unrun mip reads are dropped in `close_lane` or early-return `queue`, preventing leaked transient mip buffers and stuck `reads_pending` state.

## 0.3.0 — Major FPS & 1% Low Overhaul, Audio Crackling Cure, RAM/VRAM Leak Fixes, Fat LTO + PGO & Themed Overlays

Massive performance, stability, audio, memory, and UX release built with **Fat LTO + real Prologue/City Profile-Guided Optimization (`x86-64-v3`)**, integrating verified fixes from upstream `larpcity/larp` (GPL-3.0-or-later) and **GIMZZY v3.0.0** (GPL-3.0-or-later):

- **Audio Crackling Cure (`larp-hle` — ported from GIMZZY v3.0.0):**
  - Elevated the XMA decoder thread to `THREAD_PRIORITY_TIME_CRITICAL` with Windows MMCSS `"Pro Audio"` registration (`critical=true mmcss=true`) and preserved Windows wake priority boosts (`LARP_PRIORITY_BOOST=keep`).
  - Enabled x86_64 MXCSR Flush-to-Zero + Denormals-Are-Zero (`0x8040`, default ON; `LARP_DENORMALS=keep` to opt out) on all title and audio threads to eliminate denormal CPU spikes.
  - Added a 60 ms decoded-ahead XMA lead buffer, pooled `(VecDeque<i16>, Vec<i16>, Vec<u8>)` audio scratch wired to VODKA's `xma::read_frame_into()`, non-blocking `try_lock()` instant refill in `advance_read()` (with ring wrap fix), 50 ms `dry_since` underrun hold + `refill` resume, and pooled `OpusDecoder` instances in `apu.rs`.
- **RAM & VRAM Leak Fixes + Hitch Elimination (`larp-gpu`, `larp-hle` — GIMZZY v3.0.0 + upstream `#1017`, `#1403`, `#1549`, `#1585`, `#1717`):**
  - Added NVIDIA DXCache working-set trimmer (`drivercache.rs`, `LARP_DRIVER_CACHE_TRIM`, default ON) using `VirtualUnlock` — reclaimed up to **2,992 MB (~3.0 GB)** of system RAM working set in live open-world runs.
  - Added non-blocking `sweepfree` retirement (`LARP_SWEEP`, `LARP_BURY_LAG=64`) eliminating multi-second GPU settle hitches, and `cardwait` (`LARP_CARD_WAIT`) with 1 s wait slices and device-removal watchdog.
  - Gated diagnostic `PLACED_RAW`/`PLACED_TWINS` tables behind `#[cfg(feature = "diagnostics")]`, normalized placed descriptors with an unconditional 1M ownerless cap, and added a lock-free epoch-validated per-frame placed-view shape ring (`LARP_VIEW_SHAPES`).
  - Ported size-segregated texture heaps (`#1017`, preserving VODKA's 32 MiB compact mode), 16 MiB GPU-owned copy slabs (`#1717` `ownedslab.rs`), 4-arena idle staging cap (`#1403`), DirectStorage RAM-capped workers & exact 48-byte store keys (`#1549` + GIMZZY `dstorage/store.rs`), and BCPack/XMA/Opus/DSP scratch reductions (`#1585`).
  - Peak Prologue VRAM dropped by **>1.0 GB** (`7428 MB` → **`6415 MB`**); City open-world peak VRAM sits at **`5867 MB`** on RTX 3070 8 GB with Hardware RT ON.
- **CPU, GPU, DXR & Compute RT Performance (`larp-gpu`, `larp-formats`, `shaders/replace`):**
  - Optimized **81 compute-only RT & shadow HLSL replacements** (removed release `u252` counter atomics in all 6 `RaytraceVBuffer` shaders — dropping the #1 RT shader `6d7fe7745ab9c6d8` from `1.442 ms peak / 0.425 ms avg` to `< 0.10 ms`; added 253 `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` flags across 48 `RayQuery` shaders; kept all vertex/mesh/pixel `SV_Position` untouched). All 110 `.dxil` validated with Windows SDK `dxil.dll`.
  - Ported `#1444` 2 MiB VRAM `LiveSlab` + `RwLock` fast path + `INSTANCES` `Load4` + scoped UAV barriers, plus `LARP_RT_FAST_TRACE` (`PREFER_FAST_TRACE` for TLAS & static BLAS).
  - Ported scoped Enhanced `D3D12_BUFFER_BARRIER`s, `#1477` 64→1 group-aggregated clamp atomics, `#1437`/`#1447`/`#1459`/`#1526`/`#1713`/`#1716` (CLOCK-pinned RTV/DSV cache, seqlock `regions.rs`, `OnceLock` plans, macro-tile LUT detile/tile), `#1712` pre-decoded `[u64; 4]` records & lock-free `mirror_sampler_fast`, `#1432` chunk-stealing `WideBatch`, `#1400` `IN_AIR` fast path, `#1700` single-pass store classifier, `#1640` non-blocking quad-mask base-PSO fallback, and `#1684`/`#1719` sharded parallel PSO blob writers + 256-bucket `DiskIndex` (**world entry dropped from `52.4 s` → `42.4 s`**).
  - Ported GIMZZY `sendprep` (`LARP_SEND_AS_PREPARED`, splitting heavy submissions into up to 3 dependency-closed groups for up to **1.29 ms/frame** of CPU/GPU overlap and **+4–7 FPS 1% low**), `placeline` (`LARP_PLACE_MOVE`, promoting hot spilled read-only shadows back into VRAM up to 64 MiB/frame), and `cullfirst` (`LARP_CULL_FIRST`, preventing depth-pyramid/culling PSO skips).
- **Shader Translator & Correctness Fixes (`larp-shader`, `larp-gpu`, `larp-hle`):**
  - Ported GIMZZY `meshexact`/`meshcounts` (`LARP_MESH_EXACT`, exact `setMeshOutputCounts`), `interphigh` (`LARP_INTERP_HIGH_HALF`, fixing `v_interp_p2_f16` high half/clamp/omod), and `f16native` (`LARP_F16_NATIVE`), plus upstream `#1092`, `#1140`, `#1769`/`#1874`, `#1860`, `#1837` (signed overflow SCC), and `#1465` (barrier widening guard).
  - Ported `#1418` purple-outline NaN/visibility guards (`7c649c422f6208e4`, `b96880482a17f632`, `c4183d3cbee28e8e`) and 9 upstream stability/correctness fixes (`#1436` thick 3D mip layout, `#1127` APU checked bounds, `#1864` null staged SRVs, `#1755` `stage::changed`, `#1735` slot recycle race, `#1820` typed buffer validation, `#1818` neutral gray waiting texture fallback, `#1774` readback seqlock race, `#1679` zero-alloc replacement hash lookup).
- **Themed In-Game Overlays & Launcher UX (`vodka-launcher.exe` `0.3.0`):**
  - Synchronized all 3 in-game overlays (`F9` performance HUD, `F10` menu, Compiling Pipelines banner) to the launcher's active palette via `LARP_OVERLAY_THEME` (default Ember dark + orange).
  - Moved Palette Studio into **Settings → Game & Paths**, added an interactive **Settings → Keybinds** tab backed by `bindings.ini` (`bindings.rs`), and added a Lazy Pipelines visual-stutter warning.
- **Fat LTO + Profile-Guided Optimization (`vodka.exe`, `x86-64-v3`):**
  - Built with `lto = "fat"`, `codegen-units = 1`, and a merged `9.71 MB` LLVM PGO profile (`31,246` functions, `539B` counter hits) trained across both Prologue and dense 7000+ draw City — delivering an extra **+4.10 FPS median / +4.50 FPS on `500–2000` draws / −0.50 ms CPU prep** on top of Round 3.5 thin-LTO, with `_Mtx_init_in_situ` verified for full VC++ Redistributable compatibility.

### Benchmark Summary (`v0.3.0` — RTX 3070 8 GB + Ryzen 5 7600, 1080p Series S, DLSS Quality, Hardware RT ON, Native / No FG)

- **Apples-to-Apples Same-Path `v0.2.2` → `v0.3.0` (`LARP_CARD_TIMES=1`, `-Fast`):**
  - Overall Median: `38.70` → **`50.00 fps` (`20.00 ms`, +29.2% / +11.30 FPS)**
  - Overall Mean: `39.67` → **`47.14 fps` (+7.47 FPS)** · 1% Low: `25.40` → **`33.40 fps` (+31.5% / +8.00 FPS)**
  - CPU Prep Median: `6.20 ms` → **`3.00 ms` (>2× faster)** · `500–2000` draws: `49.50` → **`55.70 fps`** · `3000–4500` draws: `30.20` → **`37.60 fps`**
- **Full 120 s Prologue (`-NoCardTimes`):** `49.70 fps` median, **`47.11 fps` mean**, `55.20 fps` (`500–2000`), `38.60 fps` (`3000–4500`), `36.90 fps` (`4500–7000`), **`42.4 s` world entry (−10.0 s vs v0.2.2)**, **`6415 MB` peak VRAM (−1,013 MB vs v0.2.2)**.
- **Full 120 s City (`-NoCardTimes`, 7000+ draws):** **`33.00 fps` median**, **`32.96 fps` mean**, `37.70 fps` (`3000–4500`), `33.10 fps` (`4500–7000`), `32.00 fps` (`7000+`), **`48.4 s` world entry**, **`5867 MB` peak VRAM**.

## 0.2.2 — NVIDIA Shadow, Water & Reflection Fixes + GPU/CPU Perf Pack

Ported battle-tested shadow, graphics, ray-tracing, and CPU/GPU performance fixes from Community Enhanced larp (`gamingwithhomie/larp`, GPL-3.0-or-later):

- **Tiled Sun, Hair & Local-Light Shadow Fixes (`#432`, `#1249`, `1903165`, `b7a19c6`, `eae4837`, `11db1ac`, `4e4e005`):**
  - Fixed 16×16 blocky/staircase local-light shadows (`CS_ShadowRenderTiledMiscCB`) and dark square sun/hair shadows on 32-lane NVIDIA GPUs (`9` `CS_ShadowRenderTiled*` programs now translate in exact wave-exchanged form with `LOOPS_OPEN` + Darner's `CS_TransmissionVolumetrics_Tiled` stall guard).
  - Fixed `R32_UINT` shadow classifier UAV typing, cascade tile-list scalar `UINT` SRV reads (`191ecaed66eea3b1.compute.hlsl`), and heap-picked buffer atomics on typed `R32_UINT`/`R32_SINT` views.
- **Water Mosaic, Car/Window Reflections & Shader Correctness (`#1090`, `#1293`, `#1347`, `#1691`):**
  - Added hand-written `1aa247ed3653b616.compute.hlsl` (`CS_TransmissionVolumetrics_GenerateTiles`) fixing the dark water tile mosaic near lights on NVIDIA (110 replacement shaders total).
  - Fixed approximate wave32 reflection/probe/shadow passes (`CS_GenerateShadowMasks*`, `CS_DeferredFallback_*`, `CS_Gather_Reference`, `CS_ResolveVBuffer_Voxels`, `CS_IrradianceCache_Shade*`, `CS_TV_Tiled*`) for cleaner vehicle paint and glass reflections.
  - Emitted `textureLoad.i32` for integer `image_load` views and widened/non-uniformed scalar descriptors joined across per-lane skips.
- **Ray-Tracing Stability & Performance (`7e0a7f0`, `d6fd4bf`, `#1690`):**
  - Added `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` to translated `RayQuery` calls for faster hardware triangle traversal.
  - Stripped `ALLOW_COMPACTION` on in-place BLAS updates to prevent NVIDIA `Xid 109` / 10 s `CardWait` hangs.
  - Guarded heap-indexed RT light records with `SHIFT_STRUCTURE` (`shows_structure`) to prevent RDNA 2 world-entry crashes.
- **GPU/CPU Hot-Path Optimizations (`#1587`, `#1576`, `#1683`, `#1223`, `#1642`):**
  - Zero-allocation write-watch clean-guard scan, binary-searched ahead runs, and single-block VEH fast path (`watch.rs`).
  - Stamped prefix cursor in `slotfree.rs` eliminating $O(N^2)$ deferred-free rescans.
  - In-place resting-block settlement in `pager.rs`, lock-free `peek_host_pipeline()` for read-only draw probes, and symmetric dual-CCD L3 domain pinning in `placement.rs`.

## 0.2.1 — Zero-Stutter Async PSO Compilation, Auto `nvprofile` & Series S TAAU Fallback

- **Async Geometry / Shadow / Depth-Only / Quad-Mask PSO Compilation** *(ported from OceanDrive by SpaYco)*: Non-lasting depth-tested world geometry, depth-only/shadow, and quad-mask geometry pipelines now compile asynchronously on background workers instead of stalling the render thread, eliminating almost all mid-gameplay shader-compilation stutters while keeping compute, bake, fullscreen lighting, post-processing, and UI passes synchronous. Set `LARP_WAIT_PIPELINES=1` to force synchronous compilation for deterministic benchmarks.
- **Slow PSO Stall Telemetry:** Any remaining synchronous `wait_for` pipeline stall `>= 50 ms` now logs its duration, kind (`compute`, `bake`, `graphics_depth`, `graphics_no_depth`), render-target count, and whether it compiled inline.
- **Automatic NVIDIA Shader-Heap Profile (`nvprofile`) on Play:** On NVIDIA GPUs, `vodka-launcher.exe` now silently ensures the driver shader-heap profile is registered for `vodka.exe` before launching (prompting UAC once only if administrator permission is needed, and continuing cleanly if declined).
- **Series S Native TAAU Fallback:** Hooks `frame_upscaler_pick_mode` even when DLSS/FSR is off or unavailable so Series S cleanly falls back from `FFX_FSR4` to the title's native TAAU instead of stalling or failing on unsupported Xbox FSR4 shaders.

## 0.2.0 — Auto-Updater & `vodka.exe` Rename

- **GitHub Releases Auto-Updater:** `vodka-launcher.exe` now checks `skuza-oss/vodka` GitHub Releases automatically on startup (plus a manual **Check updates** button in the sidebar footer). When a newer release is available, clicking **Update & Restart** downloads `vodka-win64.zip`, verifies its SHA-256 digest against `SHA256SUMS.txt`, updates `vodka.exe`, `shader-replace/`, `scripts/`, and self-replaces `vodka-launcher.exe` atomically while preserving saves (`data/`), `settings.ini`, shader caches, and installed runtimes.
- **Renamed Core Executable to `vodka.exe`:** Renamed the core runner binary from `larp.exe` to `vodka.exe` across Cargo packaging, release builds, and the launcher UI. Existing `launcher-config.json` files pointing to `larp.exe` automatically migrate to `vodka.exe` on load.

## 0.1.1 — Heat Haze Toggle, App Icon & MSVC Compatibility Fix

- **Heat Haze Toggle (`heat_haze` / `LARP_HEAT_HAZE=0`):** Added an experimental **Heat Haze** toggle in **VODKA → Settings → Graphics → Post-Processing & Screen Effects**, `settings.ini`, and the in-game `F10` menu. Patches the 4 `PS_EarlyComposite_HeatHaze_*` pixel shaders and 2 `CS_*ApplyDiffusionInScattering_HeatHaze` compute shaders to take their built-in zero-heat-haze paths — skipping heat shimmer distortion, motion-vector perturbation, and 6–8 spherical noise texture samples per pixel while keeping sky and atmospheric in-scattering intact.
- **Fixed `0xc0000005` in `MSVCP140.dll!_Mtx_lock` on older VC++ Redistributables:** Compiled `D3D12MemAlloc.cpp` with `_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR` so `larp.exe` initializes `std::mutex` safely on every Visual C++ 2015–2022 Redistributable version (`< 14.40` and `>= 14.40`).
- **VODKA `V` App Icon:** Replaced the launcher executable icon with a multi-resolution (`16×16`–`256×256`) Ember dark + orange `V` icon.

## 0.1.0 — VODKA (by skuza)

First standalone Windows x64 release of **VODKA**. It includes an x86-64-v3 core binary (`larp.exe`), the custom-titlebar **VODKA** Tauri v2 desktop launcher (`vodka-launcher.exe`) with the default dark + ember-orange theme, 109 compiled replacement shaders, a SHA-256 manifest, and a verified runtime downloader (`scripts/get-runtimes.ps1`).

| Sprint | Changes |
| --- | --- |
| 1 | Removed recurring draw, barrier, and range allocations, reduced lock and COM traffic, and added 1080p output and DLSS controls. |
| 2 | Coalesced copy-queue drains, reduced descriptor allocation overhead, cached root signatures, and added integer-range DXIL optimizations. |
| 3 | Hoisted redundant descriptor operations, vectorized raw buffer loads, simplified sampler and lane operations, and added depth-of-field and foliage replacements. |
| 4 | Bypassed a redundant geometry-shader path, deferred state replay, and improved depth-twin and barrier handling. Added fast-math and native DXIL operations where applicable. |
| 5 | Coalesced command lists and batched ray-tracing BVH barriers. Widened more raw loads and added native SM 6.6 replacements for classification, terrain, and deferred lighting. |
| 6 | Coalesced maintenance lists, reused ray-tracing work, and made NIS sharpening zero-copy. Added native floating-point class tests, fold optimizations, and post-processing and foliage replacements. |
| 7 | Extended copy-back coalescing and read-only depth-twin synchronization. Removed redundant bitcasts, widened more loads, and added native SM 6.6 replacements for mesh and global illumination shaders. |
| 8 | Coalesced trailing copy-back and comparison work, tightened depth-twin subresource synchronization, and trimmed a 128 MiB spare DEFAULT heap. Added guarded select elimination and further Wave32 replacements for material masks, pedestrian meshes, cloud, and hair shaders. |
| Release Polish | Fixed `DepthFunc = EQUAL` Z-fighting black spots on character skin/clothing below the neck by keeping RDNA2 unfused `v_mad_*` / `v_mac_*` as separate `fmul + fadd` (disabling `FMad` contraction and LLVM `fast` `UnsafeAlgebra` flags in `larp-shader`, and using exact `precise` unfused `SV_Position` math in `ped_mesh_common.hlsli`). Restored `precise` qualifiers on the 83 stock RT/compute replacement shaders. Added `larp prepare-shaders` for offline disk cache prewarming with live progress output. Built the player-first minimal monochrome Tauri v2 launcher with instant auto-save, clean underline settings tabs, contextual option dimming, quick graphics controls on Play, built-in **Universal MFG-Unlocker v1.7.3** (`dashdogy/MFG-Unlocker`) for native RTX 20/30/40 Streamline DLSS Frame Generation + Reflex, live palette studio, and verified runtime manager. Fixed `LARP_CAPTURE` (`note_gpu_work`) so full-res 1080p PNG captures work reliably. |
| Community Fixes | Ported 16 verified stability, accuracy, VRAM, and performance fixes from [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp): save-slot recovery & identity checks (`d522834`, `4a13f4b`), unfilled indirect draw/mesh record guards (`037e2b7`), rebound descriptor stride-table lifetime retention (`a3eef66`), GPU-owned buffer copy synchronization (`c2821e4`), disjoint GPU write-range readback preservation (`eb7ea1f`), byte-exact BC7 dictionary index decoding (`7aecddd`), `Wait32BitValueX` guest mask enforcement (`7f6b7a3`), Chapter 1 boat/binoculars view-finish hang fix (`cf2ef8f`), per-submission buffer upload deduplication (`a7b8618`), auto-lowered stream budget on `<10 GiB` GPUs (`a086408`), earlier unused mip & idle upload arena reclamation (`e159429`), 64 MiB shadow snapshot pool cap with lock-free drops (`ed3d31d`), `RwLock` on RT structure map + cached `empty_gpu`/`counts_gpu` addresses (`da4376e`), hoisted 3×4 transform loads in the RT `TRIANGLES` compute shader (`8a84753`), and idle `query::drawn` fast-path + diagnostics-gated `halves` atomics (`de3ab30`). |

| Post-Processing | Ported experimental post-processing screen-effect toggles from Darner `v2026.12.04.01` / VIda / ZiZc3 VI-Patch & `gamingwithhomie/larp` PR #591: **Depth of Field** (`depth_of_field`), **Vignette** (`vignette`), **Aim & Speed Vignette** (`aim_vignette`, build 1.0.2.1), and **Dark Screen Edges** (`dark_edges`), with per-program shader cache keying (so only the ~10–13 modified shaders re-translate when toggled off), composite shader-replacement bypass when stripped, in-game `F10` menu entries, and dedicated **Post-Processing & Screen Effects** toggles in **VODKA → Settings → Graphics**. |

D3D12 submissions fell from **152.5 to 78 command lists per frame**. Level 1–5 DXIL compiler optimizations removed **more than 28,000 static DXIL instructions** from the benchmark shader corpus.

### Benchmark Summary (Prologue Cutscene — RTX 3070 8 GB, 1080p, Series S, DLSS Quality, Hardware RT ON, Native / No FG, 8 workers, Warm Cache)

- **Original `cnf` v2 (`ce75e9b`):** `40.20 fps` median (`25.60 ms`), `36.34 fps` mean, `60.5 s` load, `7511 MB` peak VRAM.
- **VODKA Final (`x86-64-v3`):** **`49.70 fps` median (`20.10 ms`, +23.6%)**, **`45.59 fps` mean (+25.5%)**, **`52.4 s` load (-13.4%)**, **`7428 MB` peak VRAM (-83 MB)**.
  - `500–2000` draws: `43.80` → **`52.50 fps`** (+19.9%)
  - `2000–3000` draws: `32.70` → **`47.90 fps`** (+46.5%)
  - `3000–4500` draws: `27.60` → **`35.90 fps`** (+30.1%)
  - `4500–7000` draws: `31.50` → **`35.90 fps`** (+14.0%)

The project is GPL-3.0-or-later and credits VIctory, XCL, Darner, larp (CNF build), and community contributors in the [README](README.md). The source and release archives contain no game files, game code, game assets, or proprietary SDK binaries. See [LICENSE](LICENSE) for the distribution terms.
