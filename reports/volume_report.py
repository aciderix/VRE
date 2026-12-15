"""Generate the standalone French inspector for the four VRE 0.6 studies.
python reports/volume_report.py ../Phase1-HQ/projets ../Phase3/projets ../Phase4/projets ../Phase4/coupes.html
Dependencies for report generation only: Pillow and NumPy.
"""
from pathlib import Path
import base64, json, sys, zlib
import numpy as np
from PIL import Image

parent, assembly, volumes, output = map(Path, sys.argv[1:])
def encode(buf):
    return base64.b64encode(buf).decode()

items=[]
for name, point in [('pavillon',[730,342]), ('bastet',[910,125]), ('pendentif',[840,355]), ('cube',[459,133])]:
    path=volumes/name
    doc=json.loads((path/'volume.json').read_text())
    source=parent/name/doc['reference']['id']/'source.png'
    old=assembly/name
    pieces=json.loads((old/'assembly.json').read_text())['history'][0]['settings']['pieces']
    ids=np.asarray(Image.open(old/'part.png'))
    lo=np.asarray(Image.open(old/'depth.png'),dtype=float)/20000
    hi=np.asarray(Image.open(old/'rear.png'),dtype=float)/20000
    for i,part in enumerate(pieces,1):
        m=ids==i
        if part.get('inset') is None:
            lo[m]=hi[m]=0
        else:
            lo[m]+=part['inset']
    flags=np.asarray(Image.open(path/'anchor.png'))
    prior=np.stack((lo,hi),axis=-1).astype('<f4')
    vis=Image.open(path/'layers.png')
    x0,y0,x1,y1=Image.open(old/'part.png').getbbox()
    w,h=vis.size
    r=doc['summary']
    items.append(dict(name=name.capitalize(),point=point,box=[max(0,x0-35),max(0,y0-20),min(w,x1+35),min(h,y1+20)],
        count=r['profile']['supported_rays'],frame=doc['reference']['frame'],
        votes=doc['history'][0]['settings']['votes'],frames=[q['frame'] for q in doc['inputs'] if q.get('carving')],
        src=encode(source.read_bytes()),data=encode(zlib.compress(prior.tobytes()+flags.tobytes()+(path/'layers.bin').read_bytes(),6))))
template=Path(__file__).with_name('volume_report.html').read_text()
output.write_text(template.replace('/*DATA*/[]',json.dumps(items,ensure_ascii=False).replace('<','\\u003c')))
