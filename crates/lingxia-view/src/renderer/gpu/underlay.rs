//! Another presenter's frame, sampled in place by an overlay's glass.
use super::composite::Surface;

/// The `frame`th that `presenter` had on screen. Equal while it shows the same one.
#[derive(Clone)]
pub struct Underlay {
    /// `None` in a list kept only to compare the next frame with.
    pub(crate) view: Option<wgpu::TextureView>,
    /// Keeps a composed frame's texture from being leased to another draw.
    lease: Option<Surface>,
    presenter: u64,
    /// Counts frames shown, not View revisions: video goes on under one revision.
    frame: u64,
    pub(crate) size: [u16; 2],
    /// Where the page lies on the overlay, as shares of its width and height.
    pub(crate) place: [f32; 4],
}

impl PartialEq for Underlay {
    fn eq(&self, other: &Self) -> bool {
        (self.presenter, self.frame, self.size, self.place)
            == (other.presenter, other.frame, other.size, other.place)
    }
}

impl Underlay {
    pub(crate) fn new(
        view: wgpu::TextureView,
        lease: Option<Surface>,
        presenter: u64,
        frame: u64,
    ) -> Self {
        let size = view.texture().size();
        Self {
            view: Some(view),
            lease,
            presenter,
            frame,
            size: [size.width as u16, size.height as u16],
            place: [0.0, 0.0, 1.0, 1.0],
        }
    }

    pub(crate) fn at(self, place: [f32; 4]) -> Self {
        Self { place, ..self }
    }

    /// The page's frame has the shape of its place on a `width`×`height` overlay, whatever scale
    /// it draws at: otherwise the glass would show another part of it than the one it covers.
    pub(crate) fn covers(&self, width: u16, height: u16) -> bool {
        let [w, h] = self.size.map(f64::from);
        let [_, _, across, down] = self.place.map(f64::from);
        let (width, height) = (f64::from(width) * across, f64::from(height) * down);
        w > 0.0 && h > 0.0 && width > 0.0 && (width * h / w - height).abs() <= 2.0
    }

    /// Gives the page its texture back, keeping what tells frames apart.
    pub(crate) fn release(&mut self) {
        self.view = None;
        self.lease = None;
    }

    pub(crate) fn key(&self) -> (String, usize) {
        (
            format!("lingxia:underlay/{}/{:?}", self.presenter, self.place),
            self.frame as usize,
        )
    }
}
