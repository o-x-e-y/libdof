# libdof

WebAssembly/npm build of [libdof](https://github.com/O-X-E-Y/libdof) — a parser and validator for the `.dof` keyboard layout format.

## Installation

```
npm install libdof
```

## Usage

```js
import { Dof, DofIntermediate } from "libdof";

const dof = new Dof(dofJsonString); // throws on invalid input

console.log(dof.name());        // string
console.log(dof.authors());     // string[]
console.log(dof.year());        // number | undefined
console.log(dof.description()); // string | undefined
console.log(dof.link());        // string | undefined
console.log(dof.languages());   // Language[] — { language, weight }
console.log(dof.form_factor()); // "ansi" | "iso" | "ortho" | "colstag", or "" for a custom board
```

The package is made for a bundler that can import `.wasm` files. Some need a plugin for that, like
`vite-plugin-wasm` for Vite.

### Layers

```js
const main = dof.main_layer();   // Layer
const shift = dof.shift_layer(); // Layer
const sym = dof.layer("sym");    // Layer | undefined

// Layer methods
main.rows();        // { kind, value }[][] — all rows, as plain objects
main.keys();        // Key[] — all keys in row-major order
main.shape();       // Uint32Array — keys per row
main.row_count();   // number
main.get_key(0, 4); // Key | undefined
main.set_key(0, 4, "a"); // mutates, throws on invalid pos

// dof.layers() returns a Map<string, string[]> with the rows of all layers, written like in a .dof
```

### Key types

```js
// Both magic keys and dead keys have the kind "Magic"
key.kind             // "Char" | "Word" | "Special" | "Layer" | "Magic" | "OneShot" | "Empty" | "Transparent"
key.value            // string — how it's written in a .dof, like "a", "sft" or "@sym"

// Keys in rows(), rules(), combos() and dead_sequences() are plain objects with only the two above
key.is_char()        // boolean
key.is_word()        // boolean
key.is_empty()       // boolean
key.is_transparent() // boolean
key.is_layer()       // boolean
key.is_magic()       // boolean
key.is_one_shot()    // boolean

key.char_output()    // string | undefined
key.word_output()    // string | undefined
key.layer_label()    // string | undefined
key.magic_label()    // string | undefined
```

### Board and fingering

```js
// PhysicalKey has { x, y, width, height } (all numbers)
dof.board();     // PhysicalKey[][] — physical key positions

dof.fingering(); // string[][] — "LP" | "LR" | "LM" | "LI" | "LT" | "RT" | "RI" | "RM" | "RR" | "RP"

dof.anchor();         // Anchor — { x, y }
dof.shape();          // Uint32Array — keys per row
dof.fingering_name(); // string | undefined — "traditional" or "angle"
```

### Key lookups

```js
// KeyPos has layer() and pos(), where Pos has { row, col }
dof.get("a");       // KeyPos[] — all positions of key "a" across all layers
dof.tower(0, 4);    // Key[] — all keys at (row=0, col=4) across all layers
dof.finger(0, 4);   // Finger | undefined — a number, Finger.LI is 3
```

### DescriptiveKey

`dof.keys()` returns a flat list of `DescriptiveKey` instances, one per key per layer, with full context:

```js
for (const key of dof.keys()) {
  key.output()        // Key
  key.pos()           // Pos — { row, col }
  key.row()           // number
  key.col()           // number
  key.finger()        // Finger
  key.physical_pos()  // PhysicalKey
  key.layer_name()    // string
  key.keypos()        // KeyPos

  // Predicates
  key.is_char_key()
  key.is_on_left_hand()
  key.is_on_right_hand()
  key.is_on_finger(Finger.LI)
  key.is_on_fingers([Finger.LI, Finger.RI])
  key.is_on_layer("main")

  // Output accessors
  key.char_output()   // string | undefined
  key.word_output()   // string | undefined
  key.layer_output()  // string | undefined
  key.magic_label()   // string | undefined
}
```

### Magic keys

```js
const magic = dof.magic(); // Magic

magic.labels();          // string[]
magic.len();             // number
magic.is_empty();        // boolean
magic.keys();            // Map<string, { label: string, rules: Map<string, string> }>

const mgc = magic.key("mgc"); // MagicKey | undefined
mgc.label();             // string
mgc.rules();             // Map<string, string>
mgc.leading();           // string[] — input keys
mgc.outputs();           // string[] — output values
mgc.rule("a");           // string | undefined
mgc.add_rule("a", "b");  // void
mgc.remove_rule("a");    // string | undefined — removed value
mgc.len();               // number
```

### Adaptive swaps

```js
const adaptive = dof.adaptive(); // Adaptive

adaptive.leading();          // string[] — leading texts
adaptive.rules();            // Map<string, Key[][]> — leading text to swaps
adaptive.output("gu", "o");  // Key — what a key outputs after the given text
adaptive.len();              // number
adaptive.is_empty();         // boolean
```

### Dead keys

```js
const dead = dof.dead(); // Dead

dead.labels();           // string[]
dead.len();              // number
dead.is_empty();         // boolean

const acc = dead.key("acc"); // DeadKey | undefined
acc.label();             // string
acc.rules();             // Map<string, Key> — what the next key outputs, by its normal output
acc.output("e");         // Key | undefined — a key of kind "Magic" is the next dead key
acc.len();               // number
acc.is_empty();          // boolean

// Array<{ label: string, keys: Key[] }> — every way to type a character with a dead key on the
// layout: the label of the dead key and the keys pressed after it
dof.dead_sequences("è");
```

### Hold

```js
// Key | undefined — what a key does while it's held, if that's something else than when it's tapped
dof.hold("main", 1, 0);
```

### Combos

```js
// Map<string, Array<{ positions: Pos[], output: Key }>>
const combos = dof.combos();
for (const [layer, entries] of combos) {
  for (const { positions, output } of entries) {
    console.log(layer, positions, output);
  }
}
```

### Swap and serialize

```js
// Swaps keys at two positions (can be different layers)
dof.swap("main", 0, 0, "main", 0, 1); // throws if they can't be swapped

// Serialize back to .dof JSON
const json = dof.serialize();
```

### DofIntermediate

Accepts partially-specified layouts that would fail full validation (e.g. missing fingering). Useful for tooling that works with in-progress layouts.

```js
const intermediate = new DofIntermediate(dofJsonString); // throws on parse error
const json = intermediate.serialize();
```

### Error handling

All constructors and mutating methods throw a JavaScript `Error` on failure.

```js
try {
  const dof = new Dof(input);
} catch (e) {
  console.error("Invalid .dof:", e.message);
}
```

## `.dof` format

See the [libdof repository](https://github.com/O-X-E-Y/libdof) and the [example layouts](https://github.com/O-X-E-Y/libdof/tree/main/example_dofs) for format documentation.

## Building from source

Requires [wasm-pack](https://rustwasm.github.io/wasm-pack/installer/).

```bash
# Bundler target (webpack, vite, rollup) — use this for npm publish
wasm-pack build --target bundler --out-name libdof_wasm --release
bun run scripts/patch-pkg.js

# Node.js target (no bundler)
wasm-pack build --target nodejs --out-dir pkg-node --out-name libdof_wasm --release

# Vanilla browser (no bundler)
wasm-pack build --target web --out-dir pkg-web --out-name libdof_wasm --release
```
