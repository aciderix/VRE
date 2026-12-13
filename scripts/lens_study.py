"""Reproduce the five framing experiments with a built VRE CLI. Standard library only."""

import argparse
import csv
import json
from pathlib import Path
from struct import pack, unpack
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIELDS = [12, 20, 28, 36, 45, 55, 65]
STUDIES = {
    "relic": "Inspect the hanging cap and the center stone in profile.",
    "automaton": "Check pupil spacing and the gap between the foot cuffs.",
    "gate": "Inspect the lantern heights and the arch opening at the pitch limit.",
    "guardian": "Inspect eye spacing and the distance from the brow jewel to the nose.",
    "sanctuary": "Check the lanterns and the width of the pavilion relative to the island.",
}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write(path, data):
    with path.open("x", encoding="utf-8") as file:
        json.dump(data, file, indent=2, ensure_ascii=False, allow_nan=False)
        file.write("\n")


def agent_precision(value):
    # The CLI presents fractional values at f32 precision. The checkpoint
    # retains the original f64 measurements as well as the f32 camera.
    return json.loads(json.dumps(value), parse_float=lambda x: unpack("f", pack("f", float(x)))[0])


def study(cli, output, asset, note):
    def run(*args):
        return json.loads(subprocess.check_output([cli, *args]))

    source = ROOT / f"examples/{asset}.json"
    png = ROOT / f"references/{asset}.png"
    settings = ROOT / f"references/{asset}.json"
    folder = output / asset
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        spec, decision, restored = tmp / "settings.json", tmp / "decision.json", tmp / "copy.vre"
        original = run("register", source, png, settings)
        write(spec, dict(read(settings), lens_trials_deg=FIELDS))
        fit = run("register", source, png, spec)
        # Study-specific veto. Never pick a different focal length on the check set.
        rejected = fit["check_delta_vs_orthographic_px"] > 0
        if rejected:
            note = "Check RMS increased. Retain the constrained orthographic camera. " + note
        write(decision, {
            "revision": fit["revision"],
            "status": "rejected" if rejected else "baseline",
            "note": note,
            "secondary": {"width": 840, "height": 840, "mode": "clay", "yaw": 68, "pitch": 8},
        })
        run("checkpoint", source, png, spec, decision, folder)
        run("restore", folder, restored)
        if restored.read_bytes() != (folder / "project.vre").read_bytes():
            raise ValueError(f"{asset} failed restoration")
        saved = read(folder / "alignment.json")
        if agent_precision(fit) != agent_precision(saved):
            raise ValueError(f"{asset} registration changed during checkpoint")

        fit = saved
        baseline = fit["lens_trials"][0]
        camera = output / "orthographic" / f"{asset}.json"
        write(camera, baseline["camera"])
        run("render", restored, camera.with_suffix(".png"), camera)

        working = fit["comparison"].copy()
        if rejected:
            working["camera"] = baseline["camera"]
        path = output / "working" / f"{asset}.json"
        write(path, working)
        run("compare", restored, png, path)

    return [asset, original["check_rms_px"], baseline["check_rms_px"],
            fit["comparison"]["camera"].get("fov_y_deg", "ortho"),
            fit["check_rms_px"], fit["check_delta_vs_orthographic_px"],
            working["camera"].get("fov_y_deg", "ortho")]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New directory for renders and checkpoints")
    parser.add_argument("--cli", type=Path, default=ROOT / "target/release/vre")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    (args.output / "orthographic").mkdir()
    (args.output / "working").mkdir()
    with (args.output / "results.csv").open("x", encoding="utf-8", newline="") as file:
        table = csv.writer(file, lineterminator="\n")
        table.writerow(["asset", "legacy_check_px", "ortho_check_px", "fit_choice_deg",
                        "choice_check_px", "check_delta_px", "working_camera_deg"])
        for asset, note in STUDIES.items():
            row = study(args.cli, args.output, asset, note)
            table.writerow(row)
            print(f"{asset}: check RMS {row[1]:.1f} -> {row[2]:.1f} -> {row[4]:.1f} px, "
                  f"working camera {row[-1]}", flush=True)


if __name__ == "__main__":
    main()
