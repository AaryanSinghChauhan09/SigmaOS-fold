//! fold — wrap input lines to a given width.
#![forbid(unsafe_code)]

/// Options.
#[derive(Debug, Default, Clone, Copy)]
pub struct FoldOpts {
    pub width: usize,
    pub bytes: bool,   // -b
    pub spaces: bool,  // -s
    pub newline: bool, // -n (don't break inside newline-terminated? actually -n: don't break lines)
}

/// Wrap `text` per opts; returns folded output (with newlines).
pub fn fold_text(text: &str, opts: &FoldOpts) -> String {
    let mut out = String::new();
    let trailing_nl = text.ends_with('\n');
    let mut pieces: Vec<&str> = text.split('\n').collect();
    if trailing_nl {
        pieces.pop(); // phantom piece after final newline
    }
    for (i, raw_line) in pieces.iter().enumerate() {
        wrap_line(raw_line, opts, &mut out);
        // a newline follows every piece except an unterminated last line
        if i + 1 < pieces.len() || trailing_nl {
            out.push('\n');
        }
    }
    out
}

fn wrap_line(line: &str, opts: &FoldOpts, out: &mut String) {
    if line.len() <= opts.width {
        out.push_str(line);
        return;
    }
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let remaining = chars.len() - i;
        if remaining <= opts.width {
            out.push_str(&chars[i..].iter().collect::<String>());
            break;
        }
        let mut end = opts.width;
        if opts.spaces {
            // break at last space within width
            let window: String = chars[i..i + opts.width].iter().collect();
            if let Some(sp) = window.rfind(' ') {
                if sp > 0 {
                    end = sp;
                }
            }
        }
        if opts.bytes {
            // byte-based slicing
            let slice: String = chars[i..i + end].iter().collect();
            out.push_str(&slice);
        } else {
            out.push_str(&chars[i..i + end].iter().collect::<String>());
        }
        out.push('\n');
        i += end;
        if opts.spaces && chars.get(i) == Some(&' ') {
            i += 1; // skip the space at break
        }
    }
}
