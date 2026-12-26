# cinnabar

## Comments

Strict no-comments rule for Rust. Do not add explanatory comments or doc comments to code.

The only allowed comment is a bare reference string that names the upstream function the code is ported from, for example:

```rust
// CompileObject::Compile
pub fn write(unit: &mut Unit, name: &str) -> Result<Vec<u8>, Said>
```

No prose after the reference string. When touching code, remove comments that break this rule. What needs words goes in `docs/`.

## Formatting

Format with `cargo fmt`.

rustfmt does not add these blank lines, so place them by hand in Rust code:

- Put one blank line between items (`fn`, `struct`, `enum`, `impl`, `trait`, `mod`) and between methods.
- Put one blank line after any statement that spans multiple lines, whether it ends in `}` or `)`, unless it is the last thing in its block.
- Put one blank line before a statement that spans multiple lines, and keep the one-line `let`s right above it with it. Skip this if it would leave a single line on its own.
- Put one blank line after a run of asserts, before the next setup.
- Put one blank line after the last `use`.
- Split a long run of one-line statements where the work changes topic. Leave uniform lists (asserts, constants, field writes) whole.
- Put one blank line before a `return` or tail expression, unless it is the only thing in its block.
- Do not put a blank line between a simple one-line `let` and the `if` that checks it.
- Put one blank line between them if the `let` spans multiple lines or defines a closure.
- Keep consecutive `use` lines and related one-line `const`s grouped.

```rust
fn find(rows: &[Row], name: &str) -> Option<u64> {
    let hash = fnv(name);
    if hash == 0 {
        return None;
    }

    let row = rows
        .iter()
        .filter(|row| row.live && !row.name.is_empty())
        .find(|row| row.hash == hash && row.name == name);

    if let Some(row) = row {
        return Some(row.num);
    }

    None
}

#[test]
fn a_row_is_found_by_its_name() {
    let mut rows = Vec::new();
    rows.push(row("first", 1));
    rows.push(row("second", 2));

    let found = [find(&rows, "first"), find(&rows, "none")];
    assert_eq!(
        found.iter().map(|num| num.unwrap_or_default()).collect::<Vec<_>>(),
        [1, 0],
        "each name gives its own number and nothing else"
    );

    assert_eq!(find(&[], "first"), None);
}
```
