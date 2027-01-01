//! Render only built-in candidates into a private, top-down 32-bit DIB.
//! Set MODIAN_PREVIEW_DIR to also save the 96 DPI light and dark previews.
use crate::{
    Engine, Key, Options,
    frame::{Fonts, Frame},
    surface::{Bounds, rect, scale},
};
use modian_core::appearance::{SKINS, palette};
use std::{collections::HashSet, env, fs, path::PathBuf, ptr::null_mut, slice};
use windows_sys::Win32::Graphics::Gdi::*;

const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;

struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
}

impl Canvas {
    fn new() -> Self {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: WIDTH,
                biHeight: -HEIGHT,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut canvas = Self {
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            bitmap: null_mut(),
            previous: null_mut(),
            bits: null_mut(),
        };
        assert!(!canvas.dc.is_null());
        let mut bits = null_mut();
        unsafe {
            canvas.bitmap =
                CreateDIBSection(canvas.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!canvas.bitmap.is_null() && !bits.is_null());
            canvas.bits = bits.cast();
            canvas.bits.write_bytes(0, (WIDTH * HEIGHT * 4) as usize);
            canvas.previous = SelectObject(canvas.dc, canvas.bitmap);
            assert!(!canvas.previous.is_null());
        }
        canvas
    }

