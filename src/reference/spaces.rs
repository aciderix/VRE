//! Image-space evidence for openings and foreground discrepancies. Each
//! background component touching any frame edge belongs to the exterior.
use serde_json::{Value, json};
use std::cmp::Reverse;

const MAX_REGIONS: usize = 8;
const MAX_PARTS: usize = 4;

fn neighbors(i: usize, width: usize, len: usize) -> impl Iterator<Item = usize> {
    [
        (!i.is_multiple_of(width)).then(|| i - 1),
        (!(i + 1).is_multiple_of(width)).then_some(i + 1),
        (i >= width).then(|| i - width),
        (i + width < len).then_some(i + width),
    ]
    .into_iter()
    .flatten()
}

// Claim a pixel when enqueued. The queue is reused across components, including
// a checkerboard of isolated one-pixel observations.
fn flood(mask: &mut [bool], width: usize, start: usize, queue: &mut Vec<usize>) {
    queue.clear();
    queue.push(start);
    mask[start] = false;
    let mut cursor = 0;
    while cursor < queue.len() {
        for next in neighbors(queue[cursor], width, mask.len()) {
            if mask[next] {
                mask[next] = false;
                queue.push(next);
            }
        }
        cursor += 1;
    }
}

fn holes(foreground: &[bool], width: usize) -> Vec<bool> {
    let mut enclosed: Vec<_> = foreground.iter().map(|&f| !f).collect();
    let mut queue = Vec::new();
    let last = foreground.len() - width;
    for i in (0..width).chain(last..foreground.len()).chain(
        (0..foreground.len())
            .step_by(width)
            .flat_map(|i| [i, i + width - 1]),
    ) {
        if enclosed[i] {
            flood(&mut enclosed, width, i, &mut queue);
        }
    }
    enclosed
}

struct Frame<'a> {
    width: usize,
    owner: &'a [Option<usize>],
    ids: &'a [&'a str],
    min_area: usize,
}

/// Return consecutive half-open runs, ordered left to right.
fn runs(row: &[bool]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut x = 0;
    std::iter::from_fn(move || {
        x += row[x..].iter().position(|&occupied| occupied)?;
        let start = x;
        x += row[x..].iter().take_while(|&&occupied| occupied).count();
        Some((start, x))
    })
}

#[derive(serde::Serialize)]
pub(super) struct Section {
    pub y_px: usize,
    expected_x_px: [usize; 2],
    overlapping_runs: usize,
    actual_x_px: Option<(usize, usize)>,
    pub width_delta_px: Option<i32>,
    border_parts: Option<[Option<String>; 2]>,
}

impl Section {
    pub fn regressed(&self, before: &Self, allowance: u32) -> bool {
        match (before.width_delta_px, self.width_delta_px) {
            (Some(a), Some(b)) => b.unsigned_abs() > a.unsigned_abs() + allowance,
            (_, None) => true,
            (None, Some(_)) => false,
        }
    }
}

/// Only the rendered openings change during trials. Preserve the reference
/// probe positions, including when a candidate splits or plugs the passage.
pub(super) fn remeasure(
    width: usize,
    picture: &super::Picture,
    probes: &[Section],
) -> Vec<Section> {
    let ids: Vec<_> = picture.ids.iter().map(String::as_str).collect();
    let frame = Frame {
        width,
        owner: &picture.owner,
        ids: &ids,
        min_area: 1,
    };
    let rendered = holes(&picture.mask, width);
    probes
        .iter()
        .map(|p| frame.section(p.y_px, p.expected_x_px, &rendered))
        .collect()
}

