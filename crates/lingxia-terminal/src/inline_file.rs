//! iTerm2's pictures: `OSC 1337 ; File = … : base64`, whole or in parts.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

pub const PREFIXES: [&[u8]; 4] = [
    b"1337;File=",
    b"1337;MultipartFile=",
    b"1337;FilePart=",
    b"1337;FileEnd",
];
/// Parts still encoded.
const MAX_ENCODED: usize = 88 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Length {
    #[default]
    Auto,
    Cells(u16),
    Pixels(u32),
    Percent(u32),
}

impl Length {
    fn parse(text: &str) -> Option<Self> {
        if text == "auto" {
            Some(Self::Auto)
        } else if let Some(pixels) = text.strip_suffix("px") {
            pixels.parse().ok().map(Self::Pixels)
        } else if let Some(percent) = text.strip_suffix('%') {
            percent.parse().ok().map(Self::Percent)
        } else {
            text.parse().ok().map(Self::Cells)
        }
    }

    /// In cells of `cell` pixels, on a screen with `screen` of them; 0 for what the picture asks.
    pub fn cells(self, cell: u16, screen: u16) -> u16 {
        let cells = match self {
            Self::Auto => return 0,
            Self::Cells(cells) => u32::from(cells),
            Self::Pixels(pixels) => pixels.div_ceil(u32::from(cell.max(1))),
            Self::Percent(percent) => u32::from(screen) * percent.min(100) / 100,
        };
        cells.clamp(1, u32::from(u16::MAX)) as u16
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InlineFile {
    pub width: Length,
    pub height: Length,
    pub stretch: bool,
    pub keep_cursor: bool,
    inline: bool,
    encoded: Vec<u8>,
}

impl InlineFile {
    fn parse(arguments: &[u8]) -> Self {
        let mut file = Self::default();
        for (name, value) in std::str::from_utf8(arguments)
            .unwrap_or_default()
            .split(';')
            .filter_map(|argument| argument.split_once('='))
        {
            match name {
                "width" => file.width = Length::parse(value).unwrap_or_default(),
                "height" => file.height = Length::parse(value).unwrap_or_default(),
                "preserveAspectRatio" => file.stretch = value == "0",
                "doNotMoveCursor" => file.keep_cursor = value == "1",
                "inline" => file.inline = value == "1",
                _ => {}
            }
        }
        file
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        BASE64.decode(&self.encoded).ok()
    }
}

/// Puts files together from the OSCs that bring them.
#[derive(Default)]
pub struct InlineFiles {
    parts: Option<InlineFile>,
}

impl InlineFiles {
    /// Takes the body of an OSC that starts with one of [`PREFIXES`], and gives the picture to show
    /// once it is whole. A file to save instead is dropped.
    pub fn take(&mut self, body: &[u8]) -> Option<InlineFile> {
        let [whole, first, part, end] = PREFIXES;
        if let Some(rest) = body.strip_prefix(whole) {
            let colon = rest.iter().position(|byte| *byte == b':')?;
            let mut file = InlineFile::parse(&rest[..colon]);
            file.encoded = rest[colon + 1..].to_vec();
            return file.inline.then_some(file);
        }
        if let Some(arguments) = body.strip_prefix(first) {
            self.parts = Some(InlineFile::parse(arguments));
        } else if let Some(more) = body.strip_prefix(part) {
            let file = self.parts.as_mut()?;
            if file.encoded.len() + more.len() > MAX_ENCODED {
                self.parts = None;
            } else {
                file.encoded.extend_from_slice(more);
            }
        } else if body == end {
            return self.parts.take().filter(|file| file.inline);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_whole_or_in_parts() {
        let mut files = InlineFiles::default();
        let whole = files
            .take(b"1337;File=name=eA==;inline=1;width=50%;height=3:aGk=")
            .unwrap();
        assert_eq!(whole.bytes().unwrap(), b"hi");
        assert_eq!(whole.width, Length::Percent(50));
        assert_eq!(whole.height, Length::Cells(3));
        assert_eq!(files.take(b"1337;File=name=eA==:aGk="), None);
        assert_eq!(files.take(b"1337;MultipartFile=inline=1;width=20px"), None);
        assert_eq!(files.take(b"1337;FilePart=aG"), None);
        assert_eq!(files.take(b"1337;FilePart=k="), None);
        let joined = files.take(b"1337;FileEnd").unwrap();
        assert_eq!(joined.bytes().unwrap(), b"hi");
        assert_eq!(joined.width, Length::Pixels(20));
        assert_eq!(files.take(b"1337;FileEnd"), None);
    }

    #[test]
    fn lengths_are_counted_in_cells() {
        assert_eq!(Length::Auto.cells(10, 80), 0);
        assert_eq!(Length::Pixels(21).cells(10, 80), 3);
        assert_eq!(Length::Percent(50).cells(10, 80), 40);
        assert_eq!(Length::Cells(0).cells(10, 80), 1);
    }
}
