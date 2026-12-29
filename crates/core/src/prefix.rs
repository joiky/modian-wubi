//! On-disk forward index, shared by the dictionary compiler and the reader.
//! Each first letter has one slot for the single-letter code followed by
//! 26 slots for codes with a second letter. The final offset is the row count.
pub const COUNT: usize = 26 * 27;
pub const BYTES: usize = (COUNT + 1) * 4;

pub fn slot(code: &[u8]) -> Option<usize> {
    let first = match *code.first()? {
        c @ b'a'..=b'z' => usize::from(c - b'a'),
        _ => return None,
    };
    let second = match code.get(1) {
        Some(&c @ b'a'..=b'z') => usize::from(c - b'a') + 1,
        None => 0,
        _ => return None,
    };
    Some(27 * first + second)
}
