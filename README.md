# SigmaOS-fold

`fold` — wrap input lines to a given width.

A faithful reimplementation of the GNU `fold` interface:

- Column-mode wrapping with ``, ``, and tab-stop accounting;
  `-b`/`--bytes` counts bytes instead.
- `-s`/`--spaces` breaks at the last blank (space or tab) in the
  pending line, falling back to a hard break.
- `-w`/`--width` plus the GNU digit-suffix options (`-5`, `-12`),
  parsed with `xdectoumax`-identical diagnostics
  (`invalid number of columns`, ERANGE/EOVERFLOW suffixes).
- getopt_long emulation with permutation, unique-prefix long-option
  abbreviation, and GNU-identical usage/version/error output.

Differential-tested byte-for-byte (stdout, stderr, exit code)
against GNU fold 9.4.
## Build & Test

```sh
cargo build
cargo test
```

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
