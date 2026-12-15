"""Generate an offline review of trace.v1 with Pillow and NumPy."""
import base64
import hashlib
import io
import json
from pathlib import Path
import sys
from collections import Counter

import numpy as np
from PIL import Image

parent, old, current, out = map(Path, sys.argv[1:5])
profiles = sys.argv[5:] == ['--profiles']


def read(path):
    return json.loads(path.read_bytes())


def picture(path, lossless=True):
    buf = io.BytesIO()
    Image.open(path).save(buf, format="WEBP", lossless=lossless, method=1, quality=91)
    return 'data:image/webp;base64,' + base64.b64encode(buf.getvalue()).decode()


def calibration(path, ref):
    # Recreate the frontal preview camera from shared-vertex exports.
    eye = np.array(ref['toward_eye'])
    right = np.cross([0, 1, 0], eye)
    right /= np.linalg.norm(right)
    up = np.cross(eye, right)
    assert np.allclose(right, ref['right'], atol=1e-5) and np.allclose(up, ref['up'], atol=1e-5)
    mins, maxs = [], []
    for file in [path/'surface.ply', *sorted((path/'parts').glob('*.ply'))]:
        with file.open('rb') as binary:
            for line in binary:
                if line.startswith(b'element vertex'):
                    n = int(line.split()[-1])
                if line == b'end_header\n':
                    break
            p = np.fromfile(binary, dtype='6f4,u1', count=n)['f0'][:, :3]
        q = p @ np.stack([right, -up], axis=1)
        mins.append(q.min(axis=0))
        maxs.append(q.max(axis=0))
    hi, lo = np.max(maxs, axis=0), np.min(mins, axis=0)
    scale = 1536 * .91 / max(hi-lo)
    ratio = scale / ref['size'][1]
    center = 767.5 - (hi+lo) * (scale/2) - np.array(ref['center_px']) * ratio
    return [*center, ratio]


def differences(before, after, guides, count, new):
    # Decode the two displacements relative to the same unsculpted assembly.
    a, b = [np.asarray(Image.open(path/'delta.png'), dtype=np.int32) for path in (before, after)]
    valid = (a > 1) & (b > 1) & (a < 65535) & (b < 65535)
    delta = (b-a)/4096.
    return {s["id"]: dict(pixels=int(m.size), mean_px=float(m.mean()) if m.size else None,
                          raised_pixels=int((m > 0.1).sum()), cut_pixels=int((m < -0.1).sum()))
            for i, s in enumerate(new, count+1) for m in [delta[valid & (guides == i)]]}


assets, stats = [], []
for name, focus in [('bastet','ridge-0227'),('pendentif','ridge-0040'),
                    ('cube','ridge-0002'),('pavillon','ridge-0007')]:
    source = out/('profils' if profiles else 'traces')/name
    if profiles:
        focus = dict(bastet='ridge-0108', pendentif='ridge-0365',
                     cube='ridge-0167', pavillon='ridge-0004')[name]
    before, after = [folder/'projets'/name for folder in (old, current)]
    doc, result = [read(folder/'volume.json') for folder in (before, after)]
    manifest = read(source/'trace.json')
    summary = manifest['summary']
    base = json.loads(json.dumps(manifest['study']), parse_float=lambda x: float(np.float32(x)))
    proposed = json.loads((source/'study.json').read_bytes(), parse_float=lambda x: float(np.float32(x)))
    for file, sha in manifest['sha256'].items():
        assert hashlib.sha256((source/file).read_bytes()).hexdigest() == sha
    assert doc['history'][0] == result['history'][0]
    assert doc['history'][1]['study'] == base and result['history'][1]['study'] == proposed
    assert doc['reference'] == result['reference']
    assert [p['id'] for p in doc['summary']['parts']] == [p['id'] for p in result['summary']['parts']]
    ref = result['reference']
    frame = parent/name/ref['id']/'source.png'
    assert hashlib.sha256(frame.read_bytes()).hexdigest() == manifest['inputs'][0]['source']
    lines = read(source/'features.json')
    extra_images, projections = [], []
    if profiles:
        project = parent/name
        assert hashlib.sha256((project/'project.json').read_bytes()).hexdigest() == manifest['project_sha256']
        cameras = {q['frame']:q for q in read(project/'project.json')['views']}
        for view in manifest['inputs']:
            c = cameras[view['frame']]
            path = project/c['id']/'source.png'
            assert hashlib.sha256(path.read_bytes()).hexdigest() == view['source']
            if view['frame'] != ref['frame']:
                extra_images.append(picture(path, lossless=False))
            projections.append(dict(center=c['center_px'], right=c['right'], up=c['up'], scale=c['size'][1]))
        assert all([p["frame"] for p in s["profiles"]] == [v["frame"] for v in manifest["inputs"]] for s in lines)
    changes = differences(before, after, np.asarray(Image.open(after/'guides.png')), len(base['strokes']),
                          proposed['strokes'][len(base['strokes']):])
    assert set(changes) == {s['id'] for s in lines if s['decision']=='proposed'}
    for s in lines:
        if not profiles:
            s.pop('xyz')
        else:
            s['xyz'] = [[round(k,6) for k in p] for p in s['xyz']]
        s['change'] = changes.get(s['id'])
        s['pixels'] = [[round(k,2) for k in p] for p in s['pixels']]
        for key in ['radius_px','length_px','contrast','score']:
            s[key] = round(s[key], 4)
    previous = read(old/'controles'/name/'report.json')
    audit = read(current/'controles'/name/'report.json')
    pairs = lambda data: {(p['a'],p['b']) for p in data['pairs']}
    q = dict(**summary, status=dict(Counter(s['decision'] for s in lines)), changes=changes,
             detected_pairs=audit['detected'], added_pairs=sorted(pairs(audit)-pairs(previous)),
             triangles=sum(p['triangles'] for p in result['summary']['parts']),
             silhouette_iou=[[v['iou_after'] for v in x['summary']['checks']] for x in (doc,result)],
             lost_supported_rays=result['summary']['art']['lost_supported_rays'])
    stats.append(q)
    print(name,len(changes),'raised',sum(d['raised_pixels']>0 for d in changes.values()),
          sum(d['raised_pixels'] for d in changes.values()),'cut',sum(d['cut_pixels']>0 for d in changes.values()),sum(d['cut_pixels'] for d in changes.values()), q['added_pairs'],flush=True)
    assets.append(dict(name=name.capitalize(), focus=focus, lines=lines, summary=summary,
                       images=[picture(frame), picture(before/'relief.png'), picture(after/'relief.png'), *extra_images],
                       projections=projections,
                       cameras=[calibration(p,ref) for p in (before,after)]))
(out/'mesures.json').write_text(json.dumps(stats,indent=2)+'\n')
html = Path(__file__).with_suffix('.html').read_text()
if profiles:
    html = html.replace('0.9', '0.10').replace('Atlas des détails', 'Lire le relief')
    html = html.replace('/*INTERPRET*/',Path(__file__).with_name('interpret.js').read_text())
(out/('relief.html' if profiles else 'details.html')).write_text(html.replace('/*DATA*/[]', json.dumps(assets,separators=(',',':')).replace('<','\\u003c')))
