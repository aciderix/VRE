//! Pair explicit radial measurement windows across two measured faces.
//! Never pick the closest match when multiple features fall in a window.
use crate::{
    face,
    likeness::digest,
    render::{self, Camera, Mode},
    views,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};
use vre_core::{
    Control, Error, Project, Result,
    views::{Role, Silhouette},
};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FaceComparison {
    pub reference: face::Request,
    pub render: face::Request,
    pub camera: Camera,
    #[schemars(length(min = 1, max = 8))]
    pub links: Vec<Link>,
}
#[derive(Deserialize, Serialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Ring,
    Repeat,
    Spots,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub id: String,
    pub kind: Kind,
    pub centres: [usize; 2],
    pub reference_r0: [f64; 2],
    pub render_r0: [f64; 2],
}

impl Kind {
    pub(super) fn select<'a>(
        &self,
        data: &'a Value,
        index: usize,
        [lo, hi]: [f64; 2],
    ) -> Vec<&'a Value> {
        let name = if index == 0 {
            "face".to_owned()
        } else {
            format!("centre {index}")
        };
        let key = match self {
            Kind::Ring => "rings",
            Kind::Repeat => "repeats",
            Kind::Spots => "spots",
        };
        data[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| {
                if row["around"] != name {
                    return false;
                }
                match self {
                    Kind::Repeat => {
                        row["from_r0"].as_f64().is_some_and(|x| x < hi)
                            && row["to_r0"].as_f64().is_some_and(|x| x > lo)
                    }
                    Kind::Spots | Kind::Ring => {
                        row["radius_r0"].as_f64().is_some_and(|r| lo <= r && r < hi)
                            && (!matches!(self, Kind::Spots) || row["includes_the_spot"] == true)
                    }
                }
            })
            .collect()
    }
}

impl Link {
    fn check(&self, q: &FaceComparison) -> Result<()> {
        if self.id.trim().is_empty()
            || self.id.len() > 64
            || self.centres[0] > q.reference.centres_px.len()
            || self.centres[1] > q.render.centres_px.len()
            || [self.reference_r0, self.render_r0]
                .iter()
                .any(|&[a, b]| !(0. <= a && a < b && b <= 2.))
        {
            return Err(
                Error::range("check link ID, centre indices and intervals within 0..2 R0")
                    .with_target("links"),
            );
        }
        if matches!(self.kind, Kind::Spots)
            && (q.reference.spot_px.is_none() || q.render.spot_px.is_none())
        {
            return Err(Error::precondition("spots require both spot seeds").with_target(&self.id));
        }
        Ok(())
    }

    fn comparison(&self, a: &Value, b: &Value, origin: [u32; 2]) -> Value {
        let left = self.kind.select(a, self.centres[0], self.reference_r0);
        let right = self.kind.select(b, self.centres[1], self.render_r0);
        let status = match (left.len(), right.len()) {
            (1, 1) => "paired",
            (0, 0) => "undetected",
            (1, 0) => "reference_only",
            (0, 1) => "render_only",
            _ => "ambiguous",
        };
        let single = |rows: &[&Value]| {
            if let [v] = rows {
                (*v).clone()
            } else {
                Value::Null
            }
        };
        let (source, rendered) = (single(&left), single(&right));
        let delta = |k: &str| -> Option<f64> { Some(rendered[k].as_f64()? - source[k].as_f64()?) };
        let phase = delta("phase_deg").and_then(|d| {
            if source["order"] != rendered["order"] {
                return None;
            }
            let step = 360. / source["order"].as_f64()?;
            Some((d + step / 2.).rem_euclid(step) - step / 2.)
        });
        // Source observations use absolute sheet coordinates, while the
        // render starts at (0,0). Never mix these frames in a residual.
        let centre = |data: &Value, i: usize| -> Option<[f64; 2]> {
            let point = if i == 0 {
                &data["plane"]["centre_px"]
            } else {
                &data["centres"][i - 1]["refined_px"]
            };
            Some([point[0].as_f64()?, point[1].as_f64()?])
        };
        let shift = if status == "paired" {
            centre(a, self.centres[0])
                .zip(centre(b, self.centres[1]))
                .map(|(x, y)| {
                    [
                        y[0] + f64::from(origin[0]) - x[0],
                        y[1] + f64::from(origin[1]) - x[1],
                    ]
                })
        } else {
            None
        };
        let reversed = status == "paired" && source["brighter"] != rendered["brighter"];
        json!({"link":self,"status":status,"candidates":[left.len(),right.len()],
            "source":source,"render":rendered,"polarity_reversed":reversed,"delta":{"centre_px":shift,"radius_r0":delta("radius_r0"),"order":delta("order"),
            "phase_deg":phase,"seen":delta("seen")}})
    }
}

