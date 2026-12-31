# dof-convert

Converts `.dof` keyboard layouts to other formats.

| Format | File | For |
|---|---|---|
| `mana2` or `akl` | `.jsonc` | [mana2](https://codeberg.org/Zakkkk/mana2) and [akl.gg](https://akl.gg), which use the same format |
| `kanata` | `.kbd` | [kanata](https://github.com/jtroo/kanata) |

```sh
cargo run -p dof-convert -- kanata example_dofs/opal.dof opal.kbd
```

Without an output file, the result is printed. No format supports everything that a `.dof` can have,
so what's missing from the result is listed on stderr.

As a library:

```rust
use dof_convert::{Format, export};

let dof = serde_json::from_str(include_str!("../../example_dofs/opal.dof")).unwrap();
let result = export(&dof, Format::Kanata).unwrap();

assert!(result.text.contains("(deflayer main"));
assert!(result.lost.is_empty());
```

## mana2 and akl.gg

- Adaptive swaps are written as magic rules. akl.gg turns those back into swaps.
- Duplicate keys and repeat keys become magic keys, because mana2 doesn't have them. If a letter has a
  key on both hands, the second one is used after letters on the other hand.
- A space key is added on the right thumb if the layout doesn't have one.
- A character on a hold becomes `(tap hold)`. akl.gg leaves out keys like that completely.
- Layers, dead keys, and keys and holds that don't type a character are left out.

## kanata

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

The tests type on exported layouts with kanata itself, which needs libudev on Linux. To also load
layouts with mana2's own code, which needs Go:

```sh
cargo test -p dof-convert -- --ignored
```
