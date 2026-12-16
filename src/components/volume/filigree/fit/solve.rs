use super::*;
use std::collections::{BTreeMap, BinaryHeap};

pub(super) struct Constraints {
    pub shift: Vec<f32>,
    edges: Vec<BTreeMap<usize, f32>>,
}
impl Constraints {
    pub fn new(count: usize) -> Self {
        Self {
            shift: vec![0.; count],
            edges: vec![BTreeMap::new(); count],
        }
    }
    // x[to] >= x[from] - slack. Zero slack locks the original depth order.
    pub fn link(&mut self, from: usize, to: usize, slack: f32) {
        let e = self.edges[from].entry(to).or_insert(f32::INFINITY);
        *e = e.min(slack);
    }
    pub fn follow(&mut self, pieces: &[Piece], cam: Camera, slope: f32) {
        for q in pieces {
            let centers: Vec<_> = q
                .mesh
                .p
                .as_chunks::<SIDES>()
                .0
                .iter()
                .map(|p| p.iter().sum::<Vec3>() / SIDES as f32)
                .collect();
            for i in 0..q.count - usize::from(!q.closed) {
                let j = (i + 1) % q.count;
                let step = cam.project(centers[i]).distance(cam.project(centers[j]));
                let slack = slope * step.min(3.);
                self.link(q.start + i, q.start + j, slack);
                self.link(q.start + j, q.start + i, slack);
            }
        }
    }
    // Nonnegative finite shifts have the same ordering as their bit patterns.
    // Propagate the tightest bound first; all edge costs are nonnegative.
    pub fn propagate(&mut self) {
        let mut queue: BinaryHeap<_> = self
            .shift
            .iter()
            .enumerate()
            .map(|(i, x)| (x.to_bits(), i))
            .collect();
        while let Some((bits, i)) = queue.pop() {
            let x = f32::from_bits(bits);
            if x < self.shift[i] {
                continue;
            }
            for (&j, &cost) in &self.edges[i] {
                let y = x - cost;
                if y > self.shift[j] {
                    self.shift[j] = y;
                    queue.push((y.to_bits(), j));
                }
            }
        }
    }
    pub fn smooth(&mut self, pieces: &[Piece]) {
        self.propagate();
        for _ in 0..6 {
            let prev = self.shift.clone();
            for q in pieces {
                for i in 0..q.count {
                    let j = q.start + i;
                    let at = |k| prev[q.start + wire::neighbor(i, k, q.count, q.closed)];
                    self.shift[j] = prev[j].max((at(-1) + 2. * prev[j] + at(1)) * 0.25);
                }
            }
            self.propagate();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossover_constraints_propagate_in_a_loop() {
        let mut graph = Constraints::new(5);
        graph.shift[0] = 4.;
        graph.link(0, 1, 1.);
        graph.link(1, 2, 0.);
        graph.link(2, 3, 1.);
        graph.link(3, 0, 1.);
        graph.link(0, 3, 5.);
        graph.propagate();
        assert_eq!(graph.shift, [4., 3., 3., 2., 0.]);
    }
}
