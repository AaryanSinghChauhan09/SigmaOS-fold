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
    for raw_line in text.split('\n') {
        // each split piece is a line without '\n'; last piece may be partial
        wrap_line(raw_line, opts, &mut out);
        out.push('\n');
    }
    // split produces trailing empty for text ending in \n — remove one extra newline
    if text.ends_with('\n') {
        out.pop();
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
