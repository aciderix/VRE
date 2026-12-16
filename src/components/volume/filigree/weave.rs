//! Route an open strand around the previously authored ones.
//! A one-dimensional dynamic program trades depth displacement against
//! smoothness and estimated overlap. Screen coordinates stay fixed.
use super::*;

const ZERO: usize = 24;
const COUNT: usize = 2 * ZERO + 1;
fn offset(j: usize) -> f32 {
    (j as f32 - ZERO as f32) * 0.5
}

#[derive(Default)]
pub(super) struct Weave {
    fixed: Vec<(Vec3, f32)>,
}
impl Weave {
    pub fn remember(&mut self, axis: &[Vec3], radii: &[f32]) {
        self.fixed
            .extend(axis.iter().copied().zip(radii.iter().copied()));
    }
    pub fn route(
        &self,
        cam: Camera,
        axis: &[Vec3],
        radii: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<f32>> {
        let mut cost = [0f32; COUNT];
        let mut trace = vec![];
        for (i, &p) in axis.iter().enumerate() {
            if i % 64 == 0 {
                checkpoint(cancel)?;
            }
            let mut penalty = [0f32; COUNT];
            for &(q, r) in &self.fixed {
                let d = (p - q) * cam.scale;
                let need = r + radii[i] + 0.85;
                if d.length_squared() > (need + 12.).powi(2) {
                    continue;
                }
                let z = d.dot(cam.eye);
                let plane = (d - cam.eye * z).length_squared();
                if plane >= need * need {
                    continue;
                }
                let dz = (need * need - plane).sqrt();
                for (j, p) in penalty.iter_mut().enumerate() {
                    let overlap = (dz - (z + offset(j)).abs()).max(0.);
                    *p = p.max(overlap);
                }
            }
            let prev = cost;
            let mut best = [0u8; COUNT];
            for j in 0..COUNT {
                let mut score = f32::INFINITY;
                for (k, prior) in prev
                    .iter()
                    .enumerate()
                    .take(j + 3)
                    .skip(j.saturating_sub(2))
                {
                    let candidate = prior + 36. * (offset(k) - offset(j)).powi(2);
                    if candidate < score {
                        score = candidate;
                        best[j] = k as u8;
                    }
                }
                cost[j] = score + offset(j).abs() + offset(j).powi(2) + 4000. * penalty[j].powi(2);
            }
            trace.push(best);
        }
        let mut j = (0..COUNT)
            .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
            .unwrap();
        let mut shifts = vec![0.; axis.len()];
        for i in (0..axis.len()).rev() {
            shifts[i] = offset(j);
            j = trace[i][j] as usize;
        }
        for _ in 0..5 {
            let prev = shifts.clone();
            for (i, v) in shifts.iter_mut().enumerate() {
                *v = (prev[i.saturating_sub(1)] + 2. * prev[i] + prev[(i + 1).min(prev.len() - 1)])
                    * 0.25;
            }
        }
        Ok(shifts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_a_crossing_without_moving_the_ends() {
        let mut state = Weave::default();
        let cam = Camera::new(128, 128, 0., &Settings::default());
        let strand = |v: Vec3| {
            (-32..=32)
                .map(|i| v * (i as f32 / cam.scale))
                .collect::<Vec<_>>()
        };
        let w = strand(cam.right);
        let r = [2.; 65];
        let cancel = AtomicBool::new(false);
        assert_eq!(state.route(cam, &w, &r, &cancel).unwrap(), vec![0.; 65]);
        state.remember(&strand(cam.up), &r);
        let s = state.route(cam, &w, &r, &cancel).unwrap();
        assert_eq!((s[0], s[64]), (0., 0.));
        assert!(s[32].abs() > 4.);
        assert!(s.iter().all(|x| x.abs() <= 12.));
        assert!(state.route(cam, &w, &r, &AtomicBool::new(true)).is_err());
    }
}
