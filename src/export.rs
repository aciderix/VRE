use super::*;
use std::collections::{BTreeMap, HashMap};
use surface::Mesh;
use video::View;
#[derive(Clone, Copy)]
pub struct Label {
    pub view: Option<usize>,
    pub part: usize,
}

pub fn assign(m: &Mesh, views: &[View], c: &Settings, cancel: &AtomicBool) -> Result<Vec<Label>> {
    let tol = 1.5 * surface::SIDE / c.grid as f32;
    let adj = m.neighbors();
    let mut normals = m.n.clone();
    // Smooth the selection field, not the geometry, for coherent texture patches.
    for _ in 0..6 {
        let old = normals.clone();
        for (i, n) in normals.iter_mut().enumerate() {
            let sum = adj[i].iter().map(|&j| old[j]).sum::<Vec3>();
            *n = (sum + old[i] * 2.).normalize_or_zero();
        }
    }
    m.t.par_iter()
        .map(|&[a, b, d]| {
            checkpoint(cancel)?;
            let p = (m.p[a] + m.p[b] + m.p[d]) / 3.;
            let n = (normals[a] + normals[b] + normals[d]).normalize_or_zero();
            let part = c
                .parts
                .iter()
                .position(|r| r.contains(p))
                .unwrap_or(c.parts.len());
            let mut view = None;
            let mut best = 0.01;
            for (i, v) in views.iter().enumerate() {
                let incidence = v.cam.eye.dot(n);
                if incidence <= 0.015 {
                    continue;
                }
                if let Some(k) = v.visible(p, tol) {
                    let angle = v.yaw.to_radians();
                    let priority =
                        1. + 0.34 * (2. * angle).cos().powi(8) + 0.12 * angle.cos().powi(8);
                    let score = incidence * priority * (v.sdf[k] / 5.).clamp(0.25, 1.);
                    if score > best {
                        best = score;
                        view = Some(i);
                    }
                }
            }
            Ok(Label { view, part })
        })
        .collect()
}
#[derive(Default)]
struct Buffer {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}
impl Buffer {
    fn add(&mut self, bytes: &[u8]) -> usize {
        let index = self.views.len();
        self.views
            .push(json!({"buffer":0,"byteOffset":self.bin.len(),"byteLength":bytes.len()}));
        self.bin.extend(bytes);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        index
    }
    fn accessor(&mut self, bytes: &[u8], kind: &str, count: usize) -> usize {
        let index = self.accessors.len();
        let view = self.add(bytes);
        self.accessors.push(json!({"bufferView":view,"componentType":if kind=="SCALAR"{5125}else{5126},"count":count,"type":kind}));
        index
    }
}
fn chunk(bytes: &[u8], tag: &[u8], out: &mut Vec<u8>) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(tag);
    out.extend(bytes);
}
pub fn glb(
    dir: &Path,
    m: &Mesh,
    views: &[View],
    labels: &[Label],
    c: &Settings,
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    glb_layout(dir, m, views, labels, c, cancel, None)
}
pub(crate) fn glb_layout(
    dir: &Path,
    m: &Mesh,
    views: &[View],
    labels: &[Label],
    c: &Settings,
    cancel: &AtomicBool,
    offsets: Option<&[[f32; 3]]>,
) -> Result<Vec<Value>> {
    let mut buffers = Buffer::default();
    let mut groups = BTreeMap::new();
    for (label, f) in labels.iter().zip(&m.t) {
        groups
            .entry((label.part, label.view))
            .or_insert_with(Vec::new)
            .push(*f);
    }
    let mut materials = vec![
        json!({"name":"unsupported","doubleSided":true,"pbrMetallicRoughness":{"metallicFactor":0,"baseColorFactor":[0.195,0.195,0.195,1]}}),
    ];
    let mut images = vec![];
    let mut textures = vec![];
    let mut mats = vec![0; views.len()];
    for (i, v) in views.iter().enumerate() {
        checkpoint(cancel)?;
        if !groups.keys().any(|k| k.1 == Some(i)) {
            continue;
        }
        let index = buffers.add(&render::png_bytes(v.w, v.h, 3, &v.rgb)?);
        let id = format!("frame-{:06}", v.frame);
        images.push(json!({"bufferView":index,"mimeType":"image/png","name":id}));
        mats[i] = materials.len();
        materials.push(json!({"name":id,"doubleSided":true,"pbrMetallicRoughness":{"metallicFactor":0,"roughnessFactor":1,"baseColorTexture":{"index":textures.len()}},"extensions":{"KHR_materials_unlit":{}}}));
        textures.push(json!({"source":textures.len(),"sampler":0}));
    }
    require(
        !images.is_empty(),
        "no visible texture source, check poses and masks",
    )?;
    let mut nodes = vec![json!({"name":c.name})];
    let mut meshes = vec![];
    let mut parts = vec![];
    for i in 0..=c.parts.len() {
        let name = c.parts.get(i).map_or("body", |r| r.id.as_str());
        let mut primitives = vec![];
        let mut total = 0;
        for (&(part, view), faces) in &groups {
            if part != i {
                continue;
            }
            checkpoint(cancel)?;
            let mut ids = HashMap::new();
            let (mut pos, mut norm, mut uv, mut ix) = (vec![], vec![], vec![], vec![]);
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &j in faces.iter().flatten() {
                let next = ids.len() as u32;
                let id = ids.entry(j).or_insert_with(|| {
                    let p = m.p[j];
                    lo = lo.min(p);
                    hi = hi.max(p);
                    pos.extend(p.to_array().into_iter().flat_map(f32::to_le_bytes));
                    norm.extend(m.n[j].to_array().into_iter().flat_map(f32::to_le_bytes));
                    if let Some(k) = view {
                        let v = &views[k];
                        let tex = (v.cam.project(p) + Vec2::splat(0.5))
                            / Vec2::new(v.w as f32, v.h as f32);
                        uv.extend(tex.to_array().into_iter().flat_map(f32::to_le_bytes));
                    }
                    next
                });
                ix.extend(id.to_le_bytes());
            }
            let count = ids.len();
            let p = buffers.accessor(&pos, "VEC3", count);
            buffers.accessors[p]["min"] = json!(lo.to_array());
            buffers.accessors[p]["max"] = json!(hi.to_array());
            let n = buffers.accessor(&norm, "VEC3", count);
            let mut attrs = json!({"POSITION":p,"NORMAL":n});
            if view.is_some() {
                attrs["TEXCOORD_0"] = json!(buffers.accessor(&uv, "VEC2", count));
            }
            let indices = buffers.accessor(&ix, "SCALAR", faces.len() * 3);
            primitives.push(
                json!({"attributes":attrs,"indices":indices,"material":view.map_or(0,|k|mats[k])}),
            );
            total += faces.len();
        }
        parts.push(json!({"id":name,"triangles":total,"node":(!primitives.is_empty()).then_some(nodes.len())}));
        if !primitives.is_empty() {
            nodes.push(json!({"name":name,"mesh":meshes.len()}));
            meshes.push(json!({"name":name,"primitives":primitives}));
        }
    }
    nodes[0]["children"] = json!((1..nodes.len()).collect::<Vec<_>>());
    let doc = json!({"asset":{"version":"2.0","generator":"VRE","extras":{"scale":"relative"}},"extensionsUsed":["KHR_materials_unlit"],"scene":0,"scenes":[{"nodes":[0]}],
 "nodes":nodes,"meshes":meshes,"materials":materials,"images":images,"textures":textures,"samplers":[{"magFilter":9729,"minFilter":9729,"wrapS":33071,"wrapT":33071}],
 "buffers":[{"byteLength":buffers.bin.len()}],"bufferViews":buffers.views,"accessors":buffers.accessors});
    if let Some(shifts) = offsets {
        let mut exploded = doc.clone();
        for (i, t) in shifts.iter().enumerate() {
            exploded["nodes"][i + 1]["translation"] = json!(t);
        }
        write_glb(&dir.join("exploded.glb"), &exploded, &buffers.bin)?;
    }
    write_glb(&dir.join("model.glb"), &doc, &buffers.bin)?;
    Ok(parts)
}
fn write_glb(path: &Path, doc: &Value, bin: &[u8]) -> Result<()> {
    let mut json = serde_json::to_vec(doc)?;
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = (28 + json.len() + bin.len()) as u32;
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(length.to_le_bytes());
    chunk(&json, b"JSON", &mut out);
    chunk(bin, b"BIN\0", &mut out);
    fs::write(path, out)?;
    Ok(())
}

