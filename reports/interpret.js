// Optional evidence strip for interpret.v1. Reproject the measured path in
// each original frame and show the signed profile separately from contrast.
interpretation=(()=>{
 const labels={raised:'Saillie',groove:'Creux',flat_contrast:'Contraste sans relief net',
  conflict:'Profils contradictoires',variable_appearance:'Aspect variable',uncertain:'Indéterminé',
  mixed:'Profil dispersé',flat:'Profil plat',missing:'Mesure absente'};
 const color=key=>({raised:'#75ebbe',groove:'#81bcff',flat_contrast:'#d5b0ff',conflict:'#ff8879',variable_appearance:'#ffcc7b'}[key]||'#c2d0d5');
 const number=(x,n=2)=>x===null?'—':(x>0?'+':'')+fmt(x,n)+' px';
 const tag=(name,text)=>{const a=document.createElement(name);a.textContent=text;return a};
 const style=tag('style',`
 #filter{width:42%}#identifier{min-width:135px}#prev,#next{padding:7px 10px}
 @media(max-width:550px){#filter{width:100%}}
 #strip{display:grid;grid-template-columns:repeat(auto-fit,minmax(134px,1fr));gap:10px;width:100%;margin:12px 0 5px}
 #strip article{min-width:0;background:#112029;border-radius:10px;padding:10px;font-size:14px}
 #strip canvas{border-radius:5px;margin:6px 0 9px;width:100%}
 #strip strong{font-size:18px;display:block}
 #strip .muted{color:#a7b3bb}
 #strip header{font-size:13px;font-weight:600;letter-spacing:.02em}
 .grid{grid-template-columns:minmax(0,1fr) minmax(0,1.24fr)}
 @media(max-width:850px){.grid{grid-template-columns:1fr}}
 @media(max-width:520px){#strip{grid-template-columns:repeat(2,minmax(0,1fr))}}
 `);
 document.head.append(style);
 const row=el('frames').parentNode;
 row.replaceChildren(tag('small','Profils par angle de vue'));
 const strip=tag('div','');strip.id='strip';row.append(strip);
 const hint=tag('p','Les vues sans correspondance restent visibles pour inspection. Les vignettes montrent les projections estimées. Masquer les lignes pour examiner la texture.');
 hint.className='foot';row.append(hint);
 document.querySelector('main > p.foot').textContent='Les rendus comparent les guides de la version 0.8 aux mêmes guides complétés par la sélection 0.10. La profondeur est prédite. Le signe positif indique une saillie et le signe négatif un creux. Les mesures ne donnent aucune dimension physique.';
 function init(s){
  el('info').textContent=s.candidates+' tracés examinés   ·   '+s.existing+' guides initiaux   ·   '+s.raised+' saillie'+(s.raised>1?'s':'')+' et '+s.grooves+' gravure'+(s.grooves>1?'s':'')+' automatiques   ·   '+(s.classes.conflict||0)+' cas contradictoires';
  const filter=el('filter');
  filter.replaceChildren(new Option('Interventions','added'),new Option('Tout examiner','all'));
  for(const [key,n] of Object.entries(s.classes))filter.add(new Option(labels[key]+' ('+n+')',key));
  filter.add(new Option('Symétries','sym'));
 }
 function review(s){
  const m=s.change;
  el('reason').style.color=color(s.class);
  el('reason').textContent=labels[s.class]+'   ·   '+(m?'geste appliqué':s.decision==='protected'?'zone protégée':'à examiner');
  el('note').textContent='Tracé '+(s.polarity==='bright'?'clair':'sombre')+' · '+(s.previous_decision==='proposed'?'retenu en 0.9':'écarté en 0.9')+' · '+(m?'consigne de '+number(s.suggested_lift_px):'aucun geste ajouté en 0.10');
  return [['Contraste retrouvé',s.matched+' / '+s.views.length],['Profil de référence',number(s.profiles[0].median_px)],['Variation moyenne',m?number(m.mean_px,3):'—'],['Pixels modifiés > 0,1 px',m?m.cut_pixels+m.raised_pixels:'—']];
 }
 function profiles(s){
  if(!images||!s)return;
  strip.replaceChildren(...s.profiles.map((p,i)=>{
   const card=tag('article','');
   const img=images[i?i+2:0];
   const cam=item.projections[i];
   const dot=(x,y)=>x[0]*y[0]+x[1]*y[1]+x[2]*y[2];
   const d=i?s.views[i-1].offset_px:[0,0];
   const pts=s.xyz.map(q=>[cam.center[0]+cam.scale*dot(q,cam.right)+d[0],cam.center[1]-cam.scale*dot(q,cam.up)+d[1]]);
   const center=axis=>{const a=pts.map(q=>q[axis]);return (Math.min(...a)+Math.max(...a))/2};
   const width=Math.max(65,s.length_px*1.35);
   const cx=center(0),cy=center(1);
   const canvas=document.createElement('canvas');canvas.width=300;canvas.height=240;
   const ctx=canvas.getContext('2d');
   ctx.drawImage(img,cx-width/2,cy-width*0.4,width,width*0.8,0,0,300,240);
   if(el('show').checked){
    ctx.beginPath();
    for(const [x,y] of pts)ctx.lineTo(150+300*(x-cx)/width,120+300*(y-cy)/width);
    ctx.strokeStyle='#061725b0';ctx.lineWidth=7;ctx.stroke();
    ctx.strokeStyle=p.matched?'#ffdb68':'#e0e6ea';ctx.lineWidth=3;ctx.stroke();
   }
   const result=tag('strong',p.matched?number(p.median_px):'—');
   result.style.color=p.matched?color(p.vote):'#9baab3';
   const detail=tag('div',p.matched?labels[p.vote]:'Non aligné');
   detail.className='muted';
   card.append(tag('header',i?'Trame '+p.frame:'Référence'),canvas,result,detail);
   card.title=p.samples+' points valides · écart médian absolu '+(p.mad_px===null?'indisponible':fmt(p.mad_px)+' px');
   return card;
  }));
 }
 return {init,review,profiles,color};
})();
