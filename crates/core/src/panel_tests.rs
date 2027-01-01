use super::*;

#[test]
fn empty_page_keeps_one_blank_row_without_hit_targets() {
    for dpi in [96, 144, 192] {
        for vertical in [false, true] {
            for compact in [false, true] {
                let m = Metrics::new(14, compact, true, dpi, 8, 17, 14);
                let empty = m.layout(960, 600, vertical, 45, 36, 0, &[]);
                let one = m.layout(960, 600, vertical, 45, 36, 0, &[55]);
                assert_eq!(empty.height, one.height);
                assert!(empty.cells.iter().all(|cell| cell.is_empty()));
                assert!(empty.page.is_empty());
            }
        }
    }
}

#[test]
fn empty_page_reuses_only_the_previous_size_and_respects_the_screen() {
    for vertical in [false, true] {
        let m = Metrics::new(16, true, true, 96, 9, 20, 14);
        let full = m.layout(900, 500, vertical, 32, 36, 30, &[250, 120, 80, 92, 132]);
        let same = m.with_previous_size(full.width, full.height);
        let empty = same.layout(900, 500, vertical, 40, 90, 0, &[]);
        assert_eq!((empty.width, empty.height), (full.width, full.height));
        assert!(empty.cells.iter().all(|cell| cell.is_empty()));
        assert!(empty.page.is_empty());
        assert!(empty.tag.right <= empty.width && empty.tag.left > empty.code.right);
        let small = same.layout(200, 110, vertical, 48, 90, 0, &[]);
        assert!(small.width <= 200 && small.height <= 110);
        // A matching word resumes normal sizing immediately.
        let next = same.layout(900, 500, vertical, 24, 32, 0, &[70]);
        let fresh = m.layout(900, 500, vertical, 24, 32, 0, &[70]);
        assert_eq!((next.width, next.height), (fresh.width, fresh.height));
        assert_ne!((next.width, next.height), (empty.width, empty.height));
    }
}

#[test]
fn shared_candidate_geometry() {
    for dpi in [96, 120, 144, 192] {
        for size in [12, 14, 18, 24, 36] {
            for compact in [true, false] {
                for vertical in [true, false] {
                    for count in [0, 1, 3, 5, 9] {
                        let m = Metrics::new(size, compact, true, dpi, 7, 17, 14);
                        let mut words = [0; 9];
                        for (i, w) in words[..count].iter_mut().enumerate() {
                            *w = m.item_width(
                                if i == 3 { 1400 } else { i as i32 * 8 + 32 },
                                if i % 2 == 1 { 28 } else { 0 },
                            );
                        }
                        for width in [230, 380, 900, 2160] {
                            let layout =
                                m.layout(width, 580, vertical, 48, 40, 28, &words[..count]);
                            assert!(layout.width <= width && layout.height <= 580);
                            assert!(layout.width > 0 && layout.height > 0);
                            assert!(
                                layout.prev.left < layout.next.left
                                    && layout.next.right <= layout.width
                            );
                            for (i, cell) in layout.cells[..count].iter().enumerate() {
                                assert!(cell.right <= layout.width && cell.bottom <= layout.height);
                                assert!(cell.left >= 0 && cell.top >= layout.header);
                                assert!(cell.right > cell.left && cell.bottom > cell.top);
                                if i > 0 {
                                    let prev = layout.cells[i - 1];
                                    assert!(prev.right <= cell.left || prev.bottom <= cell.top);
                                    if vertical {
                                        assert_eq!(prev.left, cell.left);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn horizontal_by_default_even_for_many_words() {
    let m = Metrics::new(14, true, true, 96, 7, 17, 14);
    let page = m.layout(1200, 620, false, 32, 24, 24, &[78; 9]);
    assert!(page.cells.iter().all(|c| c.top == page.header));
    assert_eq!(page.cells[8].right + m.pad, page.width);
    let constrained = m.layout(440, 480, false, 20, 20, 0, &[42, 1500, 60]);
    assert_eq!(constrained.cells[2].top, constrained.cells[0].top);
    assert_eq!(constrained.cells[2].right - constrained.cells[2].left, 60);
    assert!(constrained.width <= 440);
}
