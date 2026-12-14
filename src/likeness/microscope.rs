//! Full-resolution, fixed-pose inspection. All observations are in source
//! coordinates. Surface locations and material values belong to the model.
mod geometry;
use super::{digest, field};
use crate::{
    face::{difference, lab},
    render::{self, Camera, View},
    views,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use vre_core::{Control, Error, Project, Result, views::Role};

#[derive(Deserialize, serde::Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    #[default]
    Texture,
    Colour,
    Outline,
    Detail,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub view: String,
    pub camera: Camera,
    pub region_px: Option<[u32; 4]>,
    pub part: Option<String>,
    #[serde(default)]
    pub rank: Rank,
    #[serde(default = "tile_size")]
    #[schemars(range(min = 8, max = 128))]
    pub tile_px: u32,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "page_size")]
    #[schemars(range(min = 1, max = 12))]
    pub limit: usize,
}
fn tile_size() -> u32 {
    48
}
fn page_size() -> usize {
    6
}

#[derive(Default, Clone, Copy)]
struct Texture {
    n: usize,
    source: f64,
    render: f64,
    error: f64,
}

impl Texture {
    fn add(&mut self, source: f64, render: f64) {
        self.n += 1;
        self.source += source;
        self.render += render;
        self.error += (source - render).abs();
    }
    fn mean(self, v: f64) -> f64 {
        v / self.n.max(1) as f64
    }
    fn data(self) -> Value {
        if self.n == 0 {
            return Value::Null;
        }
        json!({"pairs":self.n,"source":self.mean(self.source),"render":self.mean(self.render),"mae":self.mean(self.error)})
    }
}

#[derive(Default, Clone)]
struct Stats {
    shared: usize,
    missing: usize,
    extra: usize,
    colour: f64,
    lab_sum: [[f64; 3]; 2],
    texture: [Texture; 2],
    detail: f64,
    detail_n: usize,
    peak: f64,
    peak_at: usize,
}
impl Stats {
    fn count(&self) -> usize {
        self.shared + self.missing + self.extra
    }
    fn score(&self, rank: &Rank) -> f64 {
        match rank {
            Rank::Outline => (self.missing + self.extra) as f64 / self.count().max(1) as f64,
            Rank::Detail => self.detail / self.detail_n.max(1) as f64,
            Rank::Colour => self.colour / self.shared.max(1) as f64,
            Rank::Texture => self
                .texture
                .iter()
                .map(|t| t.mean(t.error))
                .fold(0., f64::max),
        }
    }
    fn data(&self) -> Value {
        json!({"shared_px":self.shared,"missing_px":self.missing,"extra_px":self.extra,
            "mean_lab":(self.shared>0).then(||self.lab_sum.map(|rgb|rgb.map(|c|c/self.shared as f64))),
            "mean_de76":(self.shared>0).then(||self.colour/self.shared as f64),
            "contrast_1px":self.texture[0].data(),"contrast_4px":self.texture[1].data(),
            "source_detail":(self.detail_n>0).then(||self.detail/self.detail_n as f64)})
    }
    fn merge(&mut self, s: &Self) {
        self.shared += s.shared;
        self.extra += s.extra;
        self.missing += s.missing;
        self.colour += s.colour;
        for (sum, v) in self
            .lab_sum
            .iter_mut()
            .flatten()
            .zip(s.lab_sum.iter().flatten())
        {
            *sum += v;
        }
        self.detail += s.detail;
        self.detail_n += s.detail_n;
        for (t, u) in self.texture.iter_mut().zip(s.texture) {
            t.n += u.n;
            t.source += u.source;
            t.render += u.render;
            t.error += u.error;
        }
    }
}

