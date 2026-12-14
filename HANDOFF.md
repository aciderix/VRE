# Handoff · Combine image evidence with high-level modelling

Work on `work/vre-creative-workshop`. Fetch and fast-forward before edits. Leave main untouched. Reply in French and keep repository text in English. See [the previous handoff](https://github.com/aciderix/VRE/blob/99fad70/HANDOFF.md).

## Direction

The user clarified that a reconstruction should combine MCP modelling operators with photogrammetry and depth maps on all available views. The agent should author meaningful editable parts, never hand-build the subject triangle by triangle. Use the registered point and patch tests as evidence for the modelling tools. Avoid fitting an old eyeballed mesh. Do not use the uncommitted draft scripts/author/bastet.py. The optional turntable importer remains deferred.

## Current milestone

[Joint registration](docs/joint-registration.md) now solves common camera settings for seven overlapping construction frames. The MCP replay uses nine manually marked landmarks and three separate checks. Check error fell from 7.18 to 1.98 px RMS. This experiment and the brow/iris transfer are measurement tests only. The previous branch tip 99fad70 passed CI. The current workspace suite passed 291 tests, with 25 ignored. Formatting, clippy, MCP replay, GLB re-import and external validation passed.

## Dense image-first test (Claude, 14 December)

Read [docs/turntable-photogrammetry.md](docs/turntable-photogrammetry.md). [scripts/turntable_photogrammetry.py](scripts/turntable_photogrammetry.py) builds every base from the 27 fit views and scores it on the 9 holdouts with the exact turntable projection. The axis is at column 236.0. `compare_views` is not used: its box camera fit misjudges this subject's scale by 7 to 15%.

| Base | Held-out IoU | Detail NCC |
|---|---:|---:|
| Hand-made Guardian, rigidly placed | 0.657 | – |
| One view plus depth map | 0.642 | – |
| Hull | 0.924 | 0.275 |
| Photogrammetry | 0.917 | 0.351 |
| Photogrammetry, smoothed | 0.886 | 0.480 |
| Relative depth alone | 0.795 | 0.244 |

The base is plane-sweep stereo fused by free-space carving. Relative depth correlates at 0.61 with stereo and harms the result when used as geometry; keep it as a cue only. A pedestal lathe measured from the silhouettes reaches 0.982 in its rows. The script writes VCL edits for the base surface (inferred, about 140k triangles) and the pedestal. Apply them to a new project to model on them; they are not committed because they are regenerated in 15 minutes.

With fewer views ([scripts/turntable_view_count.py](scripts/turntable_view_count.py)):
- the outline saturates at about 8 views (0.930);
- front and profile give 0.782, and adding a three-quarter view 0.860;
- opposite views repeat each other;
- stereo adds detail only with neighbours within about 20°, so it helps at 18 views or more.

The halo is measured and built as editable parts by [scripts/turntable_halo.py](scripts/turntable_halo.py) ([doc](docs/turntable-photogrammetry.md#a-measured-halo)). In its region of the held-out views, the silhouette goes from 0.871 for the base to 0.898 with the halo; the hand-made model scores 0.559. Image prediction drops from 0.271 to 0.239, because the measured faces are flat where stereo kept the relief.

Next part to measure: the collar. It is a flat pectoral that wraps round to the back. Measure its profile per angle from the silhouettes and the base, as for the pedestal, then check it on the held-out views. Then the head.

Open:
- The surface is rough. Smoothing erodes thin parts. Try a TSDF fusion of the stereo depths, or carving that keeps thin parts tested on fit views.
- Measure the next parts the same way and check each on the holdouts: the collar profile, the halo with `measure_face` and blueprint traces.
- Porting this to a Rust VRE tool is deferred until the user asks.

## Next steps

Use all 27 fit views of the [turntable](references/turntable/guardian/README.md) with local relative fields. The nine holdouts are for frozen evaluation only. The generated images are imperfect witnesses. Use verified local depth maps under out/fusion/batch0 and batch1 if available. The next modelling target is a native high-level solid from fused evidence. Keep numeric uncertainty, source registration, measured constraints and explicit design decisions distinct. Continue [step 14](docs/roadmap.md#next-steps) with partial tracks around the orbit and image matching. Keep the local studies as regression tests.

## Verification

Run cargo fmt --all --check, cargo clippy --locked --workspace --all-targets --all-features -- -D warnings, cargo test --locked --workspace --all-features and cargo build --release --locked --bin vre. From the repository root run python3 -B scripts/guardian_registration.py out/fresh-registration with a new directory. No model or weights are needed for that study.
