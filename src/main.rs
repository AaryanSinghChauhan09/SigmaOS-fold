#![forbid(unsafe_code)]
use sigmaos_fold::{fold_text, FoldOpts};
use std::env;
use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "--version") {
        println!("Usage: fold [OPTION]... [FILE]...\n\nWrap input lines in each FILE, writing to standard output.\n\n  -b, --bytes         count bytes rather than columns\n  -s, --spaces        break at spaces\n  -w, --width=WIDTH   use WIDTH columns instead of 80\n      --help        display this help and exit\n      --version     output version information and exit");
        return ExitCode::SUCCESS;
    }
    let mut o = FoldOpts {
        width: 80,
        ..Default::default()
    };
    let mut files: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].clone();
        match a.as_str() {
            "-b" | "--bytes" => o.bytes = true,
            "-s" | "--spaces" => o.spaces = true,
            "-w" | "--width" => {
                i += 1;
                if i < args.len() {
                    o.width = args[i].parse().unwrap_or(80);
                } else {
                    eprintln!("fold: option requires an argument -- 'w'");
                    eprintln!("Try 'fold --help' for more information.");
                    return ExitCode::from(1);
                }
            }
            s if s.starts_with("--width=") => o.width = s[8..].parse().unwrap_or(80),
            s if s.starts_with("-w") && s.len() > 2 => o.width = s[2..].parse().unwrap_or(80),
            s if s.starts_with('-') && s.len() > 1 => {
                eprintln!("fold: invalid option -- '{}'", &s[1..2]);
                eprintln!("Try 'fold --help' for more information.");
                return ExitCode::from(1);
            }
            _ => files.push(a),
        }
        i += 1;
    }
    if files.is_empty() {
        files.push("-".to_string());
    }
    for f in &files {
        let data = if f == "-" {
            let mut s = Vec::new();
            io::stdin().read_to_end(&mut s).unwrap_or(0);
            s
        } else {
            match File::open(f).and_then(|mut x| {
                let mut v = Vec::new();
                x.read_to_end(&mut v)?;
                Ok(v)
            }) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("fold: {f}: {e}");
                    return ExitCode::from(1);
                }
            }
        };
        print!("{}", fold_text(&String::from_utf8_lossy(&data), &o));
    }
    ExitCode::SUCCESS
}