struct Sample {
    original: Option<[f32; 3]>,
    rendered: Option<[f32; 3]>,
    owner: Option<usize>,
}
impl Sample {
    fn compare(&self, i: usize, neighbours: [Option<&Self>; 4], stats: &mut Stats) -> [u8; 3] {
        let mut contrast = 0f64;
        if let Some(a) = self.original {
            for (j, other) in neighbours.into_iter().enumerate() {
                let Some(b) = other else { continue };
                let Some(near) = b.original else { continue };
                let d = difference(a, near);
                if j < 2 {
                    stats.detail += d;
                    stats.detail_n += 1;
                }
                if let (Some(c), Some(e)) = (self.rendered, b.rendered) {
                    let f = difference(c, e);
                    stats.texture[j / 2].add(d, f);
                    contrast = contrast.max((d - f).abs());
                }
            }
        }
        let (strength, colour) = match (self.original, self.rendered) {
            (None, None) => return [17, 20, 27],
            (Some(_), None) => {
                stats.missing += 1;
                (0., [0, 220, 245])
            }
            (None, Some(_)) => {
                stats.extra += 1;
                (0., [255, 139, 15])
            }
            (Some(a), Some(b)) => {
                let d = difference(a, b);
                stats.shared += 1;
                stats.colour += d;
                for (sum, v) in stats
                    .lab_sum
                    .iter_mut()
                    .flatten()
                    .zip([a, b].into_iter().flatten())
                {
                    *sum += f64::from(v);
                }
                (
                    d.max(contrast),
                    [(contrast * 4.) as u8, (d * 2.) as u8, (contrast * 3.) as u8],
                )
            }
        };
        if stats.count() == 1 || strength > stats.peak {
            stats.peak = strength;
            stats.peak_at = i;
        }
        colour
    }
}

