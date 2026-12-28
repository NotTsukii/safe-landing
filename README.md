# safe-landing

Your app received a file. The sender chose its name. This puts the file in a folder without trusting
that name.

```rust
let path = safe_landing::place("tmp/upload-1".as_ref(), "Downloads".as_ref(), "../CON.txt")?;
// Downloads/_CON.txt
```

`place` does four things:

1. **Cleans the name.** No path, no hidden file, no Windows device (`CON`, `LPT1`), no invisible
   character that disguises an extension: `photo<U+202E>gpj.exe`, which some programs display as
   `photoexe.jpg`, becomes `photo_gpj.exe`. The list of invisible characters comes from Unicode, and
   those that hold an emoji or a Persian word together stay. No dash in front, which `rm *` would read
   as an option: `-r` becomes `_r`. Same result on every system.
2. **Replaces nothing.** If the name is taken, even by a folder or a broken link, the file becomes
   `photo (1).jpg`.
3. **Shows only complete files.** The file appears in one step.
4. **Marks it as downloaded** on macOS and Windows, so the system checks it before opening it.

`clean_name` is there too, if you only need the first part.

## Use

Not on crates.io:

```toml
safe-landing = { git = "https://github.com/NotTsukii/safe-landing" }
```

Write the file somewhere on the same disk first, then call `place`. See
[`examples/receive.rs`](examples/receive.rs).

## Limits

- The list of dangerous names can never be complete: another program may give a meaning to a name that
  passes here. It is the price of names that people can still read. If nobody needs to read them, store
  the file under a random name (a UUID) and keep the original name elsewhere.
- The original name cannot be found again from the clean one.
- One file at a time, no folders.
- The temporary file must be on the same disk as the destination.
- `.env` becomes `env`: nothing that arrives is hidden.
- The flags of England, Scotland and Wales lose their pattern: it is written with invisible characters.
- Letters that look alike (Latin `a`, Cyrillic `а`) are not detected.
- Some disks cannot move a file without replacing (some external drives). There it takes two steps: a
  crash in between leaves an empty file, and a program writing to that empty file at that instant
  loses what it wrote.
- The content is not checked. This is not an antivirus.
- Linux has no "downloaded" mark that programs agree on, so there is none.

## Tests

`cargo test` tries every Unicode character in 8 positions, every mix of up to 5 of 15 traps,
every length around the cut, and every combination of what can already have the first three names. That
is a lot of cases, not a proof, and nobody independent has reviewed it.

## Similar

[`win-safe-filename`](https://crates.io/crates/win-safe-filename) cleans names and creates a new file
under a free one. [`tempfile`](https://crates.io/crates/tempfile) moves a finished file without
replacing. If you only need one of these, use them.

Small project, shared as it is, without promise of support. Public domain ([Unlicense](LICENSE)).
