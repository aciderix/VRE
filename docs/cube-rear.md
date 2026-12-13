# Mechanical Cube · rear grille

[Editable VCL source](../examples/cube/rear.json) · [Indexed GLB](artwork/cube-rear.glb) · [Camera trial](../examples/cube/rear.pose.json) · [Second camera](../examples/cube/rear.camera.json)

![VRE render of a rear cassette with five separate graphite blades and four captive socket assemblies](artwork/cube-rear.png)

This is the first editable component of the [Mechanical Cube study](native-multiview.md). The [visual hull](views.md#build-and-inspect-the-cube-envelope) left the vent filled. Here an agent authored the opening, its stepped liner, five recessed blades, guide rails and hardware in VCL. The input was the rear fit window at workspace revision 2. The tilted render above uses a new inspection camera. Neither of the two reserved obliques was used for this study.

| Reference with measured features | VRE render with the initial parallel orientation |
|---|---|
| ![Detected fasteners, rails and louver edges](artwork/cube-features-rear.png) | ![The rear cassette at the same crop scale, without the rest of the cube](artwork/cube-rear-face.png) |

The image on the left includes the surrounding body. The cassette ends at the chamfered graphite carrier. The [assembly study](cube-assembly.md) adds the case, outer guards, top strips and bottom rail. The proportions of the white fascia still differ at the shoulders and lower corners. The dark spaces between the blades expose the backdrop until the housing is added.

## From measurements to controls

The [edge measurements](views.md#locate-the-hub-and-grille) locate the screw centres about 158 px apart horizontally and 146 px vertically. The leading grille run has a pitch of 20.69 px. Choosing 320 pixels per metre gives the default pitch of 0.06465625 m. This working scale is arbitrary. Five blades is an interpretation of the visible bars. The wall thicknesses, fastener profiles, materials and depth of the recess are design choices.

| Editable control | Default in metres | What to inspect after editing |
|---|---:|---|
| `pitch` | 0.06465625 | The middle blade stays fixed. The outer two blades should stay inside the opening. |
| `blade_height` | 0.028125 | Gaps and edge strips remain visible. |
| `recess` | 0.0375 | Check the side tracks at an oblique angle. |
| `socket` | 0.0121875 | The hexagonal drive stays inside its washer. |

The stepped annular shells are indexed surfaces. The remaining shapes include bevelled profiles, turned hardware and editable repetitions. The source keeps the dimensions and parameter ranges. The GLB carries the evaluated geometry.

## Pose decision

The [pose request](../examples/cube/rear.pose.json) pairs four fastener centres and the two ends of the upper rail with source pixels. The two middle-blade marks and the central brass index are check points. Their errors never affect the solver's choice. All marks come from the same reference that guided the design, so the numbers measure consistency with this image. They say little about hidden geometry.

| Candidate | Fitting RMS, px | Check RMS, px |
|---|---:|---:|
| Initial angles, reframed | 0.274 | **0.576** |
| Parallel, optimized angles | **0.202** | 0.599 |
| 12° vertical field | 0.390 | 1.004 |
| 24° | 0.803 | 1.560 |
| 36° | 1.279 | 2.059 |
| 55° | 2.280 | 2.901 |

The minimum fitting error is at yaw 179.69° and pitch −0.74°. The check error increases by about 0.023 px. Two lens hypotheses are also within 0.25 px on the fitting marks. Keep the simpler initial angles (180°, 0°) with solved framing. There is too little evidence to infer the whole cube's pose from this shallow component.

## Reproduce the study

Run from the checkout with Rust and `jq`. All work files go into a new temporary directory.

```sh
cargo build --locked --release --bin vre
d=$(mktemp -d)
v=target/release/vre
"$v" open examples/cube/rear.json "$d/rear.vre"
"$v" views references/cube/views.json refine_camera "$(cat examples/cube/rear.pose.json)" > "$d/pose.json"
jq '.seed_camera + {mode:"beauty"}' "$d/pose.json" > "$d/face.json"
"$v" render "$d/rear.vre" "$d/face.png" "$d/face.json"
"$v" render "$d/rear.vre" "$d/oblique.png" examples/cube/rear.camera.json
"$v" assembly "$d/rear.vre" '{"tolerance_m":0.00005}'
"$v" set "$d/rear.vre" pitch 0.058
"$v" render "$d/rear.vre" "$d/edited.png" "$d/face.json"
"$v" undo "$d/rear.vre"
"$v" render "$d/rear.vre" "$d/restored.png" "$d/face.json"
cmp "$d/restored.png" "$d/face.png"
"$v" export "$d/rear.vre" "$d/rear.glb" indexed
"$v" import "$d/rear.glb" "$d/reopened.vre"
"$v" inspect "$d/reopened.vre"
```

With a 0.05 mm proximity tolerance, [assembly](assembly.md) finds one connected component, 49 mesh parts, 53 touching pairs and zero detected crossings or undetermined pairs. Each of the four controls was also checked at each range endpoint separately. Undo restores a byte-identical face render. The indexed export has 7,008 triangles and 62 nodes including groups. It reopens with the same counts and passes Khronos validation without warnings or errors. Surface proximity does not certify mechanical fit or printability.
