use super::*;
use matching::Cell;
use std::io::{Read, Seek, Write};
pub(super) const FILES: [&str; 3] = ["samples.bin", "depth.png", "support.png"];
pub(super) const COMMON: [&str; 3] = ["model.glb", "surface.ply", "strands.json"];
pub(super) const N: usize = 78;
const STATES: [&str; 7] = [
    "outside",
    "prior",
    "conflict",
    "isolated",
    "refined",
    "vetoed",
    "facet_rejected",
];

fn encode(c: Cell) -> [u8; N] {
    let mut rec = [0; N];
    rec[0] = c.state;
    rec[1] = c.part;
    rec[2..6].copy_from_slice(&c.tri.to_le_bytes());
    let [a, b] = c.pairs;
    let [before, after] = c.check.unwrap_or([-2.; 2]);
    for (out, x) in rec[6..]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip([c.raw, c.delta, a[0], a[1], b[0], b[1], before, after])
    {
        *out = x.to_le_bytes();
    }
    for (out, x) in rec[38..]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(c.registration.into_iter().flat_map(|p| p.to_array()))
    {
        *out = x.to_le_bytes();
    }
    let [a, b] = c.veto.unwrap_or([-2.; 2]);
    rec[70..74].copy_from_slice(&a.to_le_bytes());
    rec[74..78].copy_from_slice(&b.to_le_bytes());
    rec
}
pub(super) fn decode(data: [u8; N]) -> Result<Cell> {
    let x: [f32; 8] = std::array::from_fn(|i| {
        f32::from_le_bytes(data[6 + i * 4..10 + i * 4].try_into().unwrap())
    });
    require(
        data[0] < 7
            && x.iter().all(|v| v.is_finite())
            && (0.0..=3.28).contains(&x[0])
            && x[1].abs() <= 4.001,
        "invalid sample",
    )?;
    let v0 = f32::from_le_bytes(data[70..74].try_into().unwrap());
    let v1 = f32::from_le_bytes(data[74..78].try_into().unwrap());
    Ok(Cell {
        veto: (v0 >= -1.).then_some([v0, v1]),
        state: data[0],
        registration: std::array::from_fn(|i| {
            let f = |k: usize| f32::from_le_bytes(data[k..k + 4].try_into().unwrap());
            Vec2::new(f(38 + i * 8), f(42 + i * 8))
        }),
        part: data[1],
        tri: u32::from_le_bytes(data[2..6].try_into().unwrap()),
        raw: x[0],
        delta: x[1],
        pairs: [[x[2], x[3]], [x[4], x[5]]],
        check: (x[6] >= -1.).then_some([x[6], x[7]]),
    })
}
pub(super) fn save(dir: &Path, v: &View, step: usize, cells: &[Cell]) -> Result<Value> {
    let mut bin = io::BufWriter::new(fs::File::create(dir.join("samples.bin"))?);
    let mut depth = vec![];
    let mut status = vec![];
    let mut counts = [0usize; 7];
    let (mut verified, mut better, mut worse, mut linked) = (0, 0, 0, 0);
    let (mut old, mut new) = (0f64, 0f64);
    for &c in cells {
        bin.write_all(&encode(c))?;
        let z = if c.state == 0 {
            0
        } else {
            (c.z(v.cam.scale) * 20000.).round().clamp(1., 65535.) as u16
        };
        depth.extend(z.to_be_bytes());
        status.push(c.state);
        counts[c.state as usize] += 1;
        if c.state == 4 && c.part != 0 {
            linked += 1;
        }
        if let Some([a, b]) = c.check {
            verified += 1;
            old += a as f64;
            new += b as f64;
            better += usize::from(b > a + 0.01);
            worse += usize::from(b < a - 0.01);
        }
    }
    bin.flush()?;
    let (w, h) = (v.w.div_ceil(step), v.h.div_ceil(step));
    fs::write(dir.join("depth.png"), render::png_bytes(w, h, 2, &depth)?)?;
    fs::write(
        dir.join("support.png"),
        render::png_bytes(w, h, 1, &status)?,
    )?;
    let mean = |s: f64| (verified > 0).then(|| s / verified as f64);
    Ok(
        json!({"grid":[w,h],"samples":cells.len()-counts[0],"conflicts":counts[2],"isolated":counts[3],
       "restored":counts[6],"vetoed":counts[5],"refined":counts[4],"linked_refined":linked,"check":{"compared":verified,"before":mean(old),"after":mean(new),
        "improved":better,"worse":worse}}),
    )
}

pub(super) fn read(dir: &Path) -> Result<(Value, Facets)> {
    let file = dir.join("facets.json");
    require(
        file.metadata()?.len() < 1_000_000,
        "oversized facet manifest",
    )?;
    let doc: Value = serde_json::from_slice(&fs::read(file)?)?;
    let plan: Facets = serde_json::from_value(doc["history"][0]["plan"].clone())?;
    plan.validate()?;
    require(
        doc["schema_version"] == 1
            && doc["history"][0]["operation"] == "facets.v1"
            && doc["summary"]["operation"] == "facets.v1"
            && doc["summary"]["asset"] == plan.asset
            && doc["owners"]
                .as_array()
                .is_some_and(|s| !s.is_empty() && s.len() <= 25)
            && doc["inputs"]
                .as_array()
                .is_some_and(|s| s.len() == plan.views.len()),
        "invalid facets manifest",
    )?;
    for name in COMMON {
        require(
            doc["sha256"][name] == digest(&dir.join(name))?,
            "facet hash mismatch",
        )?;
    }
    for (i, spec) in plan.views.iter().enumerate() {
        let r: Report = serde_json::from_value(doc["inputs"][i]["camera"].clone())?;
        r.camera()?;
        require(
            r.frame == spec.frame
                && doc["summary"]["views"][i]["id"] == spec.id
                && doc["inputs"][i]["neighbors"]
                    .as_array()
                    .is_some_and(|a| a.len() == 4),
            "invalid facet camera",
        )?;
        for name in FILES {
            let path = format!("{}/{name}", r.id);
            require(
                doc["sha256"][&path] == digest(&dir.join(&path))?,
                "facet map hash mismatch",
            )?;
        }
    }
    Ok((doc, plan))
}

