# cinnabar

## Comments

Strict no-comments rule for Rust. Do not add explanatory comments or doc comments to code.

The only allowed comment is a bare reference string that names the upstream function the code is ported from, for example:

```rust
// CompileObject::Compile
pub fn write(unit: &mut Unit, name: &str) -> Result<Vec<u8>, Said>
```

No prose after the reference string. When touching code, remove comments that break this rule. What needs words goes in `docs/`.
