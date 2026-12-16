"""Blender 4.3 audit for locally generated VRE binding and morph directories."""
import hashlib
import json
from pathlib import Path
import sys
import bpy
import numpy as np
from mathutils.bvhtree import BVHTree


def coords(rows):
    a = np.empty((len(rows), 3), dtype=np.float32)
    rows.foreach_get('co', a.ravel())
    assert np.isfinite(a).all()
    return a


def topology(obj):
    m = obj.data
    tri = np.empty((len(m.polygons), 3), dtype=np.int32)
    assert len(m.loops) == tri.size
    m.loops.foreach_get('vertex_index', tri.ravel())
    return tri


def xyz(v):
    x, y, z = np.array(v, dtype=np.float32)
    return x, -z, y


def check(root, name):
    models = root/'models'/name
    edits = root/'edits'/name
    doc = json.loads((models/'morph.json').read_bytes())
    summary = doc['summary']
    binding = json.loads((edits/'binding.json').read_bytes())
    changes = json.loads((edits/'changes.json').read_bytes())
    path = models/'model.glb'
    assert hashlib.sha256(path.read_bytes()).hexdigest() == doc['sha256']['model.glb']
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(path), merge_vertices=False)
    objects = {o.name: o for o in bpy.data.objects if o.type == 'MESH'}
    assert set(objects) == set(binding['nodes']) and len(objects) == summary['nodes']
    report = {}
    local = {}
    for part, obj in objects.items():
        keys = obj.data.shape_keys
        if part not in changes:
            assert keys is None
            continue
        key = keys.key_blocks['VRE-relief']
        assert key.value == 1
        before = coords(keys.key_blocks[0].data)
        after = coords(key.data)
        delta = after - before
        moving = np.any(delta != 0, axis=1)
        expected = {xyz(c['position']): xyz(c['delta']) for c in changes[part] if any(c['delta'])}
        seen = set()
        for v in np.flatnonzero(moving):
            pos = tuple(before[v])
            assert np.linalg.norm(delta[v] - expected[pos]) < 1e-6
            seen.add(pos)
        assert seen == expected.keys(), (part, len(seen), len(expected))
        tri = topology(obj)
        mask = moving[tri].any(axis=1)
        t = tri[mask]
        def normals(p):
            a, b, c = p[t].transpose(1, 0, 2)
            return np.cross(b-a, c-a)
        n = normals(before)
        for weight in (.25, .5, .75, 1):
            cur = normals(before + delta*weight)
            assert np.all((n*cur).sum(axis=1) > 0)
        report[part] = dict(moved=len(seen), copies=int(moving.sum()), faces=len(t),
                            peak_px=float(np.linalg.norm(delta, axis=1).max()*binding['summary']['height_px']))
        local[part] = (after, t)
    # Test the edited faces against the rest of the final sculpture.
    trees = {k: BVHTree.FromPolygons(p.tolist(), t.tolist(), all_triangles=True)
             for k, (p, t) in local.items()}
    for part, obj in objects.items():
        if not local:
            break
        points = local[part][0] if part in local else coords(obj.data.vertices)
        tri = topology(obj)
        other = BVHTree.FromPolygons(points.tolist(), tri.tolist(), all_triangles=True)
        for k, tree in trees.items():
            hits = tree.overlap(other)
            if part == k:
                # The GLB splits vertices at texture seams. Compare coordinates too.
                t = local[k][1]
                hits = [(a, b) for a, b in hits if not
                        set(map(tuple, points[t[a]])) & set(map(tuple, points[tri[b]]))]
            assert not hits, (name, part, k, len(hits), hits[:3])
        del other
    return dict(nodes=len(objects), targets=report, edited_face_intersections=0)


base, output = map(Path, sys.argv[sys.argv.index('--')+1:])
result = {p.name: check(base, p.name) for p in sorted((base/'models').iterdir()) if p.is_dir()}
assert result
output.write_text(json.dumps(result, indent=2)+'\n')