    fn render(&mut self, frame: &Frame, hover: Option<Key>) -> Vec<u8> {
        let (w, h) = (frame.width, frame.height);
        assert!((1..=WIDTH).contains(&w) && (1..=HEIGHT).contains(&h));
        // Reuse the previous image so a stale hover highlight is observable.
        frame.draw(self.dc, hover);
        assert_ne!(unsafe { GdiFlush() }, 0);
        // The DIB is live, initialized, and no pending GDI writes remain.
        let bits = unsafe { slice::from_raw_parts(self.bits, (WIDTH * HEIGHT * 4) as usize) };
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        let (rows, _) = bits.as_chunks::<{ WIDTH as usize * 4 }>();
        for row in &rows[..h as usize] {
            pixels.extend_from_slice(&row[..w as usize * 4]);
        }
        pixels
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

fn bmp(frame: &Frame, pixels: &[u8]) -> Vec<u8> {
    // BITMAPFILEHEADER followed by BITMAPINFOHEADER, with no struct padding.
    let mut bytes = vec![0; 54];
    bytes[0..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&frame.width.to_le_bytes());
    bytes[22..26].copy_from_slice(&(-frame.height).to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&32u16.to_le_bytes());
    bytes[34..38].copy_from_slice(&(pixels.len() as u32).to_le_bytes());
    bytes.extend_from_slice(pixels);
    bytes
}

fn sample(options: Options, code: &str) -> Engine {
    let mut engine = Engine::new(options, Default::default());
    for c in code.chars() {
        engine.feed(c.into());
    }
    assert_eq!(engine.code(), code);
    assert!(!engine.page_items().is_empty());
    engine
}

fn contains(outer: Bounds, inner: Bounds) -> bool {
    outer.left <= inner.left
        && inner.left < inner.right
        && inner.right <= outer.right
        && outer.top <= inner.top
        && inner.top < inner.bottom
        && inner.bottom <= outer.bottom
}

// A 32-bit BI_RGB pixel is BGR followed by an unused byte. Check the
// actual cell rather than the header, which also uses the accent color.
fn has_color(pixels: &[u8], width: i32, area: Bounds, rgb: u32) -> bool {
    let bgr = rgb.to_le_bytes();
    pixels
        .chunks_exact(width as usize * 4)
        .take(area.bottom as usize)
        .skip(area.top as usize)
        .any(|row| {
            let (cells, _) = row.as_chunks::<4>();
            cells[area.left as usize..area.right as usize]
                .iter()
                .any(|pixel| pixel[..3] == bgr[..3])
        })
}

fn layout(dc: HDC, engine: &Engine, dpi: i32) -> Frame {
    let o = engine.options();
    let fonts = Fonts::get(None, o, dpi);
    let frame = Frame::layout(
        dc,
        fonts,
        1,
        rect(0, 0, WIDTH, HEIGHT),
        engine,
        false,
        (0, 0),
    );
    let case = format!(
        "{} skin={} theme={} dpi={dpi}",
        engine.code(),
        o.skin,
        o.theme
    );
    assert!((scale(48, dpi)..=WIDTH).contains(&frame.width), "{case}");
    assert!((scale(24, dpi)..=HEIGHT).contains(&frame.height), "{case}");
    assert_eq!(frame.items.len(), engine.page_items().len(), "{case}");
    let first = engine.page() * o.page_size;
    assert_eq!(frame.selected, engine.selected() - first, "{case}");
    let bounds = rect(0, 0, frame.width, frame.height);
    for (i, item) in frame.items.iter().enumerate() {
        let area = item.area;
        assert!(contains(bounds, area), "{case} item {i}");
        assert_eq!(item.index, first + i, "{case}");
        assert_eq!(item.word, engine.page_items()[i].text, "{case}");
        let center = frame.hit((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        assert_eq!(
            center,
            o.mouse_select.then_some(Key::Choose(first + i)),
            "{case}"
        );
        if i > 0 {
            let prev = frame.items[i - 1].area;
            assert!(
                prev.right <= area.left || prev.bottom <= area.top,
                "{case} overlap"
            );
        }
        let (word, hint) = frame.text_bounds(item);
        assert!(
            contains(area, word) && item.word_width > 0,
            "{case} item {i}"
        );
        assert!(
            word.right - word.left >= item.word_width,
            "{case} clipped word {i}"
        );
        assert!(
            word.bottom - word.top >= scale(o.font_size as i32, dpi),
            "{case}"
        );
        if !item.hint.is_empty() {
            let hint = hint.unwrap_or_else(|| panic!("{case} missing hint {i}"));
            assert!(contains(area, hint) && word.right <= hint.left, "{case}");
            assert!(
                hint.right - hint.left >= item.hint_width,
                "{case} clipped hint {i}"
            );
        }
    }
    assert_eq!(frame.hit(-1, -1), None);
    assert_eq!(frame.hit(frame.width, frame.height), None);
    frame
}

#[test]
fn empty_page_keeps_the_frame_but_drops_the_previous_hit_targets() {
    let canvas = Canvas::new();
    for vertical in [false, true] {
        let mut engine = sample(
            Options {
                vertical,
                ..Options::default()
            },
            "wqv",
        );
        let full = layout(canvas.dc, &engine, 96);
        engine.feed('x'.into());
        assert!(engine.composing() && engine.page_items().is_empty());
        let empty = Frame::layout(
            canvas.dc,
            full.fonts.clone(),
            2,
            full.work,
            &engine,
            false,
            (full.width, full.height),
        );
        assert!(empty.width >= full.width);
        assert_eq!(empty.height, full.height);
        assert!(empty.items.is_empty());
        for item in &full.items {
            assert_eq!(empty.hit(item.area.left + 1, item.area.top + 1), None);
        }
    }
}

#[test]
fn candidate_skin_previews() {
    let dir = env::var_os("MODIAN_PREVIEW_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if let Some(path) = &dir {
        fs::create_dir_all(path).unwrap();
    }
    let mut canvas = Canvas::new();
    for dpi in [96, 168] {
        let mut distinct = [HashSet::new(), HashSet::new()];
        for skin in 0..SKINS.len() {
            let [light, dark] = [(1, "light"), (2, "dark")].map(|(theme, name)| {
                let mut engine = sample(
                    Options {
                        skin,
                        theme,
                        ..Options::default()
                    },
                    "khlg",
                );
                let frame = layout(canvas.dc, &engine, dpi);
                assert!(frame.items.len() >= 3);
                let colors = palette(engine.options(), theme == 2);
                let pixels = canvas.render(&frame, None);
                assert!(
                    has_color(&pixels, frame.width, frame.items[0].area, colors.accent),
                    "wrong selection color on skin {skin} {name} at {dpi} DPI"
                );
                if dpi == 96
                    && let Some(path) = &dir
                {
                    let filename = path.join(format!("skin-{skin:02}-{name}.bmp"));
                    fs::write(filename, bmp(&frame, &pixels)).unwrap();
                }
                let hover = canvas.render(&frame, Some(Key::Choose(1)));
                assert!(
                    pixels != hover
                        && has_color(&hover, frame.width, frame.items[1].area, colors.soft),
                    "missing hover on skin {skin} {name} at {dpi} DPI"
                );
                assert!(
                    canvas.render(&frame, None) == pixels,
                    "repaint changed skin {skin} {name} at {dpi} DPI"
                );
                engine.feed(Key::Next);
                let next = layout(canvas.dc, &engine, dpi);
                assert_eq!(next.selected, 1);
                let moved = canvas.render(&next, None);
                assert!(
                    pixels != moved
                        && hover != moved
                        && has_color(&moved, next.width, next.items[1].area, colors.accent),
                    "selection on skin {skin} {name} at {dpi} DPI"
                );
                pixels
            });
            assert!(
                light != dark,
                "identical themes on skin {skin} at {dpi} DPI"
            );
            distinct[0].insert(light);
            distinct[1].insert(dark);
        }
        for images in distinct {
            assert!(
                images.len() >= 10,
                "only {} distinct skins at {dpi} DPI",
                images.len()
            );
        }
    }
}

#[test]
fn vertical_candidates_stack_rows_without_changing_word_width() {
    let mut canvas = Canvas::new();
    let dir = env::var_os("MODIAN_PREVIEW_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    for dpi in [96, 168] {
        for (size, compact, numbered) in [(14, true, true), (12, true, false), (36, false, true)] {
            for code in ["khlg", "kkkk"] {
                let horizontal = Options {
                    font_size: size,
                    compact,
                    show_number: numbered,
                    theme: 1,
                    ..Options::default()
                };
                let origin = layout(canvas.dc, &sample(horizontal.clone(), code), dpi);
                let vertical = Options {
                    vertical: true,
                    ..horizontal
                };
                let frame = layout(canvas.dc, &sample(vertical, code), dpi);
                assert!(frame.items.len() >= 3);
                for (a, b) in origin.items.iter().zip(&frame.items) {
                    assert_eq!((&a.word, a.word_width), (&b.word, b.word_width));
                    assert_eq!(a.area.bottom - a.area.top, b.area.bottom - b.area.top);
                    let (bounds, _) = frame.text_bounds(b);
                    assert!(bounds.right - bounds.left >= b.word_width);
                }
                for pair in frame.items.windows(2) {
                    assert_eq!(pair[0].area.left, pair[1].area.left);
                    assert!(pair[0].area.bottom < pair[1].area.top);
                }
                let pixels = canvas.render(&frame, None);
                if code == "khlg"
                    && size == 14
                    && let Some(path) = &dir
                {
                    fs::create_dir_all(path).unwrap();
                    fs::write(
                        path.join(format!("vertical-{dpi}.bmp")),
                        bmp(&frame, &pixels),
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn short_code_and_paged_candidates_fit() {
    let mut canvas = Canvas::new();
    for dpi in [96, 168] {
        for skin in 0..SKINS.len() {
            for theme in [1, 2] {
                let options = Options {
                    skin,
                    theme,
                    ..Options::default()
                };
                let short = sample(options.clone(), "k");
                let frame = layout(canvas.dc, &short, dpi);
                assert!(frame.items.iter().any(|item| !item.hint.is_empty()));
                canvas.render(&frame, None);

                let mut paged = sample(
                    Options {
                        vertical: true,
                        compact: false,
                        page_size: 3,
                        mouse_select: theme == 1,
                        ..options
                    },
                    "kkkk",
                );
                paged.feed(Key::PageNext);
                assert_eq!(paged.page(), 1);
                let frame = layout(canvas.dc, &paged, dpi);
                let y = frame.items[0].area.top / 2;
                for key in [Key::PagePrev, Key::PageNext] {
                    assert!((0..frame.width).any(|x| frame.hit(x, y) == Some(key)));
                }
                canvas.render(&frame, Some(Key::PagePrev));
            }
        }
    }
}

#[test]
fn narrow_high_contrast_panel_preserves_the_selection() {
    const DPI: i32 = 168;
    const FONT_SIZE: i32 = 36;
    let mut canvas = Canvas::new();
    let work = rect(0, 0, 320, 680);
    let highlight = unsafe { GetSysColor(COLOR_HIGHLIGHT) }.swap_bytes() >> 8;
    for skin in 0..SKINS.len() {
        let mut engine = sample(
            Options {
                skin,
                theme: 2,
                font_size: FONT_SIZE as usize,
                code_style: 2,
                ..Options::default()
            },
            "kkkk",
        );
        let index = engine
            .list()
            .iter()
            .position(|item| item.text.chars().count() >= 4)
            .unwrap();
        engine.feed(Key::Select(index));
        let fonts = Fonts::get(None, engine.options(), DPI);
        let frame = Frame::layout(canvas.dc, fonts, 1, work, &engine, true, (0, 0));
        let bounds = rect(0, 0, frame.width, frame.height);
        assert!(contains(work, bounds));
        for item in &frame.items {
            assert!(contains(bounds, item.area));
            let (word, hint) = frame.text_bounds(item);
            assert!(contains(item.area, word));
            if let Some(hint) = hint {
                assert!(contains(item.area, hint) && word.right <= hint.left);
                assert!(word.right - word.left >= item.word_width.min(scale(3 * FONT_SIZE, DPI)));
            }
        }
        let selected = &frame.items[frame.selected];
        assert_eq!(selected.index, index);
        let pixels = canvas.render(&frame, None);
        assert!(
            has_color(&pixels, frame.width, selected.area, highlight),
            "skin {skin}"
        );
    }
}
