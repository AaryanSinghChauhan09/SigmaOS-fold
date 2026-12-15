// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the SigmaOS `fold` port (AAA pattern).
//!
//! Unit coverage of the column engine and width parser, plus
//! binary-level differential tests asserting byte-identical
//! stdout/stderr/exit status vs GNU `fold`.

use pretty_assertions::assert_eq;
use sigmaos_fold::{adjust_column, fold_bytes, parse_width, WidthError};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn fold(s: &[u8], width: usize) -> Vec<u8> {
    fold_bytes(s, width, false, false)
}

fn foldb(s: &[u8], width: usize) -> Vec<u8> {
    fold_bytes(s, width, false, true)
}

fn folds(s: &[u8], width: usize) -> Vec<u8> {
    fold_bytes(s, width, true, false)
}

// ---------------------------------------------------------------------------
// adjust_column
// ---------------------------------------------------------------------------

#[test]
fn adjust_column_rules() {
    // Arrange & Act & Assert — column mode
    assert_eq!(adjust_column(0, b'a', false), 1);
    assert_eq!(adjust_column(3, 0x08, false), 2); // backspace
    assert_eq!(adjust_column(0, 0x08, false), 0); // backspace at col 0
    assert_eq!(adjust_column(5, b'\r', false), 0); // carriage return
    assert_eq!(adjust_column(2, b'\t', false), 8); // tab to next stop
    assert_eq!(adjust_column(8, b'\t', false), 16);
    assert_eq!(adjust_column(0, b'\t', false), 8);
    // byte mode: everything counts 1
    assert_eq!(adjust_column(5, b'\t', true), 6);
    assert_eq!(adjust_column(5, b'\r', true), 6);
    assert_eq!(adjust_column(5, 0x08, true), 6);
}

// ---------------------------------------------------------------------------
// fold_bytes
// ---------------------------------------------------------------------------

#[test]
fn short_line_unchanged() {
    assert_eq!(fold(b"hello\n", 80), b"hello\n");
    assert_eq!(fold(b"", 80), b"");
}

#[test]
fn wraps_at_width() {
    assert_eq!(fold(b"abcdefghij\n", 4), b"abcd\nefgh\nij\n");
}

#[test]
fn no_trailing_newline_still_folds() {
    assert_eq!(fold(b"abcdef", 3), b"abc\ndef");
}

#[test]
fn byte_mode_counts_bytes() {
    // tab advances 8 columns in column mode but 1 byte in -b mode
    assert_eq!(foldb(b"a\tb\n", 4), b"a\tb\n");
    assert_eq!(foldb(b"a\tb\tcdef\n", 4), b"a\tb\t\ncdef\n");
}

#[test]
fn column_mode_tab_stops() {
    // 'a'=col1, '\t' jumps to col8 > width5 -> break, tab alone overflows
    assert_eq!(fold(b"ab\tcd\n", 5), b"ab\n\t\ncd\n");
}

#[test]
fn backspace_and_cr_affect_columns() {
    // "ab\bc" -> cols: a=1,b=2,\b=1,c=2 => fits width 2
    assert_eq!(fold(b"ab\x08c\n", 2), b"ab\x08c\n");
    // "ab\rcdef" -> \r resets col; 'c'=1 'd'=2 'e'=3 'f'=4
    assert_eq!(fold(b"ab\rcdef\n", 4), b"ab\rcdef\n");
}

#[test]
fn spaces_break_at_last_blank() {
    assert_eq!(folds(b"aaa bbb\n", 6), b"aaa \nbbb\n");
    assert_eq!(folds(b"ab cd ef gh\n", 5), b"ab \ncd \nef gh\n");
}

#[test]
fn spaces_no_blank_falls_back_to_hard_break() {
    assert_eq!(folds(b"abcdef\n", 3), b"abc\ndef\n");
}

#[test]
fn single_overwide_char_buffered() {
    // width 1: every char overflows alone; tab buffered then flushed
    assert_eq!(fold(b"\t\n", 1), b"\t\n");
}

// ---------------------------------------------------------------------------
// parse_width (xdectoumax semantics)
#[test]
fn parse_width_semantics() {
    // Arrange & Act & Assert
    assert_eq!(parse_width(b"5"), Ok(5));
    assert_eq!(parse_width(b"+5"), Ok(5));
    assert_eq!(parse_width(b" 5"), Ok(5));
    assert_eq!(parse_width(b"05"), Ok(5));
    assert_eq!(parse_width(b"18446744073709551606"), Ok(usize::MAX - 9));
    assert_eq!(parse_width(b""), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"abc"), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"5 "), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"-1"), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"0x10"), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"10K"), Err(WidthError::Invalid));
    assert_eq!(parse_width(b"0"), Err(WidthError::OutOfRange));
    assert_eq!(parse_width(b"+0"), Err(WidthError::OutOfRange));
    assert_eq!(
        parse_width(b"99999999999999999999"),
        Err(WidthError::TooLarge)
    );
    assert_eq!(
        parse_width(b"999999999999999999999999999999"),
        Err(WidthError::TooLarge)
    );
}

// ---------------------------------------------------------------------------
// Binary-level differential tests vs GNU fold
// ---------------------------------------------------------------------------

