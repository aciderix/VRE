"""Pack trusted facets.v1 GLBs and correspondence crops into an offline WebGL review."""
import base64
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import zlib

import numpy as np
from PIL import Image

parent, root, output = map(Path, sys.argv[1:])


def encode(data):
    return base64.b64encode(data).decode()


def photo(im):
    stream = io.BytesIO()
    im.convert('RGB').save(stream, 'WEBP', quality=96, method=3)
    return 'data:image/webp;base64,' + encode(stream.getvalue())


def axes(cam):
    return np.array([cam['right'], cam['up'], cam['toward_eye']])


def crops(row, folder, lines, step, source):
    """Show the same sample on all cameras, including the reserved view."""
    cam = row['camera']
    paths = sorted([s for s in lines if s['frame'] == cam['frame']],
                   key=lambda s: -len(s['points']))[:6]
    if not paths:
        return []
    width = (cam['size'][0] + step - 1) // step
    frames = [cam] + [n['camera'] for n in row['neighbors']]
    images = [Image.open(source / f['id'] / 'source.png') for f in frames]
    with (folder / cam['id'] / 'samples.bin').open('rb') as binary:
        for path in paths:
            pt = path['points'][len(path['points']) // 2]
            x, y = [int(a) // step for a in pt['pixel']]
            binary.seek(78 * (y * width + x))
            record = binary.read(78)
            assert record[0] == 4
            offsets = [(0, 0), *struct.iter_unpack('<ff', record[38:70])]
            path['photos'] = []
            for target, im, shift in zip(frames, images, offsets):
                u, v, _ = axes(target) @ pt['position']
                xy = target['center_px'] + np.array([u, -v]) * im.height + shift
                a, b = np.rint(xy).astype(int)
                path['photos'].append(photo(im.crop((a-36, b-36, a+37, b+37))))
            path['focus'] = pt['pixel']
            path['points'] = [p['pixel'] for p in path['points']]
    return paths


def pack(folder):
    doc = json.loads((folder/'facets.json').read_bytes())
    for name, digest in doc['sha256'].items():
        assert hashlib.sha256((folder/name).read_bytes()).hexdigest() == digest
    lines = json.loads((folder/'strands.json').read_bytes())
    data = (folder/'model.glb').read_bytes()
    size = struct.unpack_from('<I', data, 12)[0]
    glb = json.loads(data[20:20+size])
    step = doc['history'][0]['plan']['step_px']

    def values(i, dtype, n):
        accessor = glb['accessors'][i]
        buf = glb['bufferViews'][accessor['bufferView']]
        return np.frombuffer(data, dtype, accessor['count']*n,
                             offset=28+size+buf['byteOffset']).reshape((-1, n))

    views = []
    for q, row, mesh in zip(doc['summary']['views'], doc['inputs'], glb['meshes'], strict=True):
        cam = row['camera']
        assert q['id'] == mesh['name']
        src = parent/folder.name
        for item in [row, *row['neighbors']]:
            path = src/item['camera']['id']/'source.png'
            assert hashlib.sha256(path.read_bytes()).hexdigest() == item['hashes']['source_sha256']
        im = Image.open(src/cam['id']/'source.png')
        prim, = mesh['primitives']
        ix = values(prim['indices'], '<u4', 1).ravel()
        p = values(prim['attributes']['POSITION'], '<f4', 3)
        normal = values(prim['attributes']['NORMAL'], '<f4', 3)
        uv = values(prim['attributes']['TEXCOORD_0'], '<f4', 2)
        pixels = np.rint(uv * im.size - .5).astype(int)
        assert np.all(pixels % step == 0)
        x, y = (pixels // step).T
        status = np.array(Image.open(folder/cam['id']/'support.png'))[y, x]
        assert np.all(status != 0) and len(ix) == q['triangles']*3
        # Rotate actual exported vertices into the local camera basis.
        pos = (p @ axes(cam).T * im.height).astype('<f4')
        norm = np.rint(normal @ axes(cam).T * 127).astype('i1')
        colors = np.column_stack((norm, status)).astype('i1')
        binary = pos.tobytes()+colors.tobytes()+ix.tobytes()
        lo, hi = pos.min(axis=0), pos.max(axis=0)
        views.append(dict(stats=q, texture=photo(im), center=((lo+hi)*.5).tolist(),
                          size=(hi-lo).tolist(), origin=cam['center_px'], frames=[cam['frame']]+[
                              a['camera']['frame'] for a in row['neighbors']],
                          examples=crops(row, folder, lines, step, src), n=len(pos),
                          data=encode(zlib.compress(binary, 5))))
    return dict(name=folder.name.capitalize(), views=views)


assets = [pack(f.parent) for f in sorted(root.glob('*/facets.json'),
          key=lambda p: (p.parent.name != 'pendentif', p))]
assert assets
page = Path(__file__).with_suffix('.html').read_text()
output.write_text(page.replace('__DATA__', json.dumps(assets).replace('<',r'\u003c')))
