// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! CLI for the SigmaOS `fold` port — faithful to GNU coreutils fold:
//! getopt_long emulation with permutation, `-w`/digit-suffix widths,
//! `xdectoumax` diagnostics, per-file folding, `-` standard input.

use sigmaos_fold::{fold_bytes, parse_width, WidthError};
use std::env;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

const VERSION: &str = "fold (GNU coreutils) 9.4\n\
Copyright (C) 2023 Free Software Foundation, Inc.\n\
License GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\n\
This is free software: you are free to change and redistribute it.\n\
There is NO WARRANTY, to the extent permitted by law.\n\
\n\
Written by David MacKenzie.\n";

const HELP_TEMPLATE: &str = r#"Usage: {prog} [OPTION]... [FILE]...
Wrap input lines in each FILE, writing to standard output.

With no FILE, or when FILE is -, read standard input.

Mandatory arguments to long options are mandatory for short options too.
  -b, --bytes         count bytes rather than columns
  -s, --spaces        break at spaces
  -w, --width=WIDTH   use WIDTH columns instead of 80
      --help        display this help and exit
      --version     output version information and exit

GNU coreutils online help: <https://www.gnu.org/software/coreutils/>
Full documentation <https://www.gnu.org/software/coreutils/fold>
or available locally via: info '(coreutils) fold invocation'
"#;

fn help_text() -> String {
    HELP_TEMPLATE.replace("{prog}", &prog())
}

fn prog() -> String {
    env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fold".into())
}

fn try_help() -> ! {
    eprintln!("Try '{} --help' for more information.", prog());
    std::process::exit(1);
}

fn fatal(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    std::process::exit(1);
}

/// quotef(): shell-escape style — raw when simple, '…' otherwise.
fn quotef(name: &[u8]) -> String {
    let simple = name
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b'+'));
    if simple && !name.is_empty() {
        String::from_utf8_lossy(name).into_owned()
    } else {
        let inner: String = name
            .iter()
            .flat_map(|&b| {
                if b == b'\'' {
                    "'\\''".chars().collect::<Vec<_>>()
                } else {
                    vec![b as char]
                }
            })
            .collect();
        format!("'{}'", inner)
    }
}

/// lquote(): locale quoting style ‘…’ used by xdectoint diagnostics.
fn lquote(name: &[u8]) -> String {
    let mut s = String::from("‘");
    for &b in name {
        match b {
            b'\t' => s.push_str("\\t"),
            b'\n' => s.push_str("\\n"),
            b'\r' => s.push_str("\\r"),
            0x08 => s.push_str("\\b"),
            0x07 => s.push_str("\\a"),
            0x0b => s.push_str("\\v"),
            0x0c => s.push_str("\\f"),
            0x5c => s.push_str("\\\\"),
            0x20..=0x7e => s.push(b as char),
            _ => s.push_str(&format!("\\{:03o}", b)),
        }
    }
    s.push('’');
    s
}

fn os_msg(e: &io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(p) if s.ends_with(')') => s[..p].to_string(),
        _ => s,
    }
}

fn getopt_error(msg: String) -> ! {
    eprintln!("{}: {}", prog(), msg);
    try_help();
}

fn width_error(arg: &[u8], kind: WidthError) -> ! {
    let quoted = lquote(arg);
    let suffix = match kind {
        WidthError::Invalid => String::new(),
        WidthError::OutOfRange => ": Numerical result out of range".to_string(),
        WidthError::TooLarge => ": Value too large for defined data type".to_string(),
    };
    fatal(&format!("invalid number of columns: {}{}", quoted, suffix));
}

struct Opts {
    width: usize,
    bytes: bool,
    spaces: bool,
    files: Vec<Vec<u8>>,
}

/// Set width from an xdectoumax argument; exits on error like GNU.
fn set_width(o: &mut Opts, arg: &[u8]) {
    match parse_width(arg) {
        Ok(w) => o.width = w,
        Err(k) => width_error(arg, k),
    }
}

// ---- getopt_long emulation ("bsw:0::1::2::...::9::", permuting) ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum LongKind {
    Bytes,
    Spaces,
    Width,
    Help,
    Version,
}

const LONGOPTS: &[(&str, LongKind, bool)] = &[
    ("bytes", LongKind::Bytes, false),
    ("spaces", LongKind::Spaces, false),
    ("width", LongKind::Width, true),
    ("help", LongKind::Help, false),
    ("version", LongKind::Version, false),
];

fn resolve_long(name: &[u8]) -> Result<(LongKind, bool), String> {
    let n = String::from_utf8_lossy(name);
    let mut found: Option<(LongKind, bool)> = None;
    let mut count = 0usize;
    for (lname, kind, has_arg) in LONGOPTS {
        if lname.as_bytes().starts_with(name) {
            count += 1;
            found = Some((*kind, *has_arg));
        }
    }
    let _ = n;
    match (count, found) {
        (0, _) => Err(format!(
            "unrecognized option '--{}'",
            String::from_utf8_lossy(name)
        )),
        (1, Some(f)) => Ok(f),
        _ => {
            let poss: Vec<String> = LONGOPTS
                .iter()
                .filter(|(lname, _, _)| lname.as_bytes().starts_with(name))
                .map(|(lname, _, _)| format!("'--{}'", lname))
                .collect();
            Err(format!(
                "option '--{}' is ambiguous; possibilities: {}",
                String::from_utf8_lossy(name),
                poss.join(" ")
            ))
        }
    }
}

