//! Geometry shared by the native candidate windows. Hosts measure their own
//! fonts, then draw and hit-test the same immutable page in device coordinates.
//! No text copies, heap allocation, window handles or platform calls here.

pub const CAPACITY: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    pub fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub header: i32,
    pub code: Rect,
    pub tag: Rect,
    pub mark: Rect,
    pub page: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub cells: [Rect; CAPACITY],
}
#[derive(Clone, Copy)]
pub struct Metrics {
    dpi: i32,
    header: i32,
    row: i32,
    gap: i32,
    button: i32,
    minimum: i32,
    right: i32,
    hint_gap: i32,
    prefix: i32,
    previous_size: (i32, i32),
    pub pad: i32,
    pub num_width: i32,
}

impl Metrics {
    pub fn new(
        size: i32,
        compact: bool,
        numbered: bool,
        dpi: i32,
        digit_width: i32,
        main_height: i32,
        digit_height: i32,
    ) -> Self {
        let s = |v| (v * dpi + 48) / 96;
        let choose = |a, b| s(if compact { a } else { b });
        let right = choose(8, 11);
        Self {
            dpi,
            header: (s(size) + choose(12, 18)).max(digit_height + choose(7, 10)),
            row: (s(size) + choose(13, 20)).max(main_height + choose(6, 10)),
            gap: choose(2, 4),
            button: choose(22, 28),
            minimum: choose(150, 210),
            right,
            hint_gap: choose(5, 7),
            prefix: s(3 * size),
            previous_size: (0, 0),
            pad: choose(5, 8),
            num_width: if numbered {
                digit_width + choose(11, 15)
            } else {
                right
            },
        }
    }

    /// The last visible frame of this composition, in the same display units.
    /// Only empty pages use it. A new composition starts with one blank row.
    pub fn with_previous_size(mut self, width: i32, height: i32) -> Self {
        self.previous_size = (width, height);
        self
    }

    pub fn item_width(self, word: i32, hint: i32) -> i32 {
        self.num_width + word + self.right + 1 + if hint > 0 { self.hint_gap + hint } else { 0 }
    }

    pub fn text_bounds(self, cell: Rect, word: i32, hint: i32) -> (Rect, Option<Rect>) {
        let mut text = Rect {
            left: cell.left + self.num_width,
            right: cell.right - self.right,
            ..cell
        };
        let start = text.right - hint;
        if hint > 0 && start >= text.left + word.min(self.prefix) + self.hint_gap {
            let aux = Rect {
                left: start,
                ..text
            };
            text.right = start - self.hint_gap;
            (text, Some(aux))
        } else {
            (text, None)
        }
    }

    /// Reserve full widths for short words first. A single long phrase cannot
    /// turn a horizontal page into a column or squeeze every neighbour.
    #[allow(clippy::too_many_arguments)]
    pub fn layout(
        self,
        max_width: i32,
        max_height: i32,
        vertical: bool,
        code_width: i32,
        tag_width: i32,
        page_width: i32,
        widths: &[i32],
    ) -> Layout {
        let s = |v| (v * self.dpi + 48) / 96;
        let n = widths.len().min(CAPACITY);
        let count = n as i32;
        let widths = &widths[..n];
        let pad = self.pad;
        let gaps = self.gap * (count - 1).max(0);
        let header = self.header;
        let controls = if page_width > 0 {
            2 * self.button + page_width + s(12)
        } else {
            0
        };
        let minimum = self
            .minimum
            .max(code_width + tag_width + controls + 4 * pad + s(28));
        let budget = max_width - 2 * pad - gaps;
        let required: i32 = widths
            .iter()
            .map(|&w| w.min(self.item_width(self.prefix, 0)))
            .sum();
        let stacked = vertical || required > budget;
        let mut layout = Layout {
            header,
            ..Layout::default()
        };
        if n == 0 {
            // Keep the space, never the old cells, labels or hit targets.
            let (width, height) = self.previous_size;
            layout.width = minimum.max(width).min(max_width);
            layout.height = (header + self.row + pad).max(height).min(max_height);
        } else if stacked {
            let longest = widths.iter().copied().max().unwrap_or_default();
            let limit = max_width.min(s(620));
            layout.width = (longest + 2 * pad).max(minimum).min(limit);
            let row = self
                .row
                .min(((max_height - header - pad - gaps) / count).max(1));
            for (i, cell) in layout.cells[..n].iter_mut().enumerate() {
                let top = header + i as i32 * (row + self.gap);
                *cell = Rect::new(pad, top, layout.width - pad, top + row);
            }
            layout.height = header + count * row + gaps + pad;
        } else {
            let mut available = budget;
            let mut remaining = count;
            let mut cap = i32::MAX;
            if widths.iter().sum::<i32>() > budget {
                let mut sorted = [0; CAPACITY];
                sorted[..n].copy_from_slice(widths);
                sorted[..n].sort_unstable();
                for &w in &sorted[..n] {
                    cap = available / remaining;
                    if w >= cap {
                        break;
                    }
                    available -= w;
                    remaining -= 1;
                }
            }
            let mut x = pad;
            let row = self.row.min(max_height - header - pad);
            for (cell, &width) in layout.cells.iter_mut().zip(widths) {
                *cell = Rect::new(x, header, x + cap.min(width), header + row);
                x = cell.right + self.gap;
            }
            layout.width = (x - self.gap + pad).max(minimum).min(max_width);
            layout.height = header + row + pad;
        }
        let width = layout.width;
        let button = self.button.min(((width - 2 * pad) / 3).max(1));
        layout.next = Rect::new(width - pad - button, s(1), width - pad, header - s(1));
        layout.prev = Rect::new(
            layout.next.left - button,
            s(1),
            layout.next.left,
            header - s(1),
        );
        let left = 2 * pad + s(1);
        let mut end = width - left;
        if page_width > 0 {
            end = layout.prev.left;
            if end - left >= page_width + s(10) + code_width.min(s(36)) {
                layout.page = Rect::new(end - page_width - s(4), 1, end - s(2), header);
                end = layout.page.left - s(6);
            }
        }
        if end - tag_width - s(8) >= left + code_width.min(s(64)) {
            layout.tag = Rect::new(end - tag_width - s(2), 1, end, header);
            end = layout.tag.left - s(6);
            if end - left >= code_width + s(18) {
                layout.mark = Rect::new(end - s(13), 1, end + s(1), header);
                end = layout.mark.left - s(3);
            }
        }
        layout.code = Rect::new(left, 1, end, header);
        layout
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