/// Shared-vertex working surface. Preserve the material and part references
/// as face properties even for readers that do not consume glTF.
pub fn ply(dir: &Path, m: &Mesh, labels: &[Label]) -> Result<()> {
    ply_file(&dir.join("surface.ply"), m, labels)
}

pub(crate) fn ply_header(vertices: usize, faces: usize) -> String {
    format!(
        "ply\nformat binary_little_endian 1.0\ncomment VRE RH Y up relative frame height\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty uchar stereo_match\nelement face {}\nproperty list uchar int vertex_indices\nproperty uchar part_id\nproperty uchar texture_view\nend_header\n",
        vertices, faces
    )
}

pub(crate) fn ply_file(path: &Path, m: &Mesh, labels: &[Label]) -> Result<()> {
    use std::io::Write;
    let mut out = io::BufWriter::new(fs::File::create(path)?);
    out.write_all(ply_header(m.p.len(), m.t.len()).as_bytes())?;
    for (i, p) in m.p.iter().enumerate() {
        for value in p.to_array().into_iter().chain(m.n[i].to_array()) {
            out.write_all(&value.to_le_bytes())?;
        }
        out.write_all(&[m.matched[i] as u8])?;
    }
    for (f, l) in m.t.iter().zip(labels) {
        out.write_all(&[3])?;
        for &idx in f {
            out.write_all(&(idx as i32).to_le_bytes())?;
        }
        out.write_all(&[(l.part + 1) as u8, l.view.map_or(0, |v| v as u8 + 1)])?;
    }
    out.flush()?;
    Ok(())
}

