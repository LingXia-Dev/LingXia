use super::interpolate::{NextChange, Track, Transform, compose};
use vello_cpu::kurbo::Affine;

#[derive(Clone, Debug, PartialEq)]
pub enum TransformTracks {
    Scale {
        x: Track,
        y: Track,
    },
    Translate {
        x: Track,
        y: Track,
    },
    /// Fractions of the node's own border box.
    Relative {
        x: Track,
        y: Track,
    },
    /// Degrees.
    Rotate {
        angle: Track,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    opacity: Option<Track>,
    transforms: Vec<TransformTracks>,
    /// `background-position` percentages, for a gradient sweep.
    background_position: Option<[Track; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visual {
    pub opacity: Option<f64>,
    pub transforms: Vec<Transform>,
    pub background_position: Option<[f64; 2]>,
    /// Running transitions; keyframe values win where both set a property.
    pub transition: super::transition::Overrides,
}

impl Visual {
    pub fn matrix(&self, origin: [f64; 2]) -> Result<Affine, String> {
        compose(origin, &self.transforms)
    }

    /// About the center of `bounds`, resolving relative translation against it.
    pub fn matrix_in(&self, bounds: [f64; 4]) -> Result<Affine, String> {
        super::interpolate::compose_in(bounds, &self.transforms)
    }
}

/// How far an effect's keyframes can carry its node's box, bounded by their values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reach {
    /// Pixels, then fractions of the box: lowest x and y, highest x and y.
    moved: [f64; 4],
    relative: [f64; 4],
    scale: f64,
    rotates: bool,
}

impl Reach {
    /// `bounds` and every place the keyframes can put it, as one rectangle.
    pub(crate) fn extent(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let (w64, h64) = (f64::from(w), f64::from(h));
        let low = [
            self.moved[0] + self.relative[0] * w64,
            self.moved[1] + self.relative[1] * h64,
        ];
        let high = [
            self.moved[2] + self.relative[2] * w64,
            self.moved[3] + self.relative[3] * h64,
        ];
        // Scaled or turned about its centre, it reaches the circle round its scaled corners.
        let (half_w, half_h) = if self.rotates {
            let radius = w64.hypot(h64) / 2.0 * self.scale;
            (radius, radius)
        } else {
            (w64 / 2.0 * self.scale, h64 / 2.0 * self.scale)
        };
        let (cx, cy) = (f64::from(x) + w64 / 2.0, f64::from(y) + h64 / 2.0);
        let left = (cx - half_w + low[0]).min(f64::from(x));
        let top = (cy - half_h + low[1]).min(f64::from(y));
        let right = (cx + half_w + high[0]).max(f64::from(x) + w64);
        let bottom = (cy + half_h + high[1]).max(f64::from(y) + h64);
        [
            left as f32,
            top as f32,
            (right - left) as f32,
            (bottom - top) as f32,
        ]
    }
}

impl Effect {
    /// Where its transform keyframes can take a box: the bound the on-screen test widens by.
    pub(crate) fn reach(&self) -> Reach {
        let mut reach = Reach {
            scale: 1.0,
            ..Reach::default()
        };
        let add = |into: &mut [f64; 4], x: &Track, y: &Track| {
            let ((x0, x1), (y0, y1)) = (x.range(), y.range());
            into[0] += x0.min(0.0);
            into[1] += y0.min(0.0);
            into[2] += x1.max(0.0);
            into[3] += y1.max(0.0);
        };
        for transform in &self.transforms {
            match transform {
                TransformTracks::Translate { x, y } => add(&mut reach.moved, x, y),
                TransformTracks::Relative { x, y } => add(&mut reach.relative, x, y),
                TransformTracks::Scale { x, y } => {
                    let ((x0, x1), (y0, y1)) = (x.range(), y.range());
                    reach.scale *= [x0, x1, y0, y1, 1.0]
                        .into_iter()
                        .fold(0.0_f64, |most, value| most.max(value.abs()));
                }
                TransformTracks::Rotate { .. } => reach.rotates = true,
            }
        }
        reach
    }

    pub fn new(opacity: Option<Track>, transforms: Vec<TransformTracks>) -> Result<Self, String> {
        if transforms.len() > 8
            || opacity
                .as_ref()
                .is_some_and(|track| !track.values_within(0.0, 1.0))
        {
            return Err("VIEW_ANIMATION: invalid effect tracks".into());
        }
        for transform in &transforms {
            let (x, y, bound) = match transform {
                TransformTracks::Scale { x, y } => (x, y, 16.0),
                TransformTracks::Translate { x, y } => (x, y, 16384.0),
                TransformTracks::Relative { x, y } => (x, y, 10.0),
                TransformTracks::Rotate { angle } => (angle, angle, 36000.0),
            };
            if !x.values_within(-bound, bound) || !y.values_within(-bound, bound) {
                return Err("VIEW_ANIMATION: transform track outside bounds".into());
            }
        }
        Ok(Self {
            opacity,
            transforms,
            background_position: None,
        })
    }

    /// Adds a `background-position` sweep (fractions, within ±16).
    pub fn with_background_position(mut self, tracks: [Track; 2]) -> Result<Self, String> {
        if tracks.iter().any(|track| !track.values_within(-16.0, 16.0)) {
            return Err("VIEW_ANIMATION: background-position track outside bounds".into());
        }
        self.background_position = Some(tracks);
        Ok(self)
    }

    fn tracks(&self) -> impl Iterator<Item = &Track> {
        self.background_position
            .iter()
            .flatten()
            .chain(self.opacity.iter())
            .chain(
                self.transforms
                    .iter()
                    .flat_map(|transform| match transform {
                        TransformTracks::Scale { x, y }
                        | TransformTracks::Translate { x, y }
                        | TransformTracks::Relative { x, y } => vec![x, y],
                        TransformTracks::Rotate { angle } => vec![angle],
                    }),
            )
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        64 + self.tracks().map(Track::storage_bytes).sum::<usize>()
    }
    pub(crate) fn is_constant(&self) -> bool {
        self.tracks().all(Track::is_constant)
    }

    pub fn sample(&self, progress: f64) -> Result<Visual, String> {
        if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
            return Err("VIEW_ANIMATION: invalid effect progress".into());
        }
        let mut transforms = Vec::with_capacity(self.transforms.len());
        for transform in &self.transforms {
            transforms.push(match transform {
                TransformTracks::Scale { x, y } => {
                    Transform::Scale([x.sample(progress)?, y.sample(progress)?])
                }
                TransformTracks::Translate { x, y } => {
                    Transform::Translate([x.sample(progress)?, y.sample(progress)?])
                }
                TransformTracks::Relative { x, y } => {
                    Transform::Relative([x.sample(progress)?, y.sample(progress)?])
                }
                TransformTracks::Rotate { angle } => Transform::Rotate(angle.sample(progress)?),
            });
        }
        compose([0.0; 2], &transforms)?;
        Ok(Visual {
            opacity: self
                .opacity
                .as_ref()
                .map(|track| track.sample(progress).map(|value| value.clamp(0.0, 1.0)))
                .transpose()?,
            transforms,
            background_position: self
                .background_position
                .as_ref()
                .map(|[x, y]| Ok::<_, String>([x.sample(progress)?, y.sample(progress)?]))
                .transpose()?,
            transition: Default::default(),
        })
    }

    pub fn next_change(&self, progress: f64) -> Result<NextChange, String> {
        if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
            return Err("VIEW_ANIMATION: invalid effect progress".into());
        }
        let mut next = NextChange::None;
        for track in self.tracks() {
            match track.next_change(progress)? {
                NextChange::Continuous => return Ok(NextChange::Continuous),
                NextChange::At(at) => {
                    next = match next {
                        NextChange::At(previous) => NextChange::At(at.min(previous)),
                        _ => NextChange::At(at),
                    }
                }
                NextChange::None => {}
            }
        }
        Ok(next)
    }
}
