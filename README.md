# Libdof

The .dof file format is a json compatible format with specified fields describing any keyboard layout,
including some defaults.

It has a set amount of (sometimes `optional*`) fields:

* `name`: name of the layout
* `authors[]*`: authors of the layout
* `year*`: year the layout was created.
* `description*`: string containing a description of the layout.
* `link*`: url to a page with more information about the layout.
* `languages{}*`: the languages the layout is made for with how important each one is, for example `{ "English": 70, "Dutch": 30 }`. It's `{ "English": 100 }` if it isn't specified.

* `layers{}`: specifies all layers on the layout. They're of the form of `name: <layer>` where each layer is an array of rows specified by a string consisting of keys delimited by any amount of whitespace. They work like the following:
    * If the string length is 1, output:
        * An empty key when it's equal to `~`,
        * A transparent key when it's equal to `*`, which refers to the value on the main layer. This is equivalent to `~` when on the main layer,
        * Enter when it's equal to `\n`,
        * Tab when it's equal to `\t`,
        * A character key otherwise.

    * If the string length is more than 1, output:
        * `~` and `*` characters if it contains `\\~` and `\\*` respectively,
        * A special key like shift or space when provided with specific identifiers which can be found at the bottom of the document,
        * A layer key if it leads with an `@`, for example `@altgr`,
        * A magic key or dead key if it leads with an `&`, for example `&mgc`. The label can be specified in either `magic` or `dead`,
        * A one-shot key if it's a `!` followed by `shift`, `ctrl`, `alt`, `meta` (or another identifier for them) or a layer key, for example `!sft` or `!@altgr`. It applies to the next key that is pressed, and works like the normal key while it's held. Other text with a `!` is a word,
        * A word key with its first character removed if it leads with `#`, `\\#`, `\\@` or `\\&`, for example `\\@altgr` would output `@altgr` rather than become an altgr layer key, and `#!sft` would output `!sft`,
        * A word key, which outputs multiple characters at the same time, otherwise.

    * If the string is any of these modifier values:
        * `esc` => `Esc`,
        * `repeat`, `rpt` => `Repeat`,
        * `space`, `spc` => `Space`,
        * `tab`, `tb` => `Tab`,
        * `enter`, `return`, `ret`, `ent`, `rt` => `Enter`,
        * `shift`, `shft`, `sft`, `st` => `Shift`,
        * `caps`, `cps`, `cp` => `Caps`,
        * `ctrl`, `ctl`, `ct` => `Ctrl`,
        * `alt`, `lalt`, `ralt`, `lt` => `Alt`,
        * `meta`, `mta`, `met`, `mt`, `super`, `sup`, `sp` => `Meta`,
        * `menu`, `mnu`, `mn` => `Menu`,
        * `fn` => `Fn`,
        * `backspace`, `bksp`, `bcsp`, `bsp` => `Backspace`,
        * `del` => `Del`

    All layer names are allowed though two are reserved:
    * `main` (mandatory)
    * `shift`
  
    While `main` is mandatory to be filled, `shift` can be elided and will follow qwerty's capitalization scheme when unspecified. Any shape is allowed, but if you use a standard 3x10 shape you may be able to forego specifying a custom finger map and keyboard as well.

* `board`: specifies the keyboard type the layout is made for. Three formats are accepted here:
    * `ansi`, `iso`, `ortho`, `colstag` specify preset boards, which by default place the provided as if they are a standard 3x10 matrix.

    * A relative board, which specifies a keyboard that has horizontal rows, but isn't ortholinear; ansi and iso boards fall into this category. The way they're specified is with an array of strings that contain something like `"k 2k 3"`, where `k` is a key of 1x1, `<number>k` is a key with a width of `number`, and simply a number specifies empty space, used for split ortho boards for example.

    * A full specification. They're specified as an array of arrays, containing each key as a string. Each string contains 2 to four numbers specified by whitespace: `"1 2.5"` specifies `(x, y) = (1, 2.5)`, where further numbers specify the width and height respectively.

* `anchor[]*`: Specifies where on the physical board the actual layers 'anchor' on. For example, if you wanted to place a 3x10 matrix on an `ansi` or `iso` board, the anchor is one from the left, and one from the top so `[1, 1]`. The one from the left goes first. If it isn't specified, the anchor is `[1, 1]` for `ansi` and `iso` and `[0, 0]` for every other board. The board needs to have a key for every key of the layout.