impl Frame<'_> {
    fn section(&self, y: usize, [left, right]: [usize; 2], rendered: &[bool]) -> Section {
        let start = y * self.width;
        let mut count = 0;
        let best = runs(&rendered[start..start + self.width])
            .filter(|&(a, b)| a < right && b > left)
            .inspect(|_| count += 1)
            .max_by_key(|&(a, b)| (b.min(right) - a.max(left), Reverse(a)));
        let owner = |x: usize| self.owner[start + x].map(|i| self.ids[i].to_owned());
        Section {
            y_px: y,
            expected_x_px: [left, right],
            overlapping_runs: count,
            actual_x_px: best,
            width_delta_px: best.map(|(a, b)| (b - a) as i32 - (right - left) as i32),
            // Enclosed runs never touch either image edge.
            border_parts: best.map(|(a, b)| [owner(a - 1), owner(b)]),
        }
    }

    /// Probe the largest expected opening at three heights. Use its widest
    /// uninterrupted span on each row. A pendant can split the passage, so
    /// report the ambiguity and never bridge a blocked or exterior pixel.
    fn sections(&self, pixels: &[usize], rendered: &[bool]) -> Vec<Section> {
        let w = self.width;
        let y0 = pixels[0] / w; // First pixel discovered in row-major order.
        let height = pixels.iter().max().unwrap() / w + 1 - y0;
        let mut sections = Vec::new();
        let mut previous = None;
        for quarter in 1..=3 {
            let y = y0 + height * quarter / 4;
            if previous == Some(y) {
                continue;
            }
            previous = Some(y);
            let start = y * w;
            let mut reference = vec![false; w];
            for &i in pixels {
                if (start..start + w).contains(&i) {
                    reference[i - start] = true;
                }
            }
            // Every row of the connected component has a foreground run.
            let (left, right) = runs(&reference)
                .max_by_key(|&(a, b)| (b - a, Reverse(a)))
                .unwrap();
            sections.push(self.section(y, [left, right], rendered));
        }
        sections
    }

    fn describe(&self, pixels: &[usize], other: Option<(&[bool], &[bool])>) -> Value {
        let w = self.width;
        let (mut x0, mut y0, mut x1, mut y1) = (w, self.owner.len() / w, 0, 0);
        let mut support = vec![(0usize, 0usize); self.ids.len()];
        for &i in pixels {
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
            if let Some(part) = self.owner[i] {
                support[part].0 += 1;
            }
            for j in neighbors(i, w, self.owner.len()) {
                if let Some(part) = self.owner[j] {
                    support[part].1 += 1;
                }
            }
        }
        // Ownership within the region outranks mere adjacency. Resolve ties
        // by shared grid edges, then by stable ID rather than scene order.
        let mut ranking: Vec<_> = support
            .into_iter()
            .zip(self.ids)
            .filter(|(counts, _)| *counts != (0, 0))
            .map(|(counts, &id)| (Reverse(counts), id))
            .collect();
        ranking.sort_unstable();
        let parts: Vec<_> = ranking
            .into_iter()
            .take(MAX_PARTS)
            .map(|(_, id)| id)
            .collect();
        let mut summary =
            json!({"pixels":pixels.len(),"bounds_px":[x0,y0,x1,y1],"nearby_parts":parts});
        if let Some((foreground, openings)) = other {
            // Account for splits and merges without forcing a one-to-one
            // match between openings. Even subthreshold holes count here.
            let shared = pixels.iter().filter(|&&i| openings[i]).count();
            let solid = pixels.iter().filter(|&&i| foreground[i]).count();
            summary["overlap_px"] = json!(shared);
            summary["other_foreground_px"] = json!(solid);
            summary["other_exterior_px"] = json!(pixels.len() - solid - shared);
        }
        summary
    }

    fn regions(
        &self,
        mut mask: Vec<bool>,
        other: Option<(&[bool], &[bool])>,
        probes: Option<&mut Vec<Section>>,
    ) -> Value {
        let mut queue = Vec::new();
        let mut best: Vec<Vec<usize>> = Vec::new();
        let mut below = 0;
        let mut count = 0;
        for start in 0..mask.len() {
            if !mask[start] {
                continue;
            }
            flood(&mut mask, self.width, start, &mut queue);
            if queue.len() < self.min_area {
                below += 1;
                continue;
            }
            count += 1;
            // Keep the largest components and preserve row-major order for
            // equal areas. Their disjoint pixel lists total at most one frame.
            let place = best.partition_point(|p| p.len() >= queue.len());
            if place < MAX_REGIONS {
                if best.len() == MAX_REGIONS {
                    best.pop();
                }
                best.insert(place, queue.clone());
            }
        }
        let mut regions: Vec<_> = best.iter().map(|p| self.describe(p, other)).collect();
        if let (Some(sections), Some(pixels), Some((_, rendered))) = (probes, best.first(), other) {
            *sections = self.sections(pixels, rendered);
            regions[0]["sections"] = json!(sections);
        }
        json!({"count":count,"below_min_area":below,"truncated":count>regions.len(),"regions":regions})
    }
}

