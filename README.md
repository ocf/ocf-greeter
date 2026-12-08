# OCF Greeter
greetd greeter for OCF desktop machines

## development
use the `nix develop` shell :)

```bash
cargo run # run
cargo run --features debug_layout # run with an overlay showing the iced layout bounding boxes
cargo-watch -x run # rebuild the app when you make changes

# using the iced debugger (comet)
cargo run --features iced/debug # do not click f12 to run comet
iced_comet # run comet in another window
```