* `fingering`: specifies which finger presses which key. For known boards (`iso`, `ansi` etc) you can specify a known name:
    * `board: "ansi"` where the main layer shape starts at qwerty `q`, allowed fingerings are `traditional`, `standard`, `angle`
    * `board: "iso"` where the main layer shape starts at qwerty `q` and the bottom row includes the iso key, allowed fingerings are `traditional`, `standard`, `angle`
    * `board: "ortho"`, `board: "colstag"`, allowed fingerings are `traditional`, `standard`

    If you use a custom keyboard, you can specify fingering the same way you would a layer, but with fingers. Layer and fingering shapes should match though, as it will error otherwise.
    * `LP` or `0`: left pinky
    * `LR` or `1`: left ring
    * `LM` or `2`: left middle
    * `LI` or `3`: left index
    * `LT` or `4`: left thumb
    * `RT` or `5`: right thumb
    * `RI` or `6`: right index
    * `RM` or `7`: right middle
    * `RR` or `8`: right ring
    * `RP` or `9`: right pinky

* `combos{}`: Allows you to specify combos on a layer by layer basis. This works the same as with `layers`, except you now specify an array of combos. Say you specified `"k k-2": "rpt"` for the `main` layer, this means that if you pressed the first (starting top-left) and second `k` together, they output the repeat key. Index `0` and `1` are equivalent here, and do not have to be specified.

* `hold{}*`: Allows you to specify what keys do while they're held, on a layer by layer basis. This works the same as with `layers`, and has to have the same shape. For example, `"main": ["mt alt ctl sft ~"]` puts modifiers on the first four keys of that row.
    * `~` means that the key does nothing special when it's held.
    * `*` means that it does the same as on the `main` layer, so it can't be used on `main` itself.
    * Characters, special keys and layer keys can be used on a hold. Words, repeat keys, magic keys, dead keys and one-shot keys can't, but they can have a hold themselves.
    * If a layer isn't specified, its `*` keys have the same hold as on the `main` layer and other keys have none.
    * The `shift` layer can't be specified. Holds on `main` also work while shift is held.
    * Magic rules, adaptive swaps and dead keys see a tap as if the key had no hold. A character on a hold is text like any other, so rules can apply after it, but they don't change the character itself.
    * How long a key has to be held is not specified.
    * When an analyzer swaps two keys, characters on a hold should move along with their key and everything else should stay in place.

* `magic{}`: Allows you to specify magic key(s) for the layout. Every magic key has a label, which has a map inside. You can then specify rules as being `"leading": "output after magic press"`. The case of the leading text should be ignored, so a rule for `a` also applies after `A`.

* `adaptive{}*`: Allows you to specify adaptive swaps, where keys temporarily trade places after certain output. Rules look like `"leading": ["swap", "another swap"]`, where each swap consists of keys delimited by whitespace, written the same way as in `layers`. Say you specified `"u": ["e o"]`, this means that after a `u`, the `e` key outputs `o` and the `o` key outputs `e`, so you type `guest` by pressing `guost`.
    * The leading text is compared to the text that was just output rather than to the keys that were pressed, so output from a magic key or another swap counts too. It can be longer than one character. If multiple rules match, only the one with the longest leading text applies.
    * The leading text must be lowercase and also matches capitals, so a rule for `j` applies after `J` too. Characters without a lowercase form only match themselves: a rule for `'` doesn't apply after `"`.
    * Two keys trade places, three or more rotate: with `"a b c"`, pressing `a` outputs `b`, `b` outputs `c` and `c` outputs `a`.
    * A swap lasts for one key press and only applies to the `main` layer, so nothing swaps while shift is held. The same goes for the key after a one-shot shift.
    * Every key in a swap must output a single character and be on the `main` layer exactly once. A key can only be used once per leading text.

* `dead{}*`: Allows you to specify dead keys, which output nothing themselves but change what the next key outputs. Like a magic key, every dead key has a label, which has a map inside. Rules look like `"trigger": "output"`, written the same way as keys in `layers`. Say you specified `"acc": { "e": "è", "n": "&grave" }` and `"grave": { "e": "ê" }`, this means that `&acc` followed by `e` outputs `è`.
    * The trigger is what the next key outputs on the `main` layer. It's either a lowercase character, which has to be on there at least once, or space, which doesn't have to be.
    * The output is a character, a word, or `&label` for another dead key. In the example, pressing `&acc` and then `n` outputs nothing and makes `grave` the active dead key, so `&acc`, `n`, `e` outputs `ê`. `&grave` doesn't have to be on the layout itself. Dead keys can't lead back to themselves.
    * If the next key is a letter and shift is held, the output is uppercased if that gives a single character, so `&acc` followed by `E` outputs `È`. Otherwise it stays the same.
    * Magic rules and adaptive swaps don't apply to the key press after a dead key.
    * What happens when the next key doesn't have a rule is not specified.
    * A label can't be used for both a magic key and a dead key.

For all of these, it might be worth it to check out the [example dofs](https://github.com/O-X-E-Y/libdof/tree/main/example_dofs).
