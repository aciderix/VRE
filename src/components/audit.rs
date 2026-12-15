//! Read only the bounded binary PLY layout produced by components.v1.
//! Match seat triangles by exact positions, independent of vertex indices.
use super::*;
use std::collections::BTreeMap;

type Triangle = [[u32; 3]; 3];
fn canonical(mut tri: Triangle) -> (Triangle, bool) {
    if tri[1] < tri[0] && tri[1] < tri[2] {
        tri.rotate_left(1);
    } else if tri[2] < tri[0] && tri[2] < tri[1] {
        tri.rotate_left(2);
    }
    let flip = tri[2] < tri[1];
    if flip {
        tri.swap(1, 2);
    }
    (tri, flip)
}
struct Contact {
    tri: Triangle,
    flip: bool,
    part: usize,
}
pub(super) fn load_shell(
    dir: &Path,
    info: &Value,
    cancel: &AtomicBool,
) -> Result<(Mesh, Vec<[u8; 2]>)> {
    let id = info["id"]
        .as_str()
        .ok_or_else(|| Error::Invalid("missing part id".into()))?;
    let path = dir.join(format!("{id}.ply"));
    let count = |key: &str| {
        info[key]
            .as_u64()
            .filter(|n| (1..=12_000_000).contains(n))
            .map(|n| n as usize)
            .ok_or_else(|| Error::Invalid("invalid geometry count".into()))
    };
    let nv = count("vertices")?;
    let nt = count("triangles")?;
    let header = geometry::header(nv, nt);
    require(
        path.metadata()?.len() == (header.len() + 12 * nv + 15 * nt) as u64,
        "unexpected PLY size",
    )?;
    let bytes = fs::read(path)?;
    let records = bytes
        .strip_prefix(header.as_bytes())
        .ok_or_else(|| Error::Invalid("expected VRE component PLY layout".into()))?;
    let (verts, faces) = records.split_at(12 * nv);
    let mut points = Vec::with_capacity(nv);
    for v in verts.as_chunks::<12>().0 {
        let p = Vec3::from_array(
            v.as_chunks::<4>()
                .0
                .first_chunk::<3>()
                .unwrap()
                .map(f32::from_le_bytes),
        );
        require(
            p.is_finite() && p.abs().max_element() < 100.,
            "invalid part coordinates",
        )?;
        points.push(p);
    }
    let mut triangles = Vec::with_capacity(nt);
    let mut tags = Vec::with_capacity(nt);
    for (i, t) in faces.as_chunks::<15>().0.iter().enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?;
        }
        let f = t[1..13]
            .as_chunks::<4>()
            .0
            .first_chunk::<3>()
            .unwrap()
            .map(|b| u32::from_le_bytes(b) as usize);
        require(
            t[0] == 3 && t[13] <= 3 && f.iter().all(|&x| x < nv),
            "invalid component triangle",
        )?;
        triangles.push(f);
        tags.push([t[13], t[14]]);
    }
    Ok((
        Mesh {
            p: points,
            t: triangles,
            ..Default::default()
        },
        tags,
    ))
}

fn read_shell(
    dir: &Path,
    info: &Value,
    index: usize,
    contacts: &mut Vec<Contact>,
    cancel: &AtomicBool,
) -> Result<Value> {
    let id = &info["id"];
    let (mesh, meta) = load_shell(dir, info, cancel)?;
    let points = mesh.p;
    let nt = mesh.t.len();
    let mut volume = 0f64;
    let mut edges = Vec::with_capacity(3 * nt);
    let mut unattributed = 0;
    for (i, (&f, t)) in mesh.t.iter().zip(meta).enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?;
        }
        let [a, b, c] = f.map(|j| points[j].as_dvec3());
        require(
            (b - a).cross(c - a).length_squared() > 1e-22,
            "degenerate triangle",
        )?;
        volume += a.dot(b.cross(c)) / 6.;
        unattributed += usize::from(t[1] == 0);
        for j in 0..3 {
            let (s, e) = (f[j], f[(j + 1) % 3]);
            let edge = (s.min(e) as u64) << 32 | (s.max(e) as u64) << 1 | u64::from(s > e);
            edges.push(edge);
        }
        if t[0] == 1 {
            require(contacts.len() < 2_800_000, "seat budget exceeded")?;
            let (tri, flip) = canonical(f.map(|j| points[j].to_array().map(f32::to_bits)));
            contacts.push(Contact {
                tri,
                flip,
                part: index,
            });
        }
    }
    edges.sort_unstable();
    require(
        edges
            .chunk_by(|a, b| a >> 1 == b >> 1)
            .all(|s| s.len() == 2 && s[0] ^ s[1] == 1),
        "edge incidence or winding mismatch",
    )?;
    require(volume > 0., "non-positive volume")?;
    Ok(
        json!({"id":id,"triangles":nt,"volume_frame_height_cubed":volume,"untextured_faces":unattributed,"oriented_edges":true}),
    )
}

/// Check connectivity at edges, winding, signed volume and exact inset contacts.
pub fn audit(dir: &Path, cancel: &AtomicBool) -> Result<Value> {
    checkpoint(cancel)?;
    let doc = open(dir)?;
    let parts = doc["summary"]["parts"].as_array().unwrap();
    let mut contacts = Vec::new();
    let mut results = Vec::new();
    for (i, info) in parts.iter().enumerate() {
        checkpoint(cancel)?;
        results.push(read_shell(dir, info, i, &mut contacts, cancel)?);
    }
    contacts.sort_unstable_by_key(|s| s.tri);
    let mut links = BTreeMap::new();
    for pair in contacts.chunk_by(|a, b| a.tri == b.tri) {
        require(
            pair.len() == 2 && pair[0].flip != pair[1].flip && pair[0].part != pair[1].part,
            "missing or misoriented seat counterpart",
        )?;
        let (a, b) = (pair[0].part, pair[1].part);
        *links.entry((a.min(b), a.max(b))).or_insert(0usize) += 1;
    }
    let graph:Vec<_>=links.iter().map(|(&(a,b),&count)|json!({"parts":[parts[a]["id"],parts[b]["id"]],"matched_triangles":count})).collect();
    for (i, part) in parts.iter().enumerate() {
        if part["kind"] == "inset" {
            require(
                links.keys().any(|&(a, b)| a == i || b == i),
                "insert without seat",
            )?;
        }
    }
    Ok(
        json!({"operation":"audit.v1","asset":doc["summary"]["asset"],"assembly_sha256":digest(&dir.join("assembly.json"))?,"parts":results,"contacts":graph,"matched_pairs":contacts.len()/2,"unchecked":["self_intersections","wall_clearance","physical_dimensions","geometric_fidelity"]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seat_correspondence_preserves_orientation() {
        let a = [0, 0, 0];
        let b = [1, 0, 0];
        let c = [0, 1, 0];
        let key = canonical([a, b, c]);
        assert_eq!(key, canonical([b, c, a]));
        let reverse = canonical([c, b, a]);
        assert_eq!(reverse.0, key.0);
        assert_ne!(reverse.1, key.1);
    }
}
