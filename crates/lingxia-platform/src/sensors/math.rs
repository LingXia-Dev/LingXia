pub type Vector = [f64; 3];
pub type Quaternion = [f64; 4];

pub(super) fn dot<const N: usize>(a: [f64; N], b: [f64; N]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
pub(super) fn unit<const N: usize>(v: [f64; N]) -> Option<[f64; N]> {
    let n = dot(v, v).sqrt();
    (n.is_finite() && n > 1e-6).then(|| v.map(|x| x / n))
}
pub(super) fn cross([a, b, c]: Vector, [x, y, z]: Vector) -> Vector {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
/// Pitch and roll in degrees from the unit direction of gravity: positive with the top edge
/// raised and with the right edge lowered, the way the gyroscope's x and y turn.
pub(super) fn tilt([x, y, _]: Vector) -> (f64, f64) {
    let lowered = |v: f64| v.clamp(-1., 1.).asin().to_degrees();
    (lowered(0. - y), lowered(x))
}
pub(super) fn slerp<const N: usize>(a: [f64; N], mut b: [f64; N], weight: f64) -> [f64; N] {
    let mut d = dot(a, b).clamp(-1., 1.);
    if N == 4 && d < 0. {
        b = b.map(|v| -v);
        d = -d;
    }
    if d <= -0.999 {
        return b;
    }
    let theta = d.acos();
    let (left, right) = if d > 0.999 {
        (1. - weight, weight)
    } else {
        (
            ((1. - weight) * theta).sin() / theta.sin(),
            (weight * theta).sin() / theta.sin(),
        )
    };
    unit(std::array::from_fn(|i| left * a[i] + right * b[i])).unwrap_or(b)
}
pub(super) fn project([x, y, z]: Vector, turns: u8) -> Vector {
    match turns % 4 {
        1 => [y, -x, z],
        2 => [-x, -y, z],
        3 => [-y, x, z],
        _ => [x, y, z],
    }
}
pub(super) fn rotate([x, y, z, w]: Quaternion, turns: u8) -> Quaternion {
    let (s, c) = (f64::from(turns % 4) * std::f64::consts::FRAC_PI_4).sin_cos();
    [x * c + y * s, y * c - x * s, z * c + w * s, w * c - z * s]
}
// Core Motion's magnetic axes are north, west, up. Rotate the world
// frame (left multiplication) to the east, north, up used by compass_reading.
#[cfg(any(test, target_os = "ios"))]
pub(super) fn magnetic_enu([x, y, z, w]: Quaternion) -> Option<Quaternion> {
    unit([x - y, x + y, z + w, w - z])
}

/// North in the device's axes, for a rotation from them to east, north and up.
#[cfg(any(test, feature = "dev", not(feature = "fake")))]
pub(super) fn north([x, y, z, w]: Quaternion) -> Vector {
    [
        2. * (x * y + w * z),
        1. - 2. * (x * x + z * z),
        2. * (y * z - w * x),
    ]
}
#[cfg(any(test, feature = "dev"))]
pub(super) fn product([ax, ay, az, aw]: Quaternion, [bx, by, bz, bw]: Quaternion) -> Quaternion {
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}
/// The rotation to a world whose axes are these in the device's own.
#[cfg(any(test, feature = "dev"))]
pub(super) fn from_axes(e: Vector, n: Vector, u: Vector) -> Quaternion {
    let (x, y, z) = (e[0], n[1], u[2]);
    // Each row is the quaternion times one of its parts; the longest is the steadiest.
    let rows = [
        [1. + x - y - z, n[0] + e[1], u[0] + e[2], u[1] - n[2]],
        [n[0] + e[1], 1. - x + y - z, u[1] + n[2], e[2] - u[0]],
        [u[0] + e[2], u[1] + n[2], 1. - x - y + z, n[0] - e[1]],
        [u[1] - n[2], e[2] - u[0], n[0] - e[1], 1. + x + y + z],
    ];
    let longest = rows
        .into_iter()
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)));
    longest.and_then(unit).unwrap_or([0., 0., 0., 1.])
}
pub(super) fn down([x, y, z, w]: Quaternion) -> Vector {
    [
        2. * (w * y - x * z),
        -2. * (y * z + w * x),
        2. * (x * x + y * y) - 1.,
    ]
}
#[cfg(any(test, not(feature = "fake")))]
pub(super) fn gravity_direction(
    previous: Option<(f64, Vector)>,
    time: f64,
    force: Vector,
) -> Option<Vector> {
    let Some((t, g)) = previous.filter(|(t, _)| (0.0..1000.).contains(&(time - t))) else {
        return unit(force.map(|x| -x));
    };
    // Large departures from 1 g are poor evidence of tilt.
    let deviation = (dot(force, force).sqrt() / 9.80665 - 1.).abs();
    let trust = (1. - deviation / 0.25).max(0.);
    let retain = (-(time - t) * trust / 350.).exp();
    unit(std::array::from_fn(|i| {
        retain * g[i] - (1. - retain) * force[i]
    }))
}

