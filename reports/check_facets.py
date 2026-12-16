"""Audit trusted VRE facet exports in Blender 4.3."""
import hashlib
import json
from pathlib import Path
import sys

import bpy
import numpy as np


def data(rows, field, width):
    out = np.empty((len(rows), width), dtype=np.float32)
    rows.foreach_get(field, out.ravel())
    assert np.isfinite(out).all()
    return out


def geometry(mesh, faces):
    assert len(mesh.polygons) == faces and len(mesh.loops) == 3 * faces
    assert (data(mesh.polygons, 'area', 1) > 0).all()
    return len(data(mesh.vertices, 'co', 3))


def validate(layer):
    doc = json.loads((layer/'facets.json').read_bytes())
    for name, digest in doc['sha256'].items():
        assert hashlib.sha256((layer/name).read_bytes()).hexdigest() == digest, name
    summary = doc['summary']
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(layer/'model.glb'))
    objects = {o.name: o for o in bpy.data.objects if o.type == 'MESH'}
    assert set(objects) == {v['id'] for v in summary['views']}, list(objects)
    vertices = 0
    for view, source in zip(summary['views'], doc['inputs'], strict=True):
        mesh = objects[view['id']].data
        vertices += geometry(mesh, view['triangles'])
        uv = data(mesh.uv_layers.active.data, 'uv', 2)
        assert uv.min() >= 0 and uv.max() <= 1
        images = [n.image for n in mesh.materials[0].node_tree.nodes if n.type == 'TEX_IMAGE']
        assert images and all(min(im.size) > 0 for im in images)
        # Blender imports Y-up glTF into its Z-up coordinate system.
        normals = data(mesh.polygons, 'normal', 3)
        x, y, z = source['camera']['toward_eye']
        assert (normals @ [x, -z, y] > 0).all()
    assert vertices == summary['vertices']
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.ply_import(filepath=str(layer/'surface.ply'))
    assert geometry(bpy.context.object.data, summary['triangles']) == vertices
    return dict(views=len(objects), triangles=summary['triangles'], vertices=vertices,
                verified_files=len(doc['sha256']), model_sha256=doc['sha256']['model.glb'])


root, output = map(Path, sys.argv[sys.argv.index('--') + 1:])
results = {p.name: validate(p) for p in sorted(root.iterdir()) if (p/'facets.json').is_file()}
assert results
output.write_text(json.dumps(results, indent=2) + '\n')
