# Any-to-any conversion

Status: the reader for mana2 and akl.gg and the writers for mana2, kanata and ZMK are built, the rest is a
spec.

## Goal

`dof-convert <from> <to>`, for any pair of formats, with `.dof` in the middle. Every format gets a
reader (to `.dof`) and/or a writer (from `.dof`), so a new format is one or two pieces of work and not
one for every other format.

| Format | Read | Write |
|---|---|---|
| `.dof` | libdof | libdof |
| mana2, akl.gg | done | done |
| kanata | new, by pressing the keys | done |
| ZMK | new, from the keymap | done |
| QMK | new, layers only | new, proven |

Not a goal: keeping what isn't about the layout, like RGB, encoders, bluetooth keys, comments and
macros that do something other than typing.

## Principles

1. **The real program decides.** Names, validation and behaviour come from the target's own code. What
   can't be a dependency is called or tested against, not copied.
2. **Nothing disappears silently.** Readers and writers both return a list of what was lost. A conversion
   shows both lists.
3. **Compare what is typed.** The test for a reader and a writer is random typing that gives the same
   text as the `.dof`, not a comparison of files.

## What the experiments showed

All with an Opal layout with magic keys and adaptive swaps.

| Experiment | Result |
|---|---|
| QMK: `keymap.json` + generated community module, no `keymap.c` | builds for a Ferris Sweep, with a combo |
| The same module in QMK's own test suite | 16,121 random characters, all correct |
| Size of that module on AVR | 1,318 bytes, of 28,672 |
| ZMK: generated keymap + unmodified `zmk-adaptive-key`, in `native_sim` | 5,380 random characters, all correct |
| The same, also pressing shift right before the magic key | 3 of 2,687 missing |
| ZMK: exported by the writer, 5 layouts with everything below except other characters | 53,640 random characters, all correct |
| The same for a Corne with a nice!nano | builds |
| Reading a hand-written kanata config by pressing all pairs of keys | all rules and swaps found, in 2.3 s |

Not tried yet: longer contexts, multi-character output and dead keys on QMK, Unicode on both, and real
hardware.

## Writers

### ZMK

Built. Output: a `.keymap`. The lines to add to `west.yml` are in a comment at the top, and the `.conf` file
can stay as it is.

| `.dof` | ZMK |
|---|---|
| layers, special keys | `&kp`, `&mo`, `&key_repeat`, `&trans`, `&none` |
| magic keys | `zmk,behavior-adaptive-key`, one trigger per rule, default `&none` |
| adaptive swaps | the same, inside a mod-morph so that nothing swaps while shift is held |
| rules after a symbol | `strict-modifiers`, otherwise `'` also matches `"` |
| shift layer | mod-morph. Rules after a symbol that loses its shift need a spare code too |
| combos | `zmk,combos`, by position |
| words, long magic output | macros |
| dead keys | `dead-keys` with spare codes. In a chain the second one is sent, so they're codes that no OS uses, like LANG6 |
| other characters | not built: `zmk-unicode`, which needs an input mode for the OS |

Lost:
- Contexts of more than one character. The module remembers one keycode.
- Rules after a Unicode character. What's remembered is the last key of the input sequence.
- A magic key right after pressing shift, because shift replaces what's remembered. It cancels a dead key.

The module says to use the same version as ZMK itself, so the comment says that too. Only the `main` branch
of both is tested.

### QMK

Output: `keymap.json` and a community module. The module has a fixed part and a generated table.

| `.dof` | QMK |
|---|---|
| layers, special keys | `layers` in `keymap.json` |
| magic, swaps, shift layer, dead keys, words | the module |
| combos | `key_combos` in the module's `introspection.h` |
| other characters | `UC()` and an input mode for the OS |

QMK's own Repeat Key also remembers just one key, so the module keeps a history of what was typed. Then
longer contexts and dead keys are possible, unlike on ZMK. The fixed part is in the appendix.

