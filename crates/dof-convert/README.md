# dof-convert

Converts `.dof` keyboard layouts to other formats.

| Format | File | For |
|---|---|---|
| `mana2` or `akl` | `.jsonc` | [mana2](https://codeberg.org/Zakkkk/mana2) and [akl.gg](https://akl.gg), which use the same format |
| `kanata` | `.kbd` | [kanata](https://github.com/jtroo/kanata) |
| `zmk` | `.keymap` | [ZMK](https://zmk.dev) with [zmk-adaptive-key](https://github.com/urob/zmk-adaptive-key) |

```sh
cargo run -p dof-convert -- kanata example_dofs/opal.dof opal.kbd
cargo run -p dof-convert -- zmk example_dofs/opal.dof corne.keymap --board 6column.dtsi
```

Without an output file, the result is printed. No format supports everything that a `.dof` can have,
so what's missing from the result is listed on stderr.

As a library:

```rust
use dof_convert::{Format, Options, export};

let dof = serde_json::from_str(include_str!("../../example_dofs/opal.dof")).unwrap();
let result = export(&dof, Format::Kanata, &Options::default()).unwrap();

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

## ZMK

- The keymap is for a system that is set to US qwerty.
- Magic keys, adaptive swaps and dead keys need the module zmk-adaptive-key. What to add to `west.yml`
  is at the top of the file. Both ZMK and the module have to be on `main`, and not on `v0.3` like in ZMK's
  template: keys can get stuck with that version of the module. Nothing has to change in the `.conf` file.
- `--board` is a devicetree file with one `zmk,physical-layout`. ZMK has them in
  [`app/dts/layouts`](https://github.com/zmkfirmware/zmk/tree/main/app/dts/layouts), and some in the
  folder of the keyboard. If the keyboard has more than one, like a Corne, the one you use also has to be
  chosen. How to do that is at the top of the keymap. Without `--board`, the keys are in the order of the
  layout, so you have to put them in the order of your keyboard yourself.
- Keys go to the same row and finger on the keyboard, starting at the bottom row. The bottom row of an
  angle mod is put back in order. Thumb keys start at the inside. A keyboard with staggered rows only works
  for letters that have the same stagger, like `ansi`.
- Rules only work after a single character, because only the last key is remembered. Shift is a key too, so
  a magic key does nothing right after pressing shift, and a dead key is cancelled by it.
- Characters that aren't on a US keyboard are left out, and so are words of more than 16 characters.
- Two layers can't both lead to each other. ZMK uses the layer with the highest number if more than one is
  active.
- Only time decides whether a key is held, like for kanata. All times are at the top of the file.
- If a symbol on the shift layer doesn't need shift, keys that are pressed while it's down may not get shift
  either.

## Tests

The tests type on exported layouts with kanata itself, which needs libudev on Linux. To also load
layouts with mana2's own code, which needs Go:

```sh
cargo test -p dof-convert --test mana2 -- --ignored
```

And to type on layouts with ZMK itself, which takes about a minute:

```sh
ZMK_WORKSPACE=<folder> cargo test -p dof-convert --test zmk -- --ignored
```

This needs a west workspace of about 3 GB. Make a folder with a `config/west.yml` that has ZMK and
zmk-adaptive-key, like in the [readme of that module](https://github.com/urob/zmk-adaptive-key#usage) but
with `main` for both, and run `west init -l config` and `west update` in it. Then set `ZEPHYR_BASE` to its
`zephyr` folder and `ZEPHYR_TOOLCHAIN_VARIANT` to `host`. The Zephyr SDK isn't needed, but gcc has to be
able to make 32-bit programs.