/// Separate solids in the same relative coordinates as their source scene.
/// Use an explicit preview material without borrowing evidence from the source textures.
pub(crate) fn filigree_glb(
    dir: &Path,
    solids: &[(String, Mesh)],
    cancel: &AtomicBool,
) -> Result<()> {
    let doc = json!({"asset":{"version":"2.0","generator":"VRE","extras":{"scale":"relative"}},
        "scene":0,"scenes":[{"nodes":[]}],"nodes":[],"meshes":[],"materials":[],
        "buffers":[{"byteLength":0}],"bufferViews":[],"accessors":[]});
    append_layer(&dir.join("model.glb"), doc, vec![], solids, cancel)
}

fn array(doc: &mut Value, key: &str) -> Result<Vec<Value>> {
    doc[key]
        .as_array_mut()
        .map(std::mem::take)
        .ok_or_else(|| Error::Invalid(format!("missing GLB {key}")))
}

/// Accept the two-chunk, embedded, untransformed parent written by glb_layout.
/// Append to existing tables so the original nodes, indices and image bytes stay intact.
pub(crate) fn assembled_glb(
    dir: &Path,
    sculpt: &Path,
    parts: &[Value],
    solids: &[(String, Mesh)],
    cancel: &AtomicBool,
) -> Result<()> {
    let names = parts
        .iter()
        .map(|p| p["id"].as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    let (doc, bin) = read_embedded(&sculpt.join("model.glb"), &names)?;
    append_layer(&dir.join("assembled.glb"), doc, bin, solids, cancel)
}

fn read_embedded(path: &Path, parts: &[String]) -> Result<(Value, Vec<u8>)> {
    require(
        (32..=350_000_000).contains(&path.metadata()?.len()),
        "invalid GLB size",
    )?;
    let data = fs::read(path)?;
    let word = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    require(
        data.len() >= 32
            && &data[..4] == b"glTF"
            && word(4) == 2
            && word(8) == data.len()
            && &data[16..20] == b"JSON",
        "invalid GLB header",
    )?;
    let end = 20 + word(12);
    require(
        end <= 16_000_000
            && end % 4 == 0
            && end + 8 <= data.len()
            && &data[end + 4..end + 8] == b"BIN\0"
            && word(end) + end + 8 == data.len()
            && word(end) % 4 == 0,
        "invalid GLB chunk",
    )?;
    let doc: Value = serde_json::from_slice(&data[20..end])?;
    require(
        doc["asset"]["generator"] == "VRE"
            && doc["buffers"] == json!([{"byteLength":word(end)}])
            && doc["scenes"] == json!([{"nodes":[0]}])
            && doc["scene"] == 0
            && doc["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .all(|i| i.get("uri").is_none() && i["bufferView"].is_u64())
            })
            && doc["nodes"]
                .as_array()
                .is_some_and(|n| n.len() == parts.len() + 1)
            && doc["meshes"]
                .as_array()
                .is_some_and(|m| m.len() == parts.len())
            && doc["nodes"][0]["children"] == json!((1..=parts.len()).collect::<Vec<_>>())
            && ["rotation", "translation", "scale", "matrix"]
                .iter()
                .all(|k| doc["nodes"][0].get(k).is_none())
            && parts
                .iter()
                .enumerate()
                .all(|(i, p)| doc["nodes"][i + 1] == json!({"name":p,"mesh":i})),
        "unsupported sculpt GLB layout",
    )?;
    Ok((doc, data[end + 8..].to_vec()))
}

