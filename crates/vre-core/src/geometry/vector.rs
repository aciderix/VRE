//! Single-subpath SVG path data, kept as authored text in VCL. Work in
//! metres in the drawing frame, then reflect Y once before solid construction.
use super::{MAX_COORDINATE, positive};
use glam::DVec2;

#[cfg(test)]
#[path = "vector_tests.rs"]
mod tests;

const MAX_BYTES: usize = 32768;
const MAX_DEPTH: usize = 20;

struct Cursor<'a> {
    text: &'a str,
    pos: usize,
    comma: bool,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn parameter(&mut self) {
        self.skip_spaces();
        if self.comma && self.peek() == Some(b',') {
            self.pos += 1;
            self.skip_spaces();
        }
        self.comma = true;
    }

    fn flag(&mut self) -> Result<bool, String> {
        self.parameter();
        let value = match self.peek() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(format!("expected SVG arc flag 0 or 1 at byte {}", self.pos)),
        };
        self.pos += 1;
        Ok(value)
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        self.pos - start
    }

    // Signs and decimal points can start a new number without an explicit
    // separator. An exponent sign belongs to the current number.
    fn number(&mut self) -> Result<f64, String> {
        self.parameter();
        let start = self.pos;
        let error = || format!("expected finite SVG number at byte {start}");
        if matches!(self.peek(), Some(b'-' | b'+')) {
            self.pos += 1;
        }
        let mut digits = self.digits();
        if self.peek() == Some(b'.') {
            self.pos += 1;
            digits += self.digits();
        }
        if digits == 0 {
            return Err(error());
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.pos += 1;
            }
            if self.digits() == 0 {
                return Err(error());
            }
        }
        if self.pos - start > 64 {
            return Err(error());
        }
        self.text[start..self.pos]
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(error)
    }
}

fn checked(p: DVec2) -> Result<DVec2, String> {
    if !p.is_finite() || p.abs().max_element() > f64::from(MAX_COORDINATE) {
        Err("SVG control or coordinate outside ±10000 m".into())
    } else {
        Ok(p)
    }
}

struct Drawing {
    points: Vec<[f32; 2]>,
    max: usize,
    samples: usize,
    tolerance: f64,
}

impl Drawing {
    fn push(&mut self, p: DVec2) -> Result<(), String> {
        let p = checked(p)?;
        let xy = [p.x as f32, -p.y as f32];
        // Count work even for samples that collapse to the same f32 position.
        // Permit one extra sample for an explicit return to the start.
        if self.samples > self.max {
            return Err(self.over_budget());
        }
        self.samples += 1;
        if self.points.last() != Some(&xy) {
            self.points.push(xy);
        }
        Ok(())
    }

    fn over_budget(&self) -> String {
        format!(
            "SVG path exceeds {} samples, increase tolerance or split the part",
            self.max
        )
    }

    // The entire Bézier lies inside the convex hull of its controls. Bound
    // both controls against the finite chord, including collinear overshoots.
    fn cubic(&mut self, [a, b, c, d]: [DVec2; 4], depth: usize) -> Result<(), String> {
        let chord = d - a;
        let near = |p: DVec2| {
            let t = if chord == DVec2::ZERO {
                0.
            } else {
                ((p - a).dot(chord) / chord.length_squared()).clamp(0., 1.)
            };
            p.distance_squared(a + t * chord) <= self.tolerance.powi(2)
        };
        if near(b) && near(c) {
            return self.push(d);
        }
        if depth == MAX_DEPTH {
            return Err("SVG curve subdivision limit exceeded, increase tolerance".into());
        }
        let ab = (a + b) * 0.5;
        let bc = (b + c) * 0.5;
        let cd = (c + d) * 0.5;
        let left = (ab + bc) * 0.5;
        let right = (bc + cd) * 0.5;
        let mid = (left + right) * 0.5;
        self.cubic([a, ab, left, mid], depth + 1)?;
        self.cubic([mid, right, cd, d], depth + 1)
    }

    fn arc(
        &mut self,
        from: DVec2,
        to: DVec2,
        mut radii: DVec2,
        rotation: f64,
        large: bool,
        sweep: bool,
    ) -> Result<(), String> {
        if radii.min_element() < 0. {
            return Err("SVG arc radii must be nonnegative".into());
        }
        if from == to || radii.min_element() == 0. {
            return self.push(to);
        }
        // Convert endpoint notation into a unit circle in the ellipse frame.
        // Radii smaller than the half chord grow together to reach both ends.
        let axis = DVec2::from_angle((rotation % 360.).to_radians());
        let mid = (from + to) * 0.5;
        let mut delta = DVec2::new(axis.x, -axis.y).rotate((from - to) * 0.5) / radii;
        let correction = delta.length().max(1.);
        radii = checked(radii * correction)?;
        delta /= correction;
        let normal = delta
            .perp()
            .try_normalize()
            .ok_or("invalid SVG arc chord")?;
        // perp() is counterclockwise, the SVG endpoint formula uses (dy, -dx).
        let sign = if large == sweep { 1. } else { -1. };
        let center = normal * (sign * (1. - delta.length_squared()).max(0.).sqrt());
        let start = delta - center;
        let end = -delta - center;
        let mut angle = start.perp_dot(end).atan2(start.dot(end));
        if sweep && angle < 0. {
            angle += std::f64::consts::TAU;
        }
        if !sweep && angle > 0. {
            angle -= std::f64::consts::TAU;
        }
        // Circular chord error <= R * step² / 8. The major radius bounds
        // stretching when mapping that chord back onto the ellipse.
        let step = (8. * self.tolerance / radii.max_element())
            .sqrt()
            .min(std::f64::consts::FRAC_PI_2);
        let count = (angle.abs() / step).ceil().max(1.) as usize;
        if count > self.max + 1 - self.samples {
            return Err(self.over_budget());
        }
        for i in 1..count {
            let direction = DVec2::from_angle(angle * (i as f64 / count as f64)).rotate(start);
            self.push(mid + axis.rotate((center + direction) * radii))?;
        }
        self.push(to)
    }
}

