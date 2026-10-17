;; A source-visible fixture: copies actual input through Extism memory, not a canned response.
(module
  (import "extism:host/env" "input_length" (func $length (result i64)))
  (import "extism:host/env" "input_load_u8" (func $input (param i64) (result i32)))
  (import "extism:host/env" "alloc" (func $alloc (param i64) (result i64)))
  (import "extism:host/env" "store_u8" (func $store (param i64 i32)))
  (import "extism:host/env" "output_set" (func $output (param i64 i64)))
  (func (export "echo") (result i32)
    (local $size i64)
    (local $offset i64)
    (local $index i64)
    (local.set $size (call $length))
    (local.set $offset (call $alloc (local.get $size)))
    (block $done
      (loop $copy
        (br_if $done (i64.ge_u (local.get $index) (local.get $size)))
        (call $store
          (i64.add (local.get $offset) (local.get $index))
          (call $input (local.get $index)))
        (local.set $index (i64.add (local.get $index) (i64.const 1)))
        (br $copy)))
    (call $output (local.get $offset) (local.get $size))
    (i32.const 0)))