pub fn compare(
    project: &Project,
    path: &Path,
    req: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    control.check()?;
    let ws = views::load(path)?;
    let v = ws.view(&req.view)?;
    if v.role != Role::Fit {
        return Err(Error::precondition("only construction views").with_target(&req.view));
    }
    let mask = v
        .silhouette
        .as_ref()
        .ok_or_else(|| Error::precondition("approve the view outline").with_target(&req.view))?;
    let [l, t, r, b] = v.window_px;
    let [x0, y0, x1, y1] = req.region_px.unwrap_or(v.window_px);
    if x0 < l || y0 < t || x1 > r || y1 > b || x0 >= x1 || y0 >= y1 {
        return Err(
            Error::range("expected a nonempty source rectangle inside the view")
                .with_target("region_px"),
        );
    }
    if !(8..=128).contains(&req.tile_px) {
        return Err(Error::range("expected 8 to 128").with_target("tile_px"));
    }
    if !(1..=12).contains(&req.limit) {
        return Err(Error::range("expected 1 to 12").with_target("limit"));
    }
    let cam = &req.camera;
    if (cam.width, cam.height) != (v.width(), v.height())
        || !matches!(
            cam.mode,
            render::Mode::Beauty | render::Mode::Shaded | render::Mode::Clay
        )
    {
        return Err(
            Error::precondition("use the full window and a colour render").with_target("camera"),
        );
    }
    let pose = View::fixed(cam).map_err(|e| e.with_target("camera"))?;
    let srcs = views::sources_for(path, &ws, std::slice::from_ref(&req.view), control)?;
    let src = &srcs[&v.source];
    let scene = project.scene()?;
    let selected = req
        .part
        .as_ref()
        .map(|id| {
            scene
                .parts
                .iter()
                .position(|p| p.id == *id)
                .ok_or_else(|| Error::not_found("mesh", id))
        })
        .transpose()?;
    let part = selected
        .map(|i| geometry::measure(&scene.parts[i], &pose, [l, t], control))
        .transpose()?;
    let (w, h) = (cam.width as usize, cam.height as usize);
    let loops = mask.outer.iter().chain(&mask.holes).collect::<Vec<_>>();
    let inside = field::fill(&loops, [l as f64, t as f64], 1., w, h);
    control.step("render detail", 0, Some(3))?;
    let frame = render::render(&scene, cam)?;
    let source =
        |x: usize, y: usize| src.rgba[(y + t as usize) * src.width as usize + x + l as usize];
    let rendered = |i: usize| -> [u8; 4] { frame.rgba[i * 4..i * 4 + 4].try_into().unwrap() };
    control.step("sample appearance", 1, Some(3))?;
    let mut samples = Vec::with_capacity(w * h);
    for (i, owner) in frame.owners().enumerate() {
        if i % w == 0 {
            control.check()?;
        }
        let rgb = source(i % w, i / w);
        let included = selected.is_none() || selected == owner;
        samples.push(Sample {
            original: (included && inside[i] && rgb[3] > 0).then(|| lab(rgb)),
            rendered: owner.filter(|_| included).map(|_| lab(rendered(i))),
            owner,
        });
    }
    control.step("scan detail", 2, Some(3))?;
    let tile = req.tile_px as usize;
    let (left, top, right, bottom) = (
        (x0 - l) as usize,
        (y0 - t) as usize,
        (x1 - l) as usize,
        (y1 - t) as usize,
    );
    let cols = (right - left).div_ceil(tile);
    let mut grid = vec![Stats::default(); cols * (bottom - top).div_ceil(tile)];
    let mut diff = vec![[0u8; 3]; w * h];
    for y in top..bottom {
        control.check()?;
        for x in left..right {
            let i = y * w + x;
            let neighbours = [(1, 0), (0, 1), (4, 0), (0, 4)].map(|(dx, dy)| {
                (x + dx < right && y + dy < bottom).then(|| &samples[i + dy * w + dx])
            });
            let cell = &mut grid[(y - top) / tile * cols + (x - left) / tile];
            diff[i] = samples[i].compare(i, neighbours, cell);
        }
    }
    let mut total = Stats::default();
    let mut order = Vec::new();
    for (i, s) in grid.iter().enumerate() {
        if s.count() > 0 {
            total.merge(s);
            order.push((i, s.score(&req.rank)));
        }
    }
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut rows = Vec::new();
    let mut sheet = [20u8, 20, 20, 255].repeat(3 * tile * tile * req.limit);
    for (row, &(index, score)) in order.iter().skip(req.offset).take(req.limit).enumerate() {
        let s = &grid[index];
        let (x, y) = (left + index % cols * tile, top + index / cols * tile);
        let (end_x, end_y) = ((x + tile).min(right), (y + tile).min(bottom));
        let mut owners = std::collections::BTreeMap::new();
        for j in y..end_y {
            for k in x..end_x {
                let i = j * w + k;
                if let Some(o) = samples[i].owner.filter(|_| samples[i].rendered.is_some()) {
                    *owners.entry(o).or_insert(0usize) += 1;
                }
                let [a, b, c] = diff[i];
                for (col, pixel) in [source(k, j), rendered(i), [a, b, c, 255]]
                    .into_iter()
                    .enumerate()
                {
                    let ptr = 4 * ((row * tile + j - y) * 3 * tile + col * tile + k - x);
                    sheet[ptr..ptr + 4].copy_from_slice(&pixel);
                }
            }
        }
        let owner = owners
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(o, n)| json!({"part":scene.parts[o].id,"pixels":n}));
        let (px, py) = ((s.peak_at % w) as u32, (s.peak_at / w) as u32);
        let hit=frame.surface(px,py)?.map(|p|json!({"part":p.id,"world_m":p.point.to_array(),"normal":p.normal.to_array(),"depth_m":p.depth}));
        rows.push(json!({"bounds_px":[x as u32+l,y as u32+t,end_x as u32+l,end_y as u32+t],
            "score":score,"stats":s.data(),"dominant":owner,"probe_px":[px+l,py+t],"model_surface":hit}));
    }
    let end = req.offset.saturating_add(rows.len());
    let height = tile * rows.len().max(1);
    sheet.truncate(height * 3 * tile * 4);
    let data = json!({"view":v.id,"source":v.source,"workspace_sha256":digest(&ws)?,"source_sha256":ws.source(&v.source)?.sha256,
        "document_sha256":digest(project.document())?,"revision":project.revision(),"camera":cam,
        "rank":req.rank,"offset":req.offset,"region_px":[x0,y0,x1,y1],"model_part":part,"tile_px":tile,"tiles":order.len(),
        "next_offset":(end<order.len()).then_some(end),"summary":total.data(),"rows":rows,
        "note":"Source pixels. Left reference, centre model, right magenta contrast error, green colour error, cyan missing, orange extra. Surface probes and metric values belong to the model only. Appearance includes lighting."});
    control.step("detail report", 3, Some(3))?;
    Ok((
        data,
        views::encode(&sheet, (tile * 3) as u32, height as u32)?,
    ))
}