/// Caller verifies registered, equally sized masks and matching owner indices.
/// Bounds are [x0, y0, x1, y1) from the upper left. Area filtering only affects
/// which components are reported, never the masks or overlap calculations.
pub(super) fn analyze(
    width: usize,
    expected: &[bool],
    actual: &[bool],
    owner: &[Option<usize>],
    ids: &[&str],
    min_area: usize,
) -> (Value, Vec<Section>) {
    let frame = Frame {
        width,
        owner,
        ids,
        min_area,
    };
    let reference = holes(expected, width);
    let rendered = holes(actual, width);
    let difference = |a: &[bool], b: &[bool]| a.iter().zip(b).map(|(&x, &y)| x && !y).collect();
    let mut probes = Vec::new();
    let report = json!({
        "connectivity":4,
        "min_area_px":min_area,
        "expected_holes":frame.regions(reference.clone(),Some((actual,&rendered)),Some(&mut probes)),
        "actual_holes":frame.regions(rendered.clone(),Some((expected,&reference)),None),
        "missing_foreground":frame.regions(difference(expected,actual),None,None),
        "extra_foreground":frame.regions(difference(actual,expected),None,None)
    });
    (report, probes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(expected: &[&str], actual: &[&str], min_area: usize) -> Value {
        let w = expected[0].len();
        let mask = |rows: &[&str]| {
            rows.iter()
                .flat_map(|row| row.bytes().map(|b| b == b'#'))
                .collect::<Vec<_>>()
        };
        let owner = mask(actual)
            .into_iter()
            .map(|b| b.then_some(0))
            .collect::<Vec<_>>();
        analyze(
            w,
            &mask(expected),
            &mask(actual),
            &owner,
            &["frame"],
            min_area,
        )
        .0
    }

    #[test]
    fn opening_sections_measure_the_best_matching_run_and_expose_splits() {
        let expected = ["########", "##....##", "##....##", "##....##", "########"];
        let actual = ["########", "#.....##", "##.#..##", "########", "########"];
        let result = check(&expected, &actual, 1);
        let rows = &result["expected_holes"]["regions"][0]["sections"];
        assert_eq!(rows[0]["expected_x_px"], json!([2, 6]));
        assert_eq!(rows[0]["width_delta_px"], 1);
        assert_eq!(rows[1]["overlapping_runs"], 2);
        assert_eq!(rows[1]["actual_x_px"], json!([4, 6]));
        assert_eq!(rows[1]["width_delta_px"], -2);
        assert_eq!(rows[1]["border_parts"], json!(["frame", "frame"]));
        assert_eq!(rows[2]["overlapping_runs"], 0);
        assert!(rows[2]["width_delta_px"].is_null());
        let ring = ["###", "#.#", "###"];
        let split = check(&ring, &["###", "#..", "###"], 1);
        let short = &split["expected_holes"]["regions"][0]["sections"];
        assert_eq!(short.as_array().unwrap().len(), 1);
        assert!(short[0]["actual_x_px"].is_null());
    }

    #[test]
    fn distinguishes_plugged_openings_from_breaks_to_the_exterior() {
        let ring = ["#####", "#...#", "#####"];
        let plugged = check(&ring, &["#####", "#####", "#####"], 1);
        let hole = &plugged["expected_holes"]["regions"][0];
        assert_eq!(hole["bounds_px"], json!([1, 1, 4, 2]));
        assert_eq!(hole["other_foreground_px"], 3);
        assert_eq!(hole["other_exterior_px"], 0);
        assert_eq!(hole["nearby_parts"], json!(["frame"]));
        assert_eq!(plugged["extra_foreground"]["regions"][0]["pixels"], 3);
        let broken = check(&ring, &["##.##", "#...#", "#####"], 1);
        let hole = &broken["expected_holes"]["regions"][0];
        assert_eq!(hole["other_exterior_px"], 3);
        assert_eq!(hole["other_foreground_px"], 0);
        assert_eq!(broken["actual_holes"]["count"], 0);
        assert_eq!(
            broken["missing_foreground"]["regions"][0]["bounds_px"],
            json!([2, 0, 3, 1])
        );
    }

    #[test]
    fn overlap_is_symmetric_under_shift_and_includes_tiny_split_openings() {
        let shifted = check(
            &["######", "#..###", "######"],
            &["######", "##..##", "######"],
            1,
        );
        for key in ["expected_holes", "actual_holes"] {
            let hole = &shifted[key]["regions"][0];
            assert_eq!(hole["pixels"], 2);
            assert_eq!(hole["overlap_px"], 1);
            assert_eq!(hole["other_foreground_px"], 1);
        }
        let split = check(
            &["#####", "#...#", "#####"],
            &["#####", "#.#.#", "#####"],
            2,
        );
        assert_eq!(split["expected_holes"]["regions"][0]["overlap_px"], 2);
        assert_eq!(split["actual_holes"]["count"], 0);
        assert_eq!(split["actual_holes"]["below_min_area"], 2);
    }

    #[test]
    fn diagonal_contacts_do_not_join_or_leak_and_scanlines_never_wrap() {
        let mask = [".##", "#.#", "###"];
        let same = check(&mask, &mask, 1);
        assert_eq!(same["actual_holes"]["count"], 1);
        assert_eq!(same["extra_foreground"]["count"], 0);
        let edges = check(&["..#", "#.."], &["...", "..."], 1);
        assert_eq!(edges["missing_foreground"]["count"], 2);
        for empty in [&[".."][..], &[".", "."][..], &["."][..]] {
            let all = check(empty, empty, 1);
            assert_eq!(all["expected_holes"]["count"], 0);
            assert_eq!(all["missing_foreground"]["count"], 0);
        }
    }

    #[test]
    fn noisy_masks_keep_the_largest_regions_and_bound_their_descriptions() {
        let mask = ["#.#.#.#.#.#.#.#.#.#.###"];
        let empty = ["......................."];
        let result = check(&mask, &empty, 1);
        let group = &result["missing_foreground"];
        assert_eq!(group["count"], 11);
        assert_eq!(group["truncated"], true);
        assert_eq!(group["regions"].as_array().unwrap().len(), MAX_REGIONS);
        assert_eq!(group["regions"][0]["pixels"], 3);
        assert_eq!(group["regions"][1]["bounds_px"], json!([0, 0, 1, 1]));
        let result = check(&mask, &empty, 2);
        assert_eq!(result["missing_foreground"]["below_min_area"], 10);
        assert_eq!(result["missing_foreground"]["truncated"], false);
    }

    #[test]
    fn stable_ids_prioritize_foreground_owners_and_limit_adjacent_parts() {
        let ids = ["rim", "clip", "gold", "chain", "stone", "back"];
        let owner = [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)];
        let (result, _) = analyze(
            6,
            &[true, true, false, false, true, true],
            &[true; 6],
            &owner,
            &ids,
            1,
        );
        assert_eq!(
            result["extra_foreground"]["regions"][0]["nearby_parts"],
            json!(["chain", "gold", "clip", "stone"])
        );
        let (result, _) = analyze(6, &[false; 6], &[true; 6], &owner, &ids, 1);
        assert_eq!(
            result["extra_foreground"]["regions"][0]["nearby_parts"],
            json!(["chain", "clip", "gold", "stone"])
        );
    }
}