Limits:
- Combos match keycodes and not positions, so duplicate keys need a keycode of their own.
- QMK Configurator doesn't support modules. The firmware has to be built locally or with GitHub Actions.
- A keymap that sets its own `key_combos` can't be used together with a module that does.

QMK is GPL-2.0. Generated files that only use its API don't put its code in this repository.

### Boards

A `.dof` says where its keys are, but firmware wants a list in the order of one keyboard. So both writers
need `--board`:
- **QMK:** the JSON of `qmk info -kb <keyboard> -f json`, or an `info.json`. It has x and y for each key.
- **ZMK:** a `zmk,physical-layout` file, which has them too. Some boards don't have one, and then the
  keys stay in the order of the layout.

Keys are matched per hand, by row and finger, then by x. Matching on exact coordinates isn't enough,
since a layout for ANSI has to work on a split keyboard. Keys that don't fit are lost, and keys of the
board that the layout doesn't mention are `&none` or `KC_NO`. Both are listed.

## Readers

### mana2 and akl.gg

Built, see the [readme](../README.md#reading-mana2-and-aklgg). It's JSON, with the structs of the writer.
- Two rules that are each other's opposite become an adaptive swap, like akl.gg does. Three or more keys
  can also rotate.
- A key with only `x → xx` rules becomes a repeat key, if it has one for every letter.
- A symbol that always types the same letter becomes a second key for that letter.
- Other symbols with rules become magic keys. A letter with a rule that isn't a swap stays a letter,
  because a magic key doesn't type anything by itself.
- Row stagger 0, 0.25, 0.75 becomes `ansi`, and 0, 0.25, -0.25 `iso`. Others become explicit positions.
- The name is the file name. The format has no author, year or link.

Skip magic of akl.gg isn't in the file as rules, only in a comment, so it can't be read.

### kanata

The syntax can do anything: templates, aliases, `fork`, nested `switch`. So don't interpret it, press the
keys in the `kanata` crate and look at what is typed:
1. Every key by itself, with and without shift, on every layer.
2. Every pair of keys, with a neutral key in between pairs. A different result than the two keys
   separately is a rule.
3. Three keys, only where a pair suggests it or if asked. All of them takes about 45 times longer.

Rules are then sorted into swaps, repeat, magic and duplicates, with the code of the mana2 reader. Layers
and combos come from the parsed config. Holding each key longer than its timeout finds tap-hold. What
else depends on timing is reported.

The simulator needs libudev on Linux and is LGPL-3.0, so this is an optional feature of the crate.

### ZMK

The rules are declarative, so reading them is enough: layers, combos, mod-morph and adaptive-key.
The file has to go through a C preprocessor first. `tree-sitter-devicetree` is a Rust parser for the
rest. [keymap-drawer](https://github.com/caksoylar/keymap-drawer) (MIT, Python) does this already, and is
a good reference for what occurs in real keymaps.

### QMK

`keymap.json` can be read directly, and `qmk c2json` makes one from most `keymap.c` files. That's only the
layers. Rules are C code and can't be read, except those in a module from this writer.

## What a `.dof` can't hold

A `.dof` gets what kanata, ZMK and QMK have in common, and nothing that only one of them has. Tap-hold and
one-shot keys have [their own spec](../../../docs/tap-hold.md).

These exist in several of the formats and stay out, so `X → Y` loses them even if both have them:

| | In | Instead |
|---|---|---|
| timing, and other ways to decide on a hold | kanata, ZMK, QMK | the defaults of the writer |
| skip magic (ignores the last character) | akl.gg | write out as rules of two characters |

## Interface

```
dof-convert <INPUT> <OUTPUT> [--from FORMAT] [--to FORMAT] [--board FILE]
```

Formats follow from the file names: `.dof`, `.jsonc`, `.kbd`, `.keymap`, and `.json` for QMK. This is
built, except for the formats that aren't there yet. Only ZMK has `--board`.

```rust
pub fn import(text: &str, format: Format, options: &Options) -> Result<Import, Error>; // dof + lost
pub fn export(dof: &Dof, format: Format, options: &Options) -> Result<Export, Error>; // files + lost
```

`Export` gets a list of files instead of one text when QMK is built, because that needs more than one.

## Tests

- **Writers:** random typing in kanata's simulator, QMK's test suite and ZMK's `native_sim`.
- **Readers:** `.dof` → format → `.dof` types the same, apart from what's listed as lost.
- **Real files:** the layouts that come with mana2, and a few public kanata and ZMK configs.

QMK needs gcc and the `qmk` CLI. ZMK needs `west`, a workspace of about 3 GB and gcc, but no Zephyr SDK.
Both are too heavy for every push. The test for ZMK is only run by hand.

## Order

1. mana2 reader and ZMK writer, which gives akl.gg → ZMK (built).
2. QMK writer, sharing the board matching.
3. kanata reader.
4. ZMK reader, then QMK layers.

## To decide

1. Should the fixed part of the QMK module be in each export, or in a repository that people add? In each
   export is simpler to use. A repository is easier to fix afterwards.
2. Is one character of context enough for ZMK, or is a module of our own worth it?

## Appendix: the QMK module that was tested

`rules.h` is generated: `dof_defaults` has each special key with what it normally types, and `dof_rules`
has the key, the text before it and the output. Tap-hold and one-shot keys need a few changes, which are
in [their spec](../../../docs/tap-hold.md).

```c
#ifdef COMMUNITY_MODULES_ENABLE
#    include QMK_KEYBOARD_H
#else
#    include "quantum.h"
bool process_record_dof_kb(uint16_t keycode, keyrecord_t *record);
#endif
#include "rules.h"

#ifdef COMMUNITY_MODULES_ENABLE
ASSERT_COMMUNITY_MODULES_MIN_API_VERSION(1, 0, 0);
#endif

static uint16_t history[LEAD_LENGTH];
static uint16_t held[ARRAY_SIZE(dof_defaults)];

static bool is_letter(uint16_t key) {
    return key >= KC_A && key <= KC_Z;
}

static void remember(uint16_t key) {
    // Letters match in both cases, symbols are different characters with shift
    if ((get_mods() & MOD_MASK_SHIFT) && !is_letter(key) && key != KC_SPC) {
        key = S(key);
    }
    for (uint8_t i = LEAD_LENGTH - 1; i > 0; i--) {
        history[i] = history[i - 1];
    }
    history[0] = key;
}

static uint16_t output_of(uint16_t key, uint16_t plain) {
    // Nothing swaps while shift is held, but magic keys still work
    if (plain != KC_NO && (get_mods() & MOD_MASK_SHIFT)) {
        return plain;
    }
    for (uint16_t i = 0; i < ARRAY_SIZE(dof_rules); i++) {
        dof_rule_t rule;
        memcpy_P(&rule, &dof_rules[i], sizeof(rule));
        bool matches = rule.key == key;
        for (uint8_t j = 0; j < LEAD_LENGTH && matches; j++) {
            matches = rule.lead[j] == KC_NO || rule.lead[j] == history[j];
        }
        if (matches) {
            return rule.output;
        }
    }
    return plain;
}

bool process_record_dof(uint16_t keycode, keyrecord_t *record) {
    if (!process_record_dof_kb(keycode, record)) {
        return false;
    }

    for (uint8_t i = 0; i < ARRAY_SIZE(dof_defaults); i++) {
        if (pgm_read_word(&dof_defaults[i][0]) == keycode) {
            if (record->event.pressed) {
                held[i] = output_of(keycode, pgm_read_word(&dof_defaults[i][1]));
                if (held[i] != KC_NO) {
                    register_code16(held[i]);
                    remember(held[i]);
                }
            } else {
                unregister_code16(held[i]);
            }
            return false;
        }
    }

    if (record->event.pressed && IS_BASIC_KEYCODE(keycode)) {
        remember(keycode);
    }
    return true;
}
```
