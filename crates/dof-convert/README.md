# dof-convert

Converts keyboard layouts between `.dof` and other formats.

| Format | File | For | Read | Write |
|---|---|---|---|---|
| `dof` | `.dof` | [libdof](https://github.com/O-X-E-Y/libdof) | yes | yes |
| `mana2` or `akl` | `.jsonc` | [mana2](https://codeberg.org/Zakkkk/mana2) and [akl.gg](https://akl.gg), which use the same format | yes | yes |
| `kanata` | `.kbd` | [kanata](https://github.com/jtroo/kanata) | no | yes |

```sh
cargo run -p dof-convert -- example_dofs/opal.dof opal.kbd
cargo run -p dof-convert -- layout.jsonc layout.dof
```

The formats follow from the file names. For files with another extension, use `--from` and `--to` with
the name of the format. An existing output file is only replaced with `-f` or `--force`. No format
supports everything that another one has, so what's missing from the result is listed on stderr.

As a library:

```rust
use dof_convert::{Format, export, import};

let dof = serde_json::from_str(include_str!("../../example_dofs/opal.dof")).unwrap();
let result = export(&dof, Format::Kanata).unwrap();

assert!(result.text.contains("(deflayer main"));
assert!(result.lost.is_empty());

// The name of a layout isn't in the file, so it's empty
let text = export(&dof, Format::Mana2).unwrap().text;
let result = import(&text, Format::Mana2).unwrap();

assert_eq!(result.dof.magic(), dof.magic());
assert!(result.lost.is_empty());
```

## Writing mana2 and akl.gg

- Adaptive swaps are written as magic rules. akl.gg turns those back into swaps. That a longer leading
  text turns off the swaps of a shorter one can't be written.
- Duplicate keys and repeat keys become magic keys, because mana2 doesn't have them. If a letter has a
  key on both hands, the second one is used after letters on the other hand.
- A space key is added on the right thumb if the layout doesn't have one. If there are more, only the
  first is written.
- A character on a hold becomes `(tap hold)`. akl.gg leaves out keys like that completely.
- Layers, dead keys, and keys and holds that don't type a character are left out.

## Reading mana2 and akl.gg

- Rules after which keys trade places or rotate become adaptive swaps.
- A symbol with other rules is replaced by what it does:
  - a repeat key, if it repeats every letter,
  - a second key for a character, if it types that one after every letter, or after every letter on the
    other hand,
  - a magic key otherwise.
- Uppercase letters and everything except letters, digits, space and `.,;:'"/?!-()` count as symbols. Other
  keys keep their character, so their rules are lost if they aren't swaps.
- Leading text has no case in a `.dof`, so rules for after `A` also apply after `a`. If there are rules for
  both, only those for `a` are kept.
- Three rows with each hand on its own line, like in akl.gg and older files, are also read.
- Rows with an offset of 0, 0.25 and 0.75 are put on an `ansi` board, and 0, 0.25 and -0.25 on `iso`.
  Other layouts get a position for each key.
- Thumb keys don't have a position in the file. They start at the space bar, or else below the middle.
- `(tap hold)` becomes a hold, and `$shift` a shift key.
- `<tap other>`, where a key does something else after the other hand, only keeps the tap. Layers are left
  out, just like in mana2 itself.
- Unlike in mana2, a letter can have two keys.
- The layout is named after the file. There's no author, year or link.

## Writing kanata

- The config is for a system that is set to US qwerty.
- Layouts on boards other than ANSI and ISO are put on the letter keys of an ANSI keyboard.
- Empty spots on the main layer keep what's on the keyboard there.
- Dead keys are left out.
- Only time decides whether a key is held, so fast rolls don't become a hold. How long that takes and how
  long one-shot keys wait is at the top of the file. Holding a key right after tapping it repeats the tap.
- Characters that aren't on a US keyboard use kanata's `unicode`, which doesn't work in every
  application, and on Wayland maybe not at all.
- If two keys type the same character, the second one does nothing while the first is still down.

The key names come from `kanata-parser`, and every config is loaded with it before it's returned. That
crate is licensed under LGPL-3.0, unlike the code here.

## Tests

The tests type on exported layouts with kanata itself, which needs libudev on Linux. To also read the
layouts that come with mana2, and load what's written with its own code, which needs Go:

```sh
cargo test -p dof-convert -- --ignored
```