pub(crate) fn inspect(dir: &Path) -> Result<Value> {
    Ok(read(dir)?.0["summary"].take())
}

pub fn strand(dir: &Path, id: &str) -> Result<Value> {
    let (doc, _) = read(dir)?;
    let path = dir.join("strands.json");
    require(path.metadata()?.len() < 64_000_000, "oversized strands")?;
    let lines: Vec<Value> = serde_json::from_slice(&fs::read(path)?)?;
    let q = lines
        .into_iter()
        .find(|q| q["id"] == id)
        .ok_or_else(|| Error::Invalid("unknown strand".into()))?;
    Ok(json!({"asset":doc["summary"]["asset"],"strand":q}))
}

pub(crate) fn query(dir: &Path, frame: usize, x: usize, y: usize) -> Result<Value> {
    let (doc, plan) = read(dir)?;
    let i = plan
        .views
        .iter()
        .position(|v| v.frame == frame)
        .ok_or_else(|| Error::Invalid("unknown facet frame".into()))?;
    let row = &doc["inputs"][i];
    let r: Report = serde_json::from_value(row["camera"].clone())?;
    let cam = r.camera()?;
    let step = plan.step_px;
    require(x < r.size[0] && y < r.size[1], "pixel outside facet")?;
    let [w, h] = r.size.map(|s| s.div_ceil(step));
    let (a, b) = (
        ((x + step / 2) / step).min(w - 1),
        ((y + step / 2) / step).min(h - 1),
    );
    let uv = Vec2::new((a * step) as f32, (b * step) as f32);
    let mut f = fs::File::open(dir.join(r.id).join("samples.bin"))?;
    require(
        f.metadata()?.len() == (w * h * N) as u64,
        "bad facet sample count",
    )?;
    f.seek(io::SeekFrom::Start(((b * w + a) * N) as u64))?;
    let mut data = [0; N];
    f.read_exact(&mut data)?;
    let c = decode(data)?;
    let mut record = json!({"asset":plan.asset,"id":plan.views[i].id,"frame":frame,"pixel":uv.to_array(),"status":STATES[c.state as usize]});
    if c.state == 0 {
        return Ok(record);
    }
    if c.part != 0 {
        require(
            c.part as usize <= doc["owners"].as_array().unwrap().len(),
            "invalid owner",
        )?;
        record["candidate"] = json!({"part":doc["owners"][c.part as usize-1],"triangle":c.tri});
    }
    let p = unproject(cam, uv, c.z(cam.scale));
    let mut links = vec![];
    for (j, a) in row["neighbors"].as_array().unwrap().iter().enumerate() {
        let other: Report = serde_json::from_value(a["camera"].clone())?;
        let view = other.camera()?;
        let mut link = json!({"frame":other.frame,"relative_deg":a["relative_deg"],"projected":view.project(p).to_array()});
        if c.state >= 2 {
            link["registration_px"] = json!(c.registration[j].to_array());
            link["registered_pixel"] = json!((view.project(p) + c.registration[j]).to_array());
        }
        if j == 2 {
            link["role"] = json!("veto");
            link["correlation_before_proposed"] = json!(c.veto);
        } else if j == 3 {
            link["role"] = json!("check");
            link["correlation_before_after"] = json!(c.check);
        } else {
            link["role"] = json!("search");
            if c.state >= 2 {
                let [d, score] = c.pairs[j];
                let hit = unproject(cam, uv, c.raw - d / cam.scale);
                link["peak_pixel"] = json!((view.project(hit) + c.registration[j]).to_array());
                link["peak_score"] = json!(score);
                link["peak_delta_px"] = json!(d);
            }
        }
        links.push(link);
    }
    record["position"] = json!(p.to_array());
    record["original_z"] = json!(c.raw);
    record["delta_px"] = json!(c.applied());
    record["proposed_px"] = json!(c.delta);
    record["views"] = json!(links);
    Ok(record)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_layout_is_reversible() {
        let c = Cell {
            state: 4,
            raw: 1.52,
            delta: -1.3,
            part: 17,
            tri: 73512,
            pairs: [[2., 0.93], [1.2, 0.84]],
            registration: [Vec2::new(-1., 3.); 4],
            check: Some([0.38, 0.87]),
            veto: Some([0.31, 0.75]),
        };
        let d = decode(encode(c)).unwrap();
        assert_eq!(
            (d.raw, d.delta, d.pairs, d.check, d.veto),
            (c.raw, c.delta, c.pairs, c.check, c.veto)
        );
        assert_eq!(
            (d.tri, d.part, d.registration),
            (c.tri, c.part, c.registration)
        );
        assert!(decode([255; N]).is_err());
        assert!(decode(encode(Cell::default())).unwrap().check.is_none());
    }
}