pub(super) fn heading(old: f64, new: f64, weight: f64) -> f64 {
    (old + ((new - old + 180.).rem_euclid(360.) - 180.) * weight).rem_euclid(360.)
}

#[derive(Default)]
pub(super) struct Shake {
    window: Option<(f64, Vector, f64)>,
    last: Option<f64>,
    until: Option<f64>,
    quiet: Option<f64>,
}
impl Shake {
    pub(super) fn paused(&self) -> Self {
        Self {
            until: self.until,
            ..Self::default()
        }
    }

    pub(super) fn sample(
        &mut self,
        time: f64,
        a: Vector,
        threshold: f64,
        cooldown: f64,
    ) -> Option<f64> {
        let magnitude = dot(a, a).sqrt();
        if self.last.replace(time).is_some_and(|t| time - t > 60.) {
            self.window = None;
            self.quiet = None;
        }
        if let Some(until) = self.until {
            if magnitude < threshold / 2. {
                let start = *self.quiet.get_or_insert(time);
                if time >= until && time - start >= 100. {
                    self.until = None;
                    self.quiet = None;
                }
            } else {
                self.quiet = None;
            }
            return None;
        }
        // A hand swings hard one way and stops about half as hard the other.
        let back = threshold / 2.;
        if magnitude < back {
            return None;
        }
        if let Some((start, axis, peak)) = self.window
            && time - start <= 300.
        {
            let peak_now = peak.max(magnitude);
            if time - start >= 40. && dot(axis, a) <= -back && peak_now >= threshold {
                self.window = None;
                self.until = Some(time + cooldown);
                return Some(peak_now);
            }
            if magnitude <= peak {
                return None;
            }
        }
        self.window = Some((time, unit(a)?, magnitude));
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gravity_rejects_impulses_but_tracks_tilt_and_restarts_after_a_gap() {
        let previous = Some((0., [0., 0., -9.80665]));
        assert_eq!(
            gravity_direction(previous, 100., [12., 0., 9.81]),
            Some([0., 0., -1.])
        );
        let tilted = [9.80665, 0., 0.];
        let [x, _, z] = gravity_direction(previous, 100., tilted).unwrap();
        assert!(x < 0. && z < 0.);
        assert_eq!(
            gravity_direction(previous, 1000., tilted),
            Some([-1., 0., 0.])
        );
    }

    #[test]
    fn rotation_and_wrap() {
        assert_eq!(heading(359., 1., 0.5), 0.);
        let q = unit([1., 2., 3., 4.]).unwrap();
        for n in 0..4 {
            let a = project(down(q), n);
            let b = down(rotate(q, n));
            assert!(dot(a, b) > 0.999999);
        }
        assert_eq!(slerp([1., 0., 0.], [-1., 0., 0.], 0.5), [-1., 0., 0.]);
    }
    #[test]
    fn shake_needs_reversal_and_release() {
        let mut detector = Shake::default();
        let mut sample = |t, x| detector.sample(t, [x, 0., 0.], 12., 0.);
        assert_eq!(sample(0., 12.), None);
        assert_eq!(sample(40., -14.), Some(14.));
        assert_eq!(sample(80., 12.), None);
        for t in [100., 150., 200.] {
            assert_eq!(sample(t, 0.), None);
        }
        assert_eq!(sample(220., 14.), None);
        assert_eq!(sample(260., -12.), Some(14.));
    }

    #[test]
    fn a_flick_counts_whichever_way_it_is_strong_and_a_bump_does_not() {
        // One sample each 20 ms, at rest but for `moves`.
        let first = |moves: &[(u32, Vector)]| {
            let mut detector = Shake::default();
            (0..40).map(|step| step * 20).find_map(|t| {
                let moved = moves.iter().find(|(at, _)| *at == t);
                let a = moved.map_or([0.; 3], |(_, a)| *a);
                detector.sample(f64::from(t), a, 12., 800.)
            })
        };
        let (weak, strong) = ([-8., 0., 1.], [22., 6., -5.]);
        let peak = dot(strong, strong).sqrt();
        assert_eq!(first(&[(20, strong), (160, weak)]), Some(peak));
        assert_eq!(first(&[(20, weak), (160, strong)]), Some(peak));
        // Put down hard, carried along, and two swings too far apart.
        assert_eq!(first(&[(0, [0., 0., 16.]), (60, [1., 0., -4.])]), None);
        assert_eq!(first(&[(0, [0., 9., 0.]), (200, [0., -8., 0.])]), None);
        assert_eq!(first(&[(0, [14., 0., 0.]), (400, [-14., 0., 0.])]), None);
    }
}
