//! Byte offsets ↔ editor positions (0-based lines, UTF-16 columns).

use openidea_plugin::{Position, Range};

pub struct LineIndex<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(
            text.bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );
        Self { text, starts }
    }

    /// Line (0-based) containing byte `offset`.
    pub fn line(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1)
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.starts.get(line).copied().unwrap_or(self.text.len())
    }

    pub fn position(&self, offset: usize) -> Position {
        let offset = self.floor(offset.min(self.text.len()));
        let line = self.line(offset);
        let start = self.starts[line];
        let col = self.text[start..offset].encode_utf16().count();
        Position {
            line: line as u32,
            character: col as u32,
        }
    }

    pub fn range(&self, span: &std::ops::Range<usize>) -> Range {
        Range {
            start: self.position(span.start),
            end: self.position(span.end),
        }
    }

    /// Byte offset of a position, clamped to its line.
    pub fn offset(&self, pos: Position) -> usize {
        let line = pos.line as usize;
        if line >= self.starts.len() {
            return self.text.len();
        }
        let start = self.starts[line];
        let end = self
            .starts
            .get(line + 1)
            .map_or(self.text.len(), |&s| s - 1);
        let mut units = 0u32;
        for (i, c) in self.text[start..end].char_indices() {
            if units >= pos.character {
                return start + i;
            }
            units += c.len_utf16() as u32;
        }
        end
    }

    fn floor(&self, mut offset: usize) -> usize {
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_utf16() {
        let text = "a\néé x\n𝄞b";
        let idx = LineIndex::new(text);
        let p = idx.position(text.find('x').unwrap());
        assert_eq!((p.line, p.character), (1, 3));
        assert_eq!(idx.offset(p), text.find('x').unwrap());
        let p = idx.position(text.find('b').unwrap());
        assert_eq!((p.line, p.character), (2, 2));
        assert_eq!(
            idx.offset(Position {
                line: 9,
                character: 0
            }),
            text.len()
        );
    }
}
