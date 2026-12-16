"""Pack local studies and a byte-exact offline GLB updater for trusted VRE assets."""
import base64
import hashlib
from io import BytesIO
import json
from pathlib import Path
import struct
import sys

import numpy as np
from PIL import Image

project, sculpt, fit, facets, root, output = map(Path, sys.argv[1:])


def b64(data):
    return base64.b64encode(data).decode()


def load(path):
    return json.loads(path.read_bytes())


def delta(asset):
    old = (fit/asset/'assembled.glb').read_bytes()
    new = (root/'models'/asset/'model.glb').read_bytes()
    start = lambda b: 28 + struct.unpack_from('<I', b, 12)[0]
    offset = start(new)
    end = offset + len(old) - start(old)
    assert new[offset:end] == old[start(old):]
    return dict(skip=start(old), head=b64(new[:offset]), tail=b64(new[end:]),
                sha=hashlib.sha256(old).hexdigest(), target=hashlib.sha256(new).hexdigest())


def geometry(path, changes):
    data = path.read_bytes()
    header, buf = data.split(b'end_header\n', 1)
    n = int(header.split(b'element vertex ')[1].splitlines()[0])
    p = np.ndarray((n, 3), '<f4', buf, strides=(25, 4))
    t = np.ndarray(((len(buf)-25*n)//15, 3), '<u4', buf, offset=25*n+1, strides=(15, 4))
    d = np.zeros_like(p)
    for c in changes:
        assert np.array_equal(p[c['vertex']], np.array(c['position'], dtype='f'))
        d[c['vertex']] = c['delta']
    return p, d, t


def pack(asset):
    folder = root/'edits'/asset
    info = load(folder/'binding.json')['summary']
    changes = load(folder/'changes.json')
    lines = load(folder/'anchors.json')
    cameras = {v['camera']['frame']: v['camera'] for v in load(facets/asset/'facets.json')['inputs']}
    examples = []
    images = {}
    for part in changes:
        src = sculpt/asset
        p, d, t = geometry(src/'surface.ply' if part == 'body' else src/'parts'/(part+'.ply'), changes[part])
        subset = [q for q in lines if q['owner'] == part and q['decision'] == 'contributing']
        def rank(q):
            return sum(a['gap_px']-a['final_gap_px'] for a in q['points'])
        for q in sorted(subset, key=rank, reverse=True)[:5]:
            c = cameras[q['frame']]
            ref = np.array([a['before'] for a in q['points']])
            center = ref.mean(axis=0)
            axes = np.array([c['right'], c['up'], c['toward_eye']]).T
            scale = c['size'][1]
            span = max(28, np.max(np.ptp(ref @ axes, axis=0))*scale*1.65)
            inside = np.max(np.abs(p-center), axis=1)*scale < span*1.1
            ix = t[inside[t].all(axis=1)]
            ids, inverse = np.unique(ix.ravel(), return_inverse=True)
            data = np.column_stack(((p[ids]-center)@axes, d[ids]@axes)) * scale
            view = dict(points=q['points'], part=part, frame=q['frame'], id=q['id'], span=span,
                        data=b64(data.astype('<f4').tobytes()), faces=b64(inverse.astype('<u4').tobytes()))
            examples.append(view)
    for frame in {q['frame'] for q in examples} or {list(cameras)[1]}:
        c = cameras[frame]
        im = Image.open(project/asset/c['id']/'source.png')
        f = BytesIO()
        im.save(f, format='WEBP', quality=96)
        images[frame] = 'data:image/webp;base64,'+b64(f.getvalue())
    return dict(name=asset, stats=info, images=images, examples=examples, update=delta(asset))


items = [pack(a) for a in ('pendentif', 'bastet', 'cube', 'pavillon')]
template = Path(__file__).with_suffix('.html').read_text()
output.write_text(template.replace('__DATA__', json.dumps(items, separators=(',', ':')).replace('<',r'\u003c')))
