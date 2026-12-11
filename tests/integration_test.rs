use pretty_assertions::assert_eq;
use sigmaos_fold::{fold_text, FoldOpts};

fn w(s: &str, width: usize) -> String {
    fold_text(
        s,
        &FoldOpts {
            width,
            ..Default::default()
        },
    )
}

#[test]
fn short_line_unchanged() {
    assert_eq!(w("hello\n", 80), "hello\n");
}

#[test]
fn wraps_at_width() {
    assert_eq!(w("abcdefghij\n", 4), "abcd\nefgh\nij\n");
}

#[test]
fn spaces_break() {
    let o = FoldOpts {
        width: 5,
        spaces: true,
        ..Default::default()
    };
    assert_eq!(fold_text("aa bb cc\n", &o), "aa\nbb cc\n");
}