mod morph;
pub(crate) use morph::{Change, morph};

fn append_layer(
    path: &Path,
    mut doc: Value,
    bin: Vec<u8>,
    solids: &[(String, Mesh)],
    cancel: &AtomicBool,
) -> Result<()> {
    let mut buffers = Buffer {
        bin,
        views: array(&mut doc, "bufferViews")?,
        accessors: array(&mut doc, "accessors")?,
    };
    let mut nodes = array(&mut doc, "nodes")?;
    let mut meshes = array(&mut doc, "meshes")?;
    let mut materials = array(&mut doc, "materials")?;
    let material = materials.len();
    materials.push(json!({"name":"preview-brass","pbrMetallicRoughness":{"metallicFactor":0.55,"roughnessFactor":0.32,"baseColorFactor":[0.86,0.49,0.16,1]}}));
    let first = nodes.len();
    for (name, m) in solids {
        checkpoint(cancel)?;
        let mut attribute = |values: &[Vec3]| {
            let bytes = values
                .iter()
                .flat_map(|p| p.to_array())
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>();
            buffers.accessor(&bytes, "VEC3", values.len())
        };
        let p = attribute(&m.p);
        let n = attribute(&m.n);
        buffers.accessors[p]["min"] =
            json!(m.p.iter().copied().reduce(Vec3::min).unwrap().to_array());
        buffers.accessors[p]["max"] =
            json!(m.p.iter().copied().reduce(Vec3::max).unwrap().to_array());
        let bytes =
            m.t.iter()
                .flatten()
                .flat_map(|&i| (i as u32).to_le_bytes())
                .collect::<Vec<_>>();
        let ix = buffers.accessor(&bytes, "SCALAR", m.t.len() * 3);
        nodes.push(json!({"name":name,"mesh":meshes.len()}));
        meshes.push(json!({"name":name,"primitives":[{"attributes":{"POSITION":p,"NORMAL":n},"indices":ix,"material":material}]}));
    }
    if first == 0 {
        doc["scenes"][0]["nodes"] = json!((0..nodes.len()).collect::<Vec<_>>());
    } else {
        nodes[0]["children"] = json!((1..nodes.len()).collect::<Vec<_>>());
    }
    doc["nodes"] = Value::Array(nodes);
    doc["materials"] = Value::Array(materials);
    doc["meshes"] = Value::Array(meshes);
    doc["buffers"][0]["byteLength"] = json!(buffers.bin.len());
    doc["bufferViews"] = Value::Array(buffers.views);
    doc["accessors"] = Value::Array(buffers.accessors);
    write_glb(path, &doc, &buffers.bin)
}