fn apply(o: &mut Opts, kind: LongKind, arg: Option<&[u8]>) {
    match kind {
        LongKind::Bytes => o.bytes = true,
        LongKind::Spaces => o.spaces = true,
        LongKind::Width => set_width(o, arg.unwrap_or(b"")),
        LongKind::Help => {
            print!("{}", help_text());
            std::process::exit(0);
        }
        LongKind::Version => {
            print!("{}", VERSION);
            std::process::exit(0);
        }
    }
}

fn parse_args(args: &[OsString]) -> Opts {
    let mut o = Opts {
        width: 80,
        bytes: false,
        spaces: false,
        files: Vec::new(),
    };
    let raw: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();

    let mut i = 1usize;
    let mut end_opts = false;
    while i < raw.len() {
        let a = raw[i];
        if !end_opts && a.len() > 1 && a[0] == b'-' {
            if a == b"--" {
                end_opts = true;
                i += 1;
                continue;
            }
            if a.starts_with(b"--") {
                let body = &a[2..];
                let eq = body.iter().position(|&c| c == b'=');
                let (name, inline) = match eq {
                    Some(p) => (&body[..p], Some(&body[p + 1..])),
                    None => (body, None),
                };
                let (kind, has_arg) = match resolve_long(name) {
                    Ok(k) => k,
                    Err(e) => getopt_error(e),
                };
                let val: Option<Vec<u8>> = if has_arg {
                    match inline {
                        Some(v) => Some(v.to_vec()),
                        None => {
                            if i + 1 < raw.len() {
                                i += 1;
                                Some(raw[i].to_vec())
                            } else {
                                getopt_error(format!(
                                    "option '--{}' requires an argument",
                                    String::from_utf8_lossy(name)
                                ));
                            }
                        }
                    }
                } else {
                    if inline.is_some() {
                        getopt_error(format!(
                            "option '--{}' doesn't allow an argument",
                            String::from_utf8_lossy(name)
                        ));
                    }
                    None
                };
                apply(&mut o, kind, val.as_deref());
            } else {
                // short cluster; digits take optional attached args and
                // 'w' takes a required arg — both end the cluster.
                let mut j = 1usize;
                while j < a.len() {
                    let c = a[j];
                    match c {
                        b'b' => apply(&mut o, LongKind::Bytes, None),
                        b's' => apply(&mut o, LongKind::Spaces, None),
                        b'w' => {
                            let v = if j + 1 < a.len() {
                                a[j + 1..].to_vec()
                            } else if i + 1 < raw.len() {
                                i += 1;
                                raw[i].to_vec()
                            } else {
                                getopt_error("option requires an argument -- 'w'".to_string());
                            };
                            set_width(&mut o, &v);
                            break;
                        }
                        b'0'..=b'9' => {
                            // optarg = attached rest; optarg-- reconstructs
                            // the full digit string starting at this char.
                            let mut v = vec![c];
                            v.extend_from_slice(&a[j + 1..]);
                            set_width(&mut o, &v);
                            break;
                        }
                        _ => getopt_error(format!("invalid option -- '{}'", c as char)),
                    }
                    j += 1;
                }
            }
            i += 1;
            continue;
        }
        o.files.push(a.to_vec());
        i += 1;
    }
    o
}

/// Fold one file to stdout; returns false on error (GNU continues
/// with remaining files and exits 1 at the end).
fn fold_file(name: &[u8], width: usize, bytes: bool, spaces: bool, out: &mut impl Write) -> bool {
    let data = if name == b"-" {
        let mut v = Vec::new();
        if let Err(e) = io::stdin().read_to_end(&mut v) {
            eprintln!("{}: -: {}", prog(), os_msg(&e));
            return false;
        }
        v
    } else {
        match File::open(std::ffi::OsStr::from_bytes(name)) {
            Ok(mut f) => {
                let mut v = Vec::new();
                if let Err(e) = f.read_to_end(&mut v) {
                    eprintln!("{}: {}: {}", prog(), quotef(name), os_msg(&e));
                    return false;
                }
                v
            }
            Err(e) => {
                eprintln!("{}: {}: {}", prog(), quotef(name), os_msg(&e));
                return false;
            }
        }
    };
    let folded = fold_bytes(&data, width, spaces, bytes);
    if out.write_all(&folded).is_err() {
        eprintln!("{}: write error", prog());
        std::process::exit(1);
    }
    true
}

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().collect();
    let o = parse_args(&args);

    let mut out = io::stdout().lock();
    let mut ok = true;
    if o.files.is_empty() {
        ok = fold_file(b"-", o.width, o.bytes, o.spaces, &mut out);
    } else {
        for f in &o.files {
            ok &= fold_file(f, o.width, o.bytes, o.spaces, &mut out);
        }
    }
    let _ = out.flush();

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
