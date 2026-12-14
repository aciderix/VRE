# Stone Guardian turntable

This is an AI-generated turntable video of the Stone Guardian, supplied by the user on 14 December 2026, with 36 views calibrated from it. The test asks whether enough consistent views from all around let an agent build a better model than one original image does. Like the [generated sheets](../../generated/README.md), these views are generated witnesses. The video generator invented the sides and back from the [original](../../guardian.png), which shows the subject in three-quarter view. Never label them as observed.

| File | Content |
|---|---|
| `turntable.mp4` | The video: 12 s, 1920 × 1080, 24 fps, 288 frames. |
| `angles.json` | Each frame's measured turn (`band`) and the frames picked every 10° (`picks`). |
| `sheet.png` | The 36 picked frames, cropped to 475 × 508 px windows, in a 6 × 6 sheet. |
| `views.json` | VRE workspace with one view per 10° and approved outlines. Camera yaw is minus the object's turn; pitch is 0. 27 views have the role `fit`. The 9 `holdout` views start at 20° and repeat every 40°: y020, y060 … y340. |

## How the angles were measured

The rotation is not uniform. Depending on the quarter turn, it runs from 1.1 to 2.0° per frame. At a constant speed, the 90° profile would have been frame 100; it is frame 111. Each frame's angle comes from the scroll of the hieroglyph band on the base. A strip of the band is phase-correlated between consecutive frames, and the shifts are integrated. One turn, from frame 28 to frame 284, is normalised to 360°. Frame 28 faces the camera. Outlines come from `view_mask` with `holes` off, a step of 4 and a drift of 18 to 24, because the dark stone is close to the backdrop. The extraction and calibration scripts are not in the repository. `angles.json` keeps their output so that the sheet can be checked against the video.

## Results before any correction

**The views agree with each other.** A visual hull was carved from the 27 fit views. It predicts the 9 held-out views at IoU 0.849–0.928, with an outline RMS of 10.4–16.9 px. The fit views reach 0.855–0.930, so the held-out views do as well. The generated video behaves like one rigid object.

**The current Guardian against the views.** `examples/guardian.json` was compared with `"scale":"source"`, 12 views per call. IoU is 0.735–0.847 and the outline RMS is 13–27 px. The worst views are the rear three-quarters.

| Held-out view | y020 | y060 | y100 | y140 | y180 | y220 | y260 | y300 | y340 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| IoU | 0.765 | 0.781 | 0.800 | 0.743 | 0.832 | 0.760 | 0.795 | 0.760 | 0.806 |

Over 12 views 30° apart, the mean IoU is 0.782 and the outline RMS 17.5 px. In `proportions.ratio`, the model is 4% too wide, 1% too tall and 7% too shallow: 1.039, 1.011 and 0.927. The base falls short by 20–47 px in most views. The skull overshoots by 22–43 px at 80°, 240°, 280° and 290°. Seen by eye, the views show:
- a double halo ring with about 24 inward rays, where the model has a single ring;
- a sun emblem on the back of the head, where the model has a fin at the nape;
- a flat collar that wraps round to the back, where the model's collar is conical.

**Caveats.**
- `compare_views` compares at most 16 views per call. It fits one scale per call, so the numbers shift slightly with the set: the hull gives 0.81–0.87 on a five-view set.
- Its camera fit assumes a box. It lists every view of this round bust in `inconsistent_views`.
- It refuses held-out views. The numbers above come from a copy of the workspace with every role set to `fit`.
- Two held-out frames, 140° and 180°, were looked at during the first inspection.

## Commands

```sh
v=target/release/vre
w=references/turntable/guardian/views.json
"$v" views "$w" views '{}'
"$v" call examples/guardian.json compare_views '{"views":["y000","y030","y090","y150","y210","y270","y330"],"scale":"source"}' /tmp/guardian.png --views "$w"
jq '.views[].role = "fit"' "$w" > references/turntable/guardian/all-fit.json
"$v" call examples/guardian.json compare_views '{"views":["y020","y060","y100","y140","y180","y220","y260","y300","y340"],"scale":"source"}' --views references/turntable/guardian/all-fit.json
rm references/turntable/guardian/all-fit.json
```

The all-fit copy must sit next to `sheet.png`. Delete it after use: the held-out views remain the final evaluation.
