"""Optional independent check of PLY witnesses in assembled GLBs with Blender 4.3."""
from pathlib import Path
import sys
import json
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

root = Path(sys.argv[-1]).resolve()
directions = [Vector(v).normalized() for v in [(1,.349,-.277), (-.215,1,.627), (.716,-.157,1)]]

for file in sorted((root / "controles").glob("*/report.json")):
    asset = file.parent.name
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(root / "projets" / asset / "model.glb"))
    objects = {o.name:o for o in bpy.context.scene.objects if o.type == "MESH"}
    graph = bpy.context.evaluated_depsgraph_get()
    trees = {k:BVHTree.FromObject(o, graph) for k,o in objects.items()}

    def exits(name, point):
        inv = objects[name].matrix_world.inverted()
        votes = 0
        for direction in directions:
            ray = inv.to_3x3() @ direction
            _, normal, _, _ = trees[name].ray_cast(inv @ point, ray)
            if normal is not None and normal.dot(ray) > 0:
                votes += 1
        return votes

    count, checks, confirmed = 0, 0, 0
    for pair in json.loads(file.read_text())["pairs"]:
        hits = 0
        for axis, item in pair["axes"].items():
            if item["witness"] is None:
                continue
            x, y, z = item["witness"]
            point = Vector((x,-z,y))
            votes = [exits(pair[k],point) for k in ("a","b")]
            count += 1
            if min(votes) >= 2:
                checks += 1
                hits += 1
            else:
                print("REVIEW",asset,pair["a"],pair["b"],axis,votes)
        confirmed += hits > 0
    print("CHECK",asset,checks,count,confirmed,flush=True)
