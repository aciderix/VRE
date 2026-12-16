"""Blender 4.3 audit of trusted GLB and PLY layers and optional sculpted parents."""
import hashlib
import json
from pathlib import Path
import sys

import bmesh
import bpy
from mathutils.bvhtree import BVHTree


def load_glb(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(path))
    return {o.name: o for o in bpy.data.objects if o.type == 'MESH'}


def check_surface(obj, part):
    mesh = bmesh.new()
    mesh.from_mesh(obj.data)
    mesh.transform(obj.matrix_world)
    assert len(mesh.faces) == part['triangles']
    assert all(e.is_contiguous for e in mesh.edges)
    assert all(v.is_manifold for v in mesh.verts)
    assert mesh.calc_volume(signed=True) > 0
    euler = len(mesh.verts) - len(mesh.edges) + len(mesh.faces)
    assert euler == (0 if part.get('closed') or 'opening' in part else 2)
    tree = BVHTree.FromBMesh(mesh)
    mesh.faces.ensure_lookup_table()
    collisions = sum(1 for i, j in tree.overlap(tree)
                     if i < j and set(mesh.faces[i].verts).isdisjoint(mesh.faces[j].verts))
    mesh.free()
    assert collisions == 0, (obj.name, collisions)
    return tree


def validate(layer, parent):
    doc = json.loads((layer/'details.json').read_bytes())
    objects = load_glb(layer/'model.glb')
    assert set(objects) == {p['id'] for p in doc['parts']}
    trees = {p['id']: check_surface(objects[p['id']], p) for p in doc['parts']}
    pairs = [[i, j] for i, t in trees.items() for j, u in trees.items() if j > i and t.overlap(u)]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for part in doc['parts']:
        bpy.ops.wm.ply_import(filepath=str(layer/'parts'/(part['id']+'.ply')))
        check_surface(bpy.context.object, part)
    result = dict(validated_glb_and_ply=len(trees), layer_pairs=pairs,
                  model_sha256=hashlib.sha256((layer/'model.glb').read_bytes()).hexdigest())
    if parent:
        result['parent_sha256'] = hashlib.sha256((parent/'model.glb').read_bytes()).hexdigest()
        contacts = []
        for name, obj in load_glb(parent/'model.glb').items():
            mesh = bmesh.new()
            mesh.from_mesh(obj.data)
            mesh.transform(obj.matrix_world)
            tree = BVHTree.FromBMesh(mesh)
            mesh.free()
            contacts.extend([i, name] for i, t in trees.items() if t.overlap(tree))
            del tree
        result['parent_pairs'] = contacts
    if (layer/'assembled.glb').is_file():
        summary = json.loads((layer/'filigree.json').read_bytes())['summary']
        accepted = {p['id'] for p in summary['fit'] if p['decision'] == 'include'}
        mounted = load_glb(layer/'assembled.glb')
        assert len(mounted) == summary['assembled_parts']
        assert set(mounted).intersection(trees) == accepted
        if parent:
            original = json.loads((parent/'volume.json').read_bytes())['summary']['parts']
            assert set(mounted) == accepted.union(p['id'] for p in original)
            for p in original:
                obj = mounted[p['id']]
                assert len(obj.data.polygons) == p['triangles']
                assert len(obj.data.uv_layers) > 0
        for p in doc['parts']:
            if p['id'] in accepted:
                check_surface(mounted[p['id']], p)
        result['assembled_parts'] = len(mounted)
        result['assembled_sha256'] = hashlib.sha256((layer/'assembled.glb').read_bytes()).hexdigest()
    return result


root, out, *parents = [Path(p).resolve() for p in sys.argv[sys.argv.index('--')+1:]]
results = {}
for path in sorted(root.glob('*/filigree.json')):
    folder = path.parent
    if (folder/'model.glb').is_file():
        result = validate(folder, parents[0]/folder.name if parents else None)
        results[folder.name] = result
        print('AUDIT', folder.name, len(result['layer_pairs']),
              len(result.get('parent_pairs', [])), flush=True)
with out.open('x') as file:
    json.dump(results, file, indent=2)
    file.write('\n')