pub(super) struct Path {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
}

impl Path {
    /// A path editor may add anchors along a straight edge. Remove only
    /// redundant points, never a reversal or an intentional narrow corner.
    pub fn outline(self) -> Result<Vec<[f32; 2]>, String> {
        if !self.closed {
            return Err("vector_relief requires a closed SVG path ending in Z".into());
        }
        let p = self.points;
        let n = p.len();
        let at = |i: usize| DVec2::from_array(p[i % n].map(f64::from));
        Ok((0..n)
            .filter(|&i| {
                let a = at(i) - at(i + n - 1);
                let b = at(i + 1) - at(i);
                a.perp_dot(b) != 0. || a.dot(b) <= 0.
            })
            .map(|i| p[i])
            .collect())
    }
}

pub(super) fn flatten(d: &str, scale: f32, tolerance: f32, max: usize) -> Result<Path, String> {
    positive(scale, "scale")?;
    positive(tolerance, "tolerance")?;
    if d.len() > MAX_BYTES || !d.is_ascii() {
        return Err("SVG path must be ASCII and at most 32768 bytes".into());
    }
    let scale = f64::from(scale);
    let mut cursor = Cursor {
        text: d,
        pos: 0,
        comma: false,
    };
    let mut path = Drawing {
        points: Vec::new(),
        max,
        samples: 0,
        tolerance: f64::from(tolerance),
    };
    let mut command = b' ';
    let mut current = DVec2::ZERO;
    let (mut cubic, mut quadratic) = (None, None);
    let mut closed = false;
    loop {
        cursor.skip_spaces();
        let Some(next) = cursor.peek() else {
            break;
        };
        if closed {
            return Err("SVG path requires one subpath, Z must be last".into());
        }
        if next.is_ascii_alphabetic() {
            cursor.pos += 1;
            command = next;
            cursor.comma = false;
        }
        let op = command.to_ascii_uppercase();
        if path.points.is_empty() != (op == b'M') {
            return Err("SVG path requires one initial M or m and a single subpath".into());
        }
        let relative = command.is_ascii_lowercase();
        let base = if relative { current } else { DVec2::ZERO };
        let point = |reader: &mut Cursor| {
            checked(base + DVec2::new(reader.number()?, reader.number()?) * scale)
        };
        let prev_c = cubic.take();
        let prev_q = quadratic.take();
        match op {
            b'M' | b'L' | b'H' | b'V' => {
                current = match op {
                    b'H' => DVec2::new(base.x + cursor.number()? * scale, current.y),
                    b'V' => DVec2::new(current.x, base.y + cursor.number()? * scale),
                    _ => point(&mut cursor)?,
                };
                path.push(current)?;
                if op == b'M' {
                    command = if relative { b'l' } else { b'L' };
                }
            }
            b'C' | b'S' => {
                let b = if op == b'C' {
                    point(&mut cursor)?
                } else {
                    checked(2. * current - prev_c.unwrap_or(current))?
                };
                let c = point(&mut cursor)?;
                let end = point(&mut cursor)?;
                path.cubic([current, b, c, end], 0)?;
                cubic = Some(c);
                current = end;
            }
            b'Q' | b'T' => {
                let q = if op == b'Q' {
                    point(&mut cursor)?
                } else {
                    checked(2. * current - prev_q.unwrap_or(current))?
                };
                let end = point(&mut cursor)?;
                path.cubic(
                    [current, current.lerp(q, 2. / 3.), end.lerp(q, 2. / 3.), end],
                    0,
                )?;
                quadratic = Some(q);
                current = end;
            }
            b'A' => {
                let radii = checked(DVec2::new(cursor.number()?, cursor.number()?) * scale)?;
                let angle = cursor.number()?;
                let large = cursor.flag()?;
                let sweep = cursor.flag()?;
                let end = point(&mut cursor)?;
                path.arc(current, end, radii, angle, large, sweep)?;
                current = end;
            }
            b'Z' => {
                closed = true;
            }
            _ => {
                return Err(format!(
                    "unsupported SVG path command at byte {}",
                    cursor.pos
                ));
            }
        }
    }
    let mut points = path.points;
    if closed && points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() > max {
        return Err(format!("SVG path exceeds {max} samples"));
    }
    if points.len() < if closed { 3 } else { 2 } {
        return Err("SVG path has too few distinct points, check dimensions and tolerance".into());
    }
    Ok(Path { points, closed })
}
