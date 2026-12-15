// SPDX-License-Identifier: GPL-3.0-or-later
//! fold — wrap each input line to fit in a specified width.
//!
//! Byte-faithful port of GNU coreutils `fold.c`: column accounting
//! special-cases `\b`, `\r`, and `\t`; `-s` breaks at the last blank
//! (space or tab) inside the pending line; `-b` counts bytes.

#![forbid(unsafe_code)]

const TAB_WIDTH: usize = 8;

/// Assuming the current column is `column`, return the column that
/// printing `c` will move the cursor to.  The first column is 0.
/// Port of `adjust_column` from fold.c.
pub fn adjust_column(column: usize, c: u8, count_bytes: bool) -> usize {
    if !count_bytes {
        match c {
            0x08 => {
                // '\b'
                if column > 0 {
                    column - 1
                } else {
                    column
                }
            }
            b'\r' => 0,
            b'\t' => column + TAB_WIDTH - column % TAB_WIDTH,
            _ => column + 1,
        }
    } else {
        column + 1
    }
}

/// `isblank` in the C locale: space or tab only.
fn is_blank(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// Fold `data` (one whole file) to `out`, replicating fold_file's
/// rescan loop exactly.
pub fn fold_bytes(data: &[u8], width: usize, break_spaces: bool, count_bytes: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 4 + 1);
    let mut line: Vec<u8> = Vec::new();
    let mut column = 0usize;
    let mut i = 0usize;

    while i < data.len() {
        let c = data[i];
        i += 1;

        if c == b'\n' {
            line.push(c);
            out.extend_from_slice(&line);
            line.clear();
            column = 0;
            continue;
        }

        // rescan:
        loop {
            column = adjust_column(column, c, count_bytes);

            if column > width {
                if break_spaces {
                    // Look for the last blank in the pending line.
                    if let Some(blank) = line.iter().rposition(|&b| is_blank(b)) {
                        let logical_end = blank + 1;
                        out.extend_from_slice(&line[..logical_end]);
                        out.push(b'\n');
                        line.drain(..logical_end);
                        column = 0;
                        for &b in &line {
                            column = adjust_column(column, b, count_bytes);
                        }
                        continue; // goto rescan
                    }
                }

                if line.is_empty() {
                    line.push(c);
                    break;
                }

                line.push(b'\n');
                out.extend_from_slice(&line);
                line.clear();
                column = 0;
                continue; // goto rescan
            }

            line.push(c);
            break;
        }
    }

    out.extend_from_slice(&line);
    out
}

/// Errors from `xdectoumax (optarg, 1, SIZE_MAX - TAB_WIDTH - 1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidthError {
    /// No digits / trailing junk / negative: plain "invalid number".
    Invalid,
    /// Below the minimum of 1: strerror(ERANGE) suffix.
    OutOfRange,
    /// Above SIZE_MAX - TAB_WIDTH - 1 or u64 overflow: EOVERFLOW suffix.
    TooLarge,
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Parse a `--width`/digit-suffix argument exactly like
/// `xdectoumax(arg, 1, SIZE_MAX - TAB_WIDTH - 1, "", ...)`:
/// leading whitespace and a single '+' allowed, decimal digits only,
/// no suffix characters.
pub fn parse_width(arg: &[u8]) -> Result<usize, WidthError> {
    let mut i = 0usize;
    while i < arg.len() && is_space(arg[i]) {
        i += 1;
    }
    if i < arg.len() && arg[i] == b'+' {
        i += 1;
    } else if i < arg.len() && arg[i] == b'-' {
        return Err(WidthError::Invalid);
    }
    let start = i;
    let mut val: u128 = 0;
    let mut overflow = false;
    while i < arg.len() && arg[i].is_ascii_digit() {
        if val <= u64::MAX as u128 {
            val = val * 10 + (arg[i] - b'0') as u128;
            if val > u64::MAX as u128 {
                overflow = true;
            }
        } else {
            overflow = true;
        }
        i += 1;
    }
    if i == start || i != arg.len() {
        return Err(WidthError::Invalid);
    }
    // SIZE_MAX - TAB_WIDTH - 1 on 64-bit; usize is 64-bit here.
    let max = (usize::MAX as u128) - (TAB_WIDTH as u128) - 1;
    if overflow || val > max {
        return Err(WidthError::TooLarge);
    }
    if val < 1 {
        return Err(WidthError::OutOfRange);
    }
    Ok(val as usize)
}
