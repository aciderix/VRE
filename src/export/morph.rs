//! Append a sparse morph to every texture primitive of each edited part.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    pub vertex: usize,
    pub position: [f32; 3],
    pub delta: [f32; 3],
    pub normal_delta: [f32; 3],
}

fn sparse(b: &mut Buffer, count: usize, items: &[(u32, [f32; 3])]) -> usize {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    if items.len() < count {
        lo = Vec3::ZERO;
        hi = Vec3::ZERO;
    }
    let mut a = json!({"componentType":5126,"count":count,"type":"VEC3"});
    if !items.is_empty() {
        let mut ix = vec![];
        let mut data = vec![];
        for &(i, d) in items {
            ix.extend(i.to_le_bytes());
            data.extend(d.into_iter().flat_map(f32::to_le_bytes));
            lo = lo.min(Vec3::from(d));
            hi = hi.max(Vec3::from(d));
        }
        let indices = b.add(&ix);
        let values = b.add(&data);
        a["sparse"] = json!({"count":items.len(),"indices":{"bufferView":indices,"componentType":5125},
            "values":{"bufferView":values}});
    }
    a["min"] = json!(lo.to_array());
    a["max"] = json!(hi.to_array());
    b.accessors.push(a);
    b.accessors.len() - 1
}

fn positions(b: &Buffer, key: &Value) -> Result<std::ops::Range<usize>> {
    let bad = || Error::Invalid("invalid VRE position layout".into());
    let index = |v: &Value| {
        v.as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .ok_or_else(bad)
    };
    let a = b.accessors.get(index(key)?).ok_or_else(bad)?;
    let v = b.views.get(index(&a["bufferView"])?).ok_or_else(bad)?;
    let start = index(&v["byteOffset"])?;
    let count = index(&a["count"])?;
    require(
        a["componentType"] == 5126
            && a["type"] == "VEC3"
            && a.get("sparse").is_none()
            && a.get("byteOffset").is_none()
            && v["buffer"] == 0
            && v.get("byteStride").is_none()
            && (1..=12_000_000).contains(&count)
            && start <= b.bin.len()
            && v["byteLength"] == count * 12
            && start + count * 12 <= b.bin.len(),
        "unsupported vertex layout",
    )?;
    Ok(start..start + count * 12)
}

pub(crate) fn morph(
    path: &Path,
    source: &Path,
    names: &[String],
    edits: &BTreeMap<String, Vec<Change>>,
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    let (mut doc, bin) = read_embedded(source, names)?;
    if edits.is_empty() {
        fs::copy(source, path)?;
        return Ok(vec![]);
    }
    let mut buf = Buffer {
        bin,
        views: array(&mut doc, "bufferViews")?,
        accessors: array(&mut doc, "accessors")?,
    };
    let mut reports = vec![];
    let mut budget = 18_000_000;
    for (name, changes) in edits {
        let i = names
            .iter()
            .position(|n| name == n)
            .ok_or_else(|| Error::Invalid("unknown morph node".into()))?;
        let mesh = &mut doc["meshes"][i];
        let mut lookup = HashMap::new();
        for change in changes {
            require(
                Vec3::from(change.delta).length() <= 0.008
                    && Vec3::from(change.normal_delta).length() <= 2.001
                    && lookup
                        .insert(change.position.map(f32::to_bits), change)
                        .is_none(),
                "ambiguous or invalid change",
            )?;
        }
        let mut seen = std::collections::HashSet::new();
        let mut copies = 0;
        require(
            mesh.get("weights").is_none() && !changes.is_empty(),
            "invalid target",
        )?;
        let prims = mesh["primitives"]
            .as_array_mut()
            .ok_or_else(|| Error::Invalid("no primitives".into()))?;
        for p in prims {
            checkpoint(cancel)?;
            require(
                p.get("targets").is_none() && p["attributes"]["NORMAL"].is_u64(),
                "invalid morph source",
            )?;
            let range = positions(&buf, &p["attributes"]["POSITION"])?;
            let n = range.len() / 12;
            require(n <= budget, "vertex budget")?;
            budget -= n;
            let (mut pos, mut normals) = (vec![], vec![]);
            for (j, raw) in buf.bin[range].as_chunks::<12>().0.iter().enumerate() {
                let key = [0, 4, 8].map(|i| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap()));
                if let Some(q) = lookup.get(&key) {
                    seen.insert(key);
                    copies += 1;
                    if q.delta != [0.; 3] {
                        pos.push((j as u32, q.delta));
                    }
                    if q.normal_delta != [0.; 3] {
                        normals.push((j as u32, q.normal_delta));
                    }
                }
            }
            let a = sparse(&mut buf, n, &pos);
            let b = sparse(&mut buf, n, &normals);
            p["targets"] = json!([{"POSITION":a,"NORMAL":b}]);
        }
        require(seen.len() == changes.len(), "incomplete morph transfer")?;
        mesh["weights"] = json!([1.0]);
        mesh["extras"]["targetNames"] = json!(["VRE-relief"]);
        reports.push(json!({"id":name,"vertices":changes.len(),"glb_copies":copies}));
    }
    doc["buffers"][0]["byteLength"] = json!(buf.bin.len());
    doc["bufferViews"] = Value::Array(buf.views);
    doc["accessors"] = Value::Array(buf.accessors);
    write_glb(path, &doc, &buf.bin)?;
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_bounds_include_implicit_zeros() {
        let mut b = Buffer::default();
        let i = sparse(&mut b, 6, &[(3, [1., 2., 3.])]);
        assert_eq!(b.accessors[i]["min"], json!([0., 0., 0.]));
        assert_eq!(b.accessors[i]["max"], json!([1., 2., 3.]));
        assert_eq!(b.accessors[i]["sparse"]["count"], 1);
        assert_eq!(&b.bin[..4], &3u32.to_le_bytes());
        let j = sparse(&mut b, 5, &[]);
        assert!(b.accessors[j].get("sparse").is_none());
        assert_eq!(b.accessors[j]["max"], json!([0., 0., 0.]));
    }
}
