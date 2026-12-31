# Tap-hold and one-shot keys

Status: built, except for what depends on others: QMK, and the change in oxeylyzer.

## Goal

A `.dof` can say that a key does something else when it's held, and that a modifier or layer applies to
just the next key. For analyzing a layout this changes nothing. It's there so that a conversion doesn't
lose it: kanata, ZMK and QMK all have both, and mana2 has letters on a hold.

The limit for this and for what comes after it: **a `.dof` gets what kanata, ZMK and QMK have in common.**
How long a hold takes and the different ways to decide on one are up to the person typing, so those stay
in their own config.

## Format

```json
"layers": {
    "main": [
        "b f &mgc p w  ' . u o y",
        "n s t d g  k r e a i",
        "q v c m x  l h , z j",
        "~ ~ !sft spc ~ ~"
    ],
    "nav": ["..."]
},
"hold": {
    "main": [
        "~ ~ ~ ~ ~  ~ ~ ~ ~ ~",
        "mt alt ctl sft ~  ~ sft ctl alt mt",
        "~ ~ ~ ~ ~  ~ ~ ~ ~ ~",
        "~ ~ ~ @nav ~ ~"
    ]
}
```

This has home row mods, `nav` while space is held, and a one-shot shift on a thumb.

### `hold{}*`

What keys do while they're held, for each layer. Written like `layers`, and with the same shape.

- **`~`:** nothing special, the key does the same as without `hold`.
- **A character, a special key or `@layer`:** does that instead when held.
- **`*`:** the same as on the main layer. It can't be used on `main`.
- **A layer that isn't in `hold`:** keys that are `*` on that layer keep their hold from `main`, and other
  keys don't have one.
- **`shift` can't be in `hold`.** Holds from `main` also work while shift is held.

Not allowed on a hold: words, `rpt`, magic keys, dead keys and one-shot keys. All of those can have a hold
themselves.

Rules see a tap as if the key had no hold. A character on a hold is text like any other, so rules can
apply after it, but no rule changes the character itself.

### One-shot keys

A `!` in front of `sft`, `ctl`, `alt`, `mt` (or another name for them) or `@layer`. It applies to the next
key that is *pressed*, and works like the normal key while it's held. Apart from that, a one-shot shift is
the same as holding shift: the shift layer applies and nothing swaps.

Other text that starts with `!` stays what it is now, so `!` and `!=` still work. The word `!sft` is written
as `#!sft`.

### Why like this

- **`hold` is separate, instead of `n/mt` inside `layers`.** Every program that reads `layers` keeps working
  without changes, and libdof 0.27 ignores a `hold` that it doesn't know (tested).
- **It's a grid, instead of `"n": "mt"` like in `combos`.** Home row mods belong to a place and not to a
  letter. A grid also needs no `e-2` for a letter that's on the layout twice.
- **`!sft` is in `layers`**, because it's what the key does and not something extra. libdof 0.27 reads it as
  a word.

## Swapping keys

When two letters swap, characters on a hold move with their letter. Modifiers, layers and other keys stay
where they are.

These can get in each other's way: a character on a hold can't move to a key that has a modifier. Then
`Dof::swap` returns an error and changes nothing.

## Changes

### libdof

- `Key::OneShot(OneShot)`, with `Shift`, `Ctrl`, `Alt`, `Meta` and `Layer { label }`. On the shift layer it
  becomes `*`, like special keys.
- `Dof::hold(layer, pos) -> Option<&Key>`, which applies the rules for `*` and missing layers, and
  `Dof::holds()` for the grids themselves.
- A `hold` field on `DofInternal` and `DofIntermediate`.
- Errors for an unknown layer, the wrong shape, `shift` in `hold`, and keys that aren't allowed on a hold.
  `@layer` has to exist, also in `hold` and behind a `!`.
- A bug fix: words lost their `#` when they were written. `#@x` was saved as `@x`, which is a layer key the
  next time it's loaded. `#!sft` would have had the same problem.
- The same in `libdof-wasm`, and in the readme.

A new kind of `Key` breaks code that matches on all of them, so this is 0.28.

### dof-convert

| | Hold | One-shot |
|---|---|---|
| kanata | `tap-hold` | `one-shot` |
| ZMK | `hold-tap` with `tap-preferred` | `&sk` and `&sl` with `quick-release` |
| QMK | `MT` and `LT` | `OSM` and `OSL` |
| mana2 | `(tap hold)`, single characters only | lost, a one-shot shift becomes nothing |

akl.gg uses the format of mana2, but leaves out keys with a hold completely. That's reported as lost.

- Only time decides whether it's a hold. All three can do that, and a fast roll never becomes a hold.
- Times are 200 ms for a hold and 1000 ms for one-shot. They're in one place in each file, so they're easy
  to change.
- ZMK needs `quick-release`. Without it shift is down until the next key is *released*, so the second
  letter of a fast roll becomes a capital as well.
- QMK's `MT` and `LT` can only tap basic keycodes. Magic keys and swaps get an unused one, like F13, and the
  module replaces it. The module also has to look at `get_oneshot_mods()`, before it sends the key.

### oxeylyzer

- Reads a one-shot shift as shift. Otherwise it would be an unknown key.
- Ignores `hold`. A letter that's *only* on a hold isn't on the layout, as far as it knows.
- Saving a layout loses `hold`, the same as layers and combos now. Keeping all three is separate work.

## What was tested

Opal with its magic key and swaps, home row mods and a one-shot shift, typed at random with fast rolls.
kanata also got a second layout, with its own shift layer. These files were made by hand from an exported layout.

| | Result |
|---|---|
| kanata | 31,532 characters with a held or one-shot shift, and 2,881 with rolls after one-shot: all correct |
| QMK | 10,782 characters: all correct |
| ZMK | 5,507 characters with one-shot: all correct |
| ZMK, shift held with a home row key | 4 of 2,636 missing |

The 4 missing are all a magic key right after pressing shift. That's the known limit of
`zmk-adaptive-key`, which only remembers one key and shift is one too. A one-shot shift has it as well, so
those were left out of the 5,507.

In kanata, a character on a hold, a layer on a hold, a one-shot layer and a one-shot shift with a layer on
its hold were tried once each.

Combos on keys with a hold work in kanata too, and the ZMK writer has been tested with those and with
layers since then. Not tried yet: layers in QMK, and real hardware.

## Tests

- **libdof:** reading and writing gives the same layout, each error, each kind of swap, and words that look
  like another key.
- **Writers:** the same random typing as now, with holds and one-shot keys in the layouts.
- **oxeylyzer:** a layout scores the same with and without `hold`, and with `sft` and `!sft`.

## Order

1. libdof, `libdof-wasm` and the readme.
2. The kanata and mana2 writers.
3. The one line in oxeylyzer, when it moves to libdof 0.28.

ZMK, QMK and the readers are part of [any-to-any](../crates/dof-convert/docs/any-to-any.md). QMK and the
readers wait for that.
