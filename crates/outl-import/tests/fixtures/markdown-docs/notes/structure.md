Setext Title
============

Setext Sub
----------

A paragraph that
continues on a second line.

- top item
  - nested item
    1. ordered one
    2. ordered two
- [ ] open task
- [x] finished task
- lazy item
continues here

## Code

```rust
#[derive(Debug)]
struct Config {
    path: std::path::PathBuf,
}

// std::fs::read
# a comment line
let k = a::b::c();
```

    indented code block
    stays code

> A quote
> over two lines

<div class="note">
  raw html
</div>

---

See [ref][docs].

[docs]: https://example.com/docs
