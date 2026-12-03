# Foreground hair brightness flicker (continuation fork, 2026-12-03)

Owner: continuation fork (`TheRifai/VKtory`). State: **open, no fix applied**. Measurements are on
RX 9070 XT / RADV 26.3.1, GE-Proton11-16, save `rt3`, warm shader store, fixed camera, 60-frame
bursts at world+15 s. Builds: `0a4f361` (clamp), `250c459` (PR #1 revert, merged as `4ce8071`),
`d9fd712` (current main).

## The symptom

The ponytail in the lower-left foreground changes brightness in scattered frames while the rest of
the picture is stable. It is present on the clamp build and after the PR #1 revert; PR #1 only
restores the correct indoor lighting, it does not cause or cure the hair signal.

- Hair crop (3840x2161 PPM, x 0..480, y 1500..2040) mean luma on PR #1: slow decay ~0.2-0.5/frame
  with jumps of +1.3 to +3.0 every 2-3 frames (frames 6, 9, 11, 14, 17, 19, 28, 30 in one burst).
- Strict A-B-A pixels in the head crop (x 0..900, y 800..1900): 1.56 % mean, 6.25 % worst triple,
  mean |frame delta| 2.09. The toggling set is a stable subset of ponytail pixels, with pairwise
  Jaccard 0.3-0.5 across bright frames.
- The matte wall crop changes ~0.08 luma/frame, and a hard TV cut (frame 41) does not move the hair
  (hair-vs-TV change correlation -0.13).
- A jump is a broad brightening of hair pixels (at frame 6, 47 % of crop pixels +2 luma, only 6 % -2),
  not a few strands moving. Early frames show a real ~4 px/frame leftward idle animation, but the
  brightness jumps continue after the hair is static.
- Plots and crops: `Scarlett/hair-flicker-plot.png`, `hair-flicker-pr1-sheet.png`,
  `hair-flicker-pr1-diffs.png` (copy of `VKtory-capture/` evidence).

## What was excluded

- **Exposure pair ping-pong.** Consecutive dumps show two written 1x1 R32G32B32A32 copies stable at
  3.93-3.94 and -6.83 to -6.85, and the wall is flat. Mechanism of `docs/learnings/exposure-pair.md`
  would darken/brighten the whole frame every second frame.
- **TV/video content.** The TV cut at frame 41 is uncorrelated with hair changes; the pattern also
  appears with the TV toggle key.
- **Vertex stride rebind.** The hair VS uses no vertex buffers; the old `VKB_VB_CACHE` runtime A/B is
  gone.
- **Image-store type.** The hair PS (`2d0cace6`), VS (`1df91ec8`) and sim (`0e45e59e`) modules in
  the PR's shader store have no `OpImageWrite`; the 64x320 width table is read as float from an
  R32_SFLOAT view.
- **One draw a frame / presenter duplication.** All 60 frames are complete and distinct.
- **The clamp itself.** The flicker is on both sides of PR #1.

## Live candidates, ranked

1. Stale/partial fills of the hair's own inputs. The VS fetches a CPU-written **64x320 R32_FLOAT
   strand-width table** (`docs/learnings/textures-garbled.md`), the PS demotes fragments when
   `TEXCOORD_6` (coverage = width x transform scale) is below a per-pixel noise value, and the sim
   dispatches fetch images and do buffer atomics. A subset of width values or strand records changing
   would toggle exactly the stable pixel subset observed. The 60-frame dump run
   (`VKtory-capture/hair-dumps/`) found the width table **unchanged** across 30 dump requests
   (one hash, 960 nonzero words, max 0.001), so the table itself is not the toggling value in that
   window — the strand simulation/visibility buffers remain live.
2. Hair visibility buffer (`2560x1440 R32G32_UINT`) -> tile classification -> indirect resolve. A
   stale tile list or indirect record could drop strands for a frame; expected signature is more
   block-aligned than the observed strand-aligned set, so this ranks below (1).
3. Shadow temporal resolve / shadow map not finished (the documented boat face-shadow dropout,
   `docs/TASKS.md` "Shadows flicker..."). Its shape is a 1-in-30 whole-region dropout, unlike this
   hair-only ~2 luma change; low rank.

## Diagnostics attempted and their limits

- Env probes without code changes (`VKtory-capture/hair-ab-*`): first pair ABA pixels 1.56 % control
  vs 0.95 % with `VKB_REFRESH_MS=50`, but a second pair 0.44 % control vs 1.37 % with the same
  toggle; `VKB_FILL_PARTIAL=0` gave 1.58 %. Run-to-run spread exceeds the toggle effect:
  **inconclusive**, not evidence for or against (1).
- `shot.dump` of `1x1 R32G32B32A32_SFLOAT` and `64x320 R32_SFLOAT` on 30 consecutive presents
  (`hair-dumps/`): table hash constant, exposure copies stable.
- `shot.texcheck` and scripted F9 both stalled the 60-shot burst (15-18 shots, no tlring marks); do
  not use them for this capture.
- `shot.probe` at the ponytail (`0.052 0.810`, `0.078 0.833`, `hair-probe2/`): the probe frame lost
  the device with a GPUVM fault at op 1171 (before the hair draw), so it named no writer. Two more
  probes on merged main `d9fd712` with a single point and 4-texel square (`hair-probe3/`) also lost
  the device (`0xffff80001efff000` READ_INVALID) after 237 and 197 lines. The earlier probe at
  higher points (`hair-probe/`) completed but sampled the head, not the ponytail. Pixel history is
  therefore not usable here without first understanding that fault; do not keep rerunning it.

## Next measurement

Repeat `pixprobe` at the ponytail points, with one probe per run and no other triggers; if the device
loss repeats, first capture the look-back ring (`VKB_TLCAP=log`) and 60-frame burst without the probe.
If a probe names the writer, instrument that buffer (or add the optional native-resolution hair crop
to `present/lookback.rs`, off by default). Do not disable stochastic transparency, force a refresh
every frame, or re-introduce the view clamp as a "fix".

## Look-back ring (added 2026-12-03)

Scripted `F9` via `VICTORY_KEYS_FILE` works when it is the only trigger (earlier stalls came from
combining it with `shot.dump`/`shot.texcheck`). Two runs on merged main `d9fd712`:

- `VKB_TLCAP=log` (`f9-test/`): `tlcap.py --ring --thr 2` flags 22 frames with one-frame 32x32 block
  changes in the head/hair area (blocks x 0-5, y 7-15) by 5-6 luma. This confirms the effect in the
  look-back path without any extra per-frame copies.
- `VKB_TLCAP=1` (`f9-stage/`): the stage ring records the 80x45 tile images (R8_UINT flags and four
  R32_UINT masks). One-frame texel flips occur in those images on most of the same presents, but a
  coordinate decode of the stage bin shows only **0-4 of ~20-66** flipped texels fall in the hair's
  tile region (x < 14, y >= 30 of 80x45); the rest cluster around x 39-49 / y 0-22. So the tile pass
  does not specifically explain the hair change — its small per-frame jitter noise is present everywhere.
  `VKB_TLCAP=1` adds barriers and can hide a race; the `log` run is the control.