pub fn compare(
    project: &Project,
    path: &Path,
    q: &FaceComparison,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    control.check()?;
    let ws = views::load(path)?;
    let v = ws.view(&q.reference.view)?;
    if v.role != Role::Fit || v.silhouette.is_none() || q.render.view != v.id {
        return Err(Error::precondition(
            "both measurements must name the same fit view with an approved mask",
        )
        .with_target(&v.id));
    }
    let camera = &q.camera;
    render::View::fixed(camera).map_err(|e| e.with_target("camera"))?;
    if (camera.width, camera.height) != (v.width(), v.height())
        || camera.fov_y_deg.is_some()
        || !matches!(camera.mode, Mode::Beauty | Mode::Shaded | Mode::Clay)
        || q.render.max_px != q.reference.max_px
    {
        return Err(Error::precondition(
            "use a full-size parallel colour camera and equal panel heights",
        )
        .with_target("camera"));
    }
    let mut ids = BTreeSet::new();
    if !(1..=8).contains(&q.links.len()) || q.links.iter().any(|l| !ids.insert(&l.id)) {
        return Err(Error::invalid("expected 1 to 8 distinct links").with_target("links"));
    }
    for link in &q.links {
        link.check(q)?;
    }
    let sources = views::sources_for(path, &ws, std::slice::from_ref(&v.id), control)?;
    let (a, img) = face::report(&sources[&v.source], v, &q.reference, control)?;
    control.check()?;
    let frame = render::render(&project.scene()?, camera)?;
    let raster = views::Raster {
        width: frame.width,
        height: frame.height,
        rgba: frame.rgba.as_chunks::<4>().0.to_vec(),
    };
    let mut local = v.clone();
    local.window_px = [0, 0, frame.width, frame.height];
    control.check()?;
    let (_, _, outer, holes) = crate::vision::report(
        &raster,
        local.window_px,
        &crate::vision::Settings {
            step: Some(4),
            ..Default::default()
        },
    )?;
    local.silhouette = Some(Silhouette { outer, holes });
    let (b, png) = face::report(&raster, &local, &q.render, control)?;
    let top = views::decode(&img)?;
    let bottom = views::decode(&png)?;
    let rows: Vec<_> = q
        .links
        .iter()
        .map(|link| link.comparison(&a, &b, [v.window_px[0], v.window_px[1]]))
        .collect();
    let uncertain = |data: &Value| {
        data["plane"]["tilt_spread_deg"]
            .as_f64()
            .is_none_or(|x| x > 3.)
    };
    let data = json!({"view":v.id,"source":v.source,"window_px":v.window_px,
        "plane_needs_review":{"source":uncertain(&a),"render":uncertain(&b)},"source_sha256":ws.source(&v.source)?.sha256,"workspace_sha256":digest(&ws)?,
        "document_sha256":digest(project.document())?,"revision":project.revision(),"camera":camera,
        "source_plane":a["plane"],"render_plane":b["plane"],"source_centres":a["centres"],"render_centres":b["centres"],
        "records":rows,"note":"Top source, bottom render. Deltas are render minus source. R0 and centre origins belong to each image. Periodicity does not count physical parts. Unpaired detections are inconclusive."});
    let mut pixels = top.rgba;
    pixels.extend(bottom.rgba);
    control.check()?;
    Ok((
        data,
        views::encode(pixels.as_flattened(), top.width, top.height + bottom.height)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_and_absent_rings_cannot_get_a_delta() {
        let link = Link {
            id: "rim".into(),
            kind: Kind::Ring,
            centres: [0, 0],
            reference_r0: [0.2, 0.5],
            render_r0: [0.2, 0.5],
        };
        let a = json!({"rings":[{"around":"face","radius_r0":0.3}]});
        let b =
            json!({"rings":[{"around":"face","radius_r0":0.31},{"around":"face","radius_r0":0.4}]});
        let r = link.comparison(&a, &b, [0, 0]);
        assert_eq!(r["status"], "ambiguous");
        assert!(r["delta"]["radius_r0"].is_null());
        assert_eq!(
            link.comparison(&a, &json!({}), [0, 0])["status"],
            "reference_only"
        );
        assert_eq!(link.comparison(&a, &a, [0, 0])["delta"]["radius_r0"], 0.);
        let mut left = a.clone();
        let mut right = a;
        left["plane"] = json!({"centre_px":[150.,250.]});
        right["plane"] = json!({"centre_px":[48.,52.]});
        left["rings"][0]["brighter"] = "inside".into();
        right["rings"][0]["brighter"] = "outside".into();
        let r = link.comparison(&left, &right, [100, 200]);
        assert_eq!(r["delta"]["centre_px"], json!([-2., 2.]));
        assert_eq!(r["polarity_reversed"], true);
    }
}
