// Loads layout files with mana2's own code, and fails if it can't or if a key has no finger.
package main

import (
	"fmt"
	"os"

	"codeberg.org/zakkkk/mana2/core"
)

func main() {
	failed := false

	for _, path := range os.Args[1:] {
		layout, err := core.LoadLayoutFromFile(path)
		if err != nil {
			fmt.Fprintf(os.Stderr, "%s: %v\n", path, err)
			failed = true
			continue
		}

		for i, key := range layout.Board {
			if key.Finger < 0 {
				fmt.Fprintf(os.Stderr, "%s: %c has no finger\n", path, layout.Keys[i])
				failed = true
			}
		}
	}

	if failed {
		os.Exit(1)
	}
}