fn fold_shim_dir(gnu: bool) -> std::path::PathBuf {
    static OURS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    static GNU: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let slot = if gnu { &GNU } else { &OURS };
    slot.get_or_init(|| {
        let tag = if gnu { "gnu" } else { "sigmaos" };
        let dir =
            std::env::temp_dir().join(format!("sigmaos-fold-{tag}-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("fold");
        let _ = std::fs::remove_file(&link);
        let target = if gnu {
            "/usr/bin/fold"
        } else {
            env!("CARGO_BIN_EXE_fold")
        };
        std::os::unix::fs::symlink(target, &link).unwrap();
        dir
    })
    .clone()
}

fn run_fold(shim: &Path, args: &[&str], input: &[u8]) -> (Option<i32>, Vec<u8>, Vec<u8>) {
    let mut child = Command::new("fold")
        .args(args)
        .current_dir("/tmp")
        .env("PATH", format!("{}:/usr/bin:/bin", shim.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), out.stdout, out.stderr)
}

fn assert_same(args: &[&str], input: &[u8]) {
    let gnu = run_fold(&fold_shim_dir(true), args, input);
    let ours = run_fold(&fold_shim_dir(false), args, input);
    assert_eq!(
        ours,
        gnu,
        "fold {args:?} on {:?} differs\ngnu: {:?}\nours: {:?}",
        String::from_utf8_lossy(&input[..input.len().min(40)]),
        gnu,
        ours
    );
}

#[test]
fn binary_matches_gnu_matrix() {
    let inputs: &[&[u8]] = &[
        b"",
        b"hello\n",
        b"abcdefghij\n",
        b"a\tb\tc\n",
        b"ab cd ef gh\n",
        b"no newline at end",
        b"a\x08b\rc\n",
        b"x",
        &[b'x'; 200],
        b"  lead\ntrail  \n",
        b"\n\n\n",
        b"aaa bbb ccc ddd eee\n",
        b"tab\there and more text to fold\n",
        &[0x41; 79],
        &[0x41; 80],
        &[0x41; 81],
        b"a\x0bb\x0cc\n",
        b"\xff\xfe binary \x00 bytes \x01\x02\n",
        b"word word word word word word\n",
    ];
    // add a newline-terminated long-x input
    let mut long_x = vec![b'x'; 200];
    long_x.push(b'\n');
    let inputs: Vec<&[u8]> = inputs.iter().copied().chain([long_x.as_slice()]).collect();

    let cases: &[&[&str]] = &[
        &[],
        &["-w", "5"],
        &["-w5"],
        &["-5"],
        &["-12"],
        &["-w", "1"],
        &["-b", "-w4"],
        &["-s", "-w5"],
        &["-bs", "-w6"],
        &["-sb", "-w6"],
        &["-w", " 5"],
        &["-w", "+5"],
        &["-w", "5 "],
        &["-w", "0"],
        &["-w", "-1"],
        &["-w", "abc"],
        &["-w", "10K"],
        &["-w", "0x10"],
        &["-w=5"],
        &["-w"],
        &["--width"],
        &["--width="],
        &["--width", "7"],
        &["--width=7"],
        &["--wid", "4"],
        &["--bytes"],
        &["--spaces", "-w", "5"],
        &["--bytes=x"],
        &["--bogus"],
        &["-x"],
        &["-w0x10"],
        &["-w", "99999999999999999999"],
        &["--help"],
        &["--version"],
        &["--hel"],
        &["--vers"],
        &["-"],
        &["--", "-"],
        &["-w4", "-"],
        &["-sw3"],
        &["-w3s"],
        &["-3", "-s"],
        &["-s3"],
        &["-w", "  9  "],
        &["-w", ""],
        &["-0"],
        &["-00"],
        &["-w", "18446744073709551615"],
        &["-w", "18446744073709551606"],
        &["-b", "-s", "-w", "10"],
        &["-w10", "-w5"],
        &["-5", "-w10"],
    ];
    for args in cases {
        for inp in &inputs {
            assert_same(args, inp);
        }
    }

    // file-operand cases run in a temp dir with real files
    let base = std::env::temp_dir().join(format!("sigmaos-fold-test-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.txt"), b"aaa bbb ccc\n").unwrap();
    std::fs::write(base.join("b.txt"), b"ddd eee fff\n").unwrap();
    for args in [
        &["a.txt", "-w5"][..],
        &["-w5", "a.txt", "b.txt"][..],
        &["nofile", "a.txt"][..],
        &["a.txt", "nofile", "b.txt"][..],
        &["-", "a.txt"][..],
        &["a.txt", "-", "b.txt"][..],
        &["--", "-w5"][..],
    ] {
        let gnu = run_fold_file(&fold_shim_dir(true), args, &base, b"STDIN\nDATA\n");
        let ours = run_fold_file(&fold_shim_dir(false), args, &base, b"STDIN\nDATA\n");
        assert_eq!(ours, gnu, "file-operand case {args:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

fn run_fold_file(
    shim: &Path,
    args: &[&str],
    cwd: &Path,
    input: &[u8],
) -> (Option<i32>, Vec<u8>, Vec<u8>) {
    let mut child = Command::new("fold")
        .args(args)
        .current_dir(cwd)
        .env("PATH", format!("{}:/usr/bin:/bin", shim.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), out.stdout, out.stderr)
}
