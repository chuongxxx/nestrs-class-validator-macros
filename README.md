# nestrs-class-validator-macros

Proc macro crate for `nestrs-class-validator`.

Rust requires procedural macros to be compiled from a `proc-macro` crate. This
crate owns derive/attribute expansion and is re-exported by the main
`class_validator` runtime/helper crate.
