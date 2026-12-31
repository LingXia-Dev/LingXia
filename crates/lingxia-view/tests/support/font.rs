//! A TrueType file written from a few numbers, for tests that tell fonts apart by how wide their
//! text is. Every glyph but the space is a box.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Font files of one test, gone with it.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(fonts: Vec<(&str, TestFont)>) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("lingxia-fonts-{}-{count}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        for (name, font) in fonts {
            folder.put(name, &font.bytes());
        }
        folder
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.at(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct TestFont {
    family: String,
    weight: u16,
    /// The least and the most of a weight axis; at the most, every glyph is half the size wider.
    weights: Option<(u16, u16)>,
    /// Characters with their advances, in thousandths of the size.
    glyphs: Vec<(char, u16)>,
    ascent: i16,
    descent: i16,
    capital: Option<i16>,
    embedding: u16,
}

impl TestFont {
    /// A regular face in which each of `chars` is `advance` thousandths wide.
    pub fn new(family: &str, chars: &str, advance: u16) -> Self {
        Self {
            family: family.to_owned(),
            weight: 400,
            weights: None,
            glyphs: chars.chars().map(|c| (c, advance)).collect(),
            ascent: 800,
            descent: 200,
            capital: None,
            embedding: 0,
        }
    }

    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }

    pub fn weights(mut self, least: u16, most: u16) -> Self {
        self.weights = Some((least, most));
        self
    }

    pub fn also(mut self, chars: &str, advance: u16) -> Self {
        self.glyphs.extend(chars.chars().map(|c| (c, advance)));
        self
    }

    /// Above and below the baseline, in thousandths of the size.
    pub fn line(mut self, ascent: i16, descent: i16) -> Self {
        (self.ascent, self.descent) = (ascent, descent);
        self
    }

    /// How tall capitals are; left out, they stand as far from the top as the descent goes down.
    pub fn capital(mut self, height: i16) -> Self {
        self.capital = Some(height);
        self
    }

    pub fn embedding(mut self, fs_type: u16) -> Self {
        self.embedding = fs_type;
        self
    }

    pub fn bytes(mut self) -> Vec<u8> {
        self.glyphs.sort();
        self.glyphs.dedup_by_key(|(c, _)| *c);
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"OS/2", self.os2()),
            (b"cmap", self.cmap()),
            (b"glyf", self.outlines().0),
            (b"head", self.head()),
            (b"hhea", self.hhea()),
            (b"hmtx", self.hmtx()),
            (b"loca", self.outlines().1),
            (b"maxp", self.maxp()),
            (b"name", self.name()),
            (b"post", self.post()),
        ];
        if let Some((least, most)) = self.weights {
            tables.insert(2, (b"fvar", self.fvar(least, most)));
            tables.insert(0, (b"HVAR", self.hvar()));
        }
        let mut file = Out::default();
        file.u32(0x0001_0000).u16(tables.len() as u16);
        file.u16(0).u16(0).u16(0);
        let mut at = 12 + 16 * tables.len();
        for (tag, table) in &tables {
            file.raw(*tag).u32(0).u32(at as u32).u32(table.len() as u32);
            at += table.len().next_multiple_of(4);
        }
        for (_, table) in &tables {
            file.raw(table);
            while file.0.len() % 4 != 0 {
                file.0.push(0);
            }
        }
        file.0
    }

    fn count(&self) -> u16 {
        self.glyphs.len() as u16 + 1
    }

    fn widest(&self) -> u16 {
        self.glyphs.iter().map(|(_, wide)| *wide).max().unwrap_or(0)
    }

    fn os2(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u16(4)
            .u16(500)
            .u16(self.weight)
            .u16(5)
            .u16(self.embedding);
        out.zeros(20)
            .u16(0)
            .zeros(10)
            .zeros(16)
            .raw(b"TEST")
            .u16(0x40);
        out.u16(0x20).u16(0xffff);
        out.i16(self.ascent).i16(-self.descent).i16(0);
        out.u16(self.ascent as u16).u16(self.descent as u16);
        out.zeros(8)
            .i16(500)
            .i16(self.capital.unwrap_or(self.ascent - self.descent));
        out.u16(0).u16(0x20).u16(1);
        out.0
    }

    fn cmap(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u16(0).u16(1).u16(3).u16(10).u32(12);
        let groups = self.glyphs.len() as u32;
        out.u16(12).u16(0).u32(16 + 12 * groups).u32(0).u32(groups);
        for (at, (c, _)) in self.glyphs.iter().enumerate() {
            out.u32(*c as u32).u32(*c as u32).u32(at as u32 + 1);
        }
        out.0
    }

    /// The `glyf` and `loca` tables.
    fn outlines(&self) -> (Vec<u8>, Vec<u8>) {
        let (mut glyf, mut loca) = (Out::default(), Out::default());
        loca.u32(0).u32(0);
        for (c, wide) in &self.glyphs {
            if *c != ' ' {
                let (left, right, top) = (50, *wide as i16 - 50, 500);
                glyf.i16(1).i16(left).i16(0).i16(right).i16(top);
                glyf.u16(3).u16(0).raw(&[1; 4]);
                glyf.i16(left).i16(0).i16(right - left).i16(0);
                glyf.i16(0).i16(top).i16(0).i16(-top).zeros(2);
            }
            loca.u32(glyf.0.len() as u32);
        }
        (glyf.0, loca.0)
    }

    fn head(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u32(0x0001_0000)
            .u32(0x0001_0000)
            .u32(0)
            .u32(0x5f0f_3cf5);
        out.u16(3).u16(1000).zeros(16);
        out.i16(0).i16(0).i16(self.widest() as i16).i16(500);
        out.u16(u16::from(self.weight >= 700)).u16(8).i16(2);
        out.i16(1).i16(0);
        out.0
    }

    fn hhea(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u32(0x0001_0000).i16(self.ascent).i16(-self.descent);
        out.i16(0).u16(self.widest()).i16(0).i16(0);
        out.i16(self.widest() as i16).i16(1).i16(0).i16(0);
        out.zeros(8).i16(0).u16(self.count());
        out.0
    }

    fn hmtx(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u16(1000).i16(0);
        for (_, wide) in &self.glyphs {
            out.u16(*wide).i16(50);
        }
        out.0
    }

    fn maxp(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u32(0x0001_0000).u16(self.count()).u16(4).u16(1);
        out.u16(0).u16(0).u16(2).zeros(16);
        out.0
    }

    fn name(&self) -> Vec<u8> {
        let postscript = format!("{}-{}", self.family.replace(' ', ""), self.weight);
        let names = [(1u16, &self.family), (6, &postscript)];
        let (mut records, mut text) = (Out::default(), Out::default());
        records.u16(0).u16(2).u16(6 + 12 * 2);
        for (id, name) in names {
            let start = text.0.len();
            for unit in name.encode_utf16() {
                text.u16(unit);
            }
            records.u16(3).u16(1).u16(0x409).u16(id);
            records.u16((text.0.len() - start) as u16).u16(start as u16);
        }
        records.0.extend(text.0);
        records.0
    }

    fn post(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u32(0x0003_0000).zeros(28);
        out.0
    }

    fn fvar(&self, least: u16, most: u16) -> Vec<u8> {
        let mut out = Out::default();
        out.u16(1)
            .u16(0)
            .u16(16)
            .u16(2)
            .u16(1)
            .u16(20)
            .u16(0)
            .u16(8);
        out.raw(b"wght");
        for weight in [least, self.weight, most] {
            out.u32(u32::from(weight) << 16);
        }
        out.u16(0).u16(1);
        out.0
    }

    /// One region, from the font's own weight up, in which every advance grows by 500.
    fn hvar(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.u16(1).u16(0).u32(20).zeros(12);
        out.u16(1).u32(12).u16(1).u32(22);
        out.u16(1).u16(1).i16(0).i16(0x4000).i16(0x4000);
        out.u16(self.count()).u16(1).u16(1).u16(0);
        for _ in 0..self.count() {
            out.i16(500);
        }
        out.0
    }
}

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend_from_slice(bytes);
        self
    }
    fn zeros(&mut self, count: usize) -> &mut Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
    fn u16(&mut self, value: u16) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }
    fn i16(&mut self, value: i16) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }
    fn u32(&mut self, value: u32) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }
}
