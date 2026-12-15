"""Generate an offline comparison from the four published studies. Python 3, Pillow."""
from pathlib import Path
import base64, json, sys, io
from PIL import Image

parent, old, current, output = map(Path, sys.argv[1:])
def picture(path):
    buf=io.BytesIO()
    Image.open(path).save(buf,format="WEBP",lossless=True)
    return 'data:image/webp;base64,'+base64.b64encode(buf.getvalue()).decode()

assets=[]
for name,focus in [('pendentif',[770,640,760]),('bastet',[765,548,800]),('cube',[786,742,960]),('pavillon',[815,738,990])]:
    path=current/name
    doc=json.loads((path/'volume.json').read_text())
    lines=json.loads((path/'curves.json').read_text())
    s=doc['summary']
    art=s['art']
    stats=art['contact']
    assets.append(dict(name=name.capitalize(), focus=focus, parts=len(s['parts']), count=s['profile']['supported_rays'],
        err=[stats['before_px'],stats['after_px']], loss=art['lost_supported_rays'],
        traces=[dict(id=q['id'],a=q['samples'],b=q['image_supported'],delta=q['mean_lift_px'],
          xy=[[j['index'],*map(lambda a:round(a,2),j['pixel'])] for j in q['points']]) for q in lines],
        images=[picture(old/name/'relief.png'), picture(path/'relief.png'), picture(parent/name/doc['reference']['id']/'source.png')]))
html=Path(__file__).with_name('sculpt_report.html').read_text()
output.write_text(html.replace('/*PAYLOAD*/[]',json.dumps(assets,separators=(',',':')).replace('<','\\u003c')))
