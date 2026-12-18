# Sample Document

A Markdown fixture for the renderer and the table of contents (T054). It uses **bold**, *italic*, `inline code`,
~~strikethrough~~ and a [link to the HTML fixture](page.html).

## Table

| Format | Extension | Renderer        |
|--------|:---------:|----------------:|
| Markdown | `.md`   | pulldown-cmark  |
| HTML   | `.html`   | html2text       |
| PDF    | `.pdf`    | pdf-extract     |

## Code

```rust
fn main() {
    println!("Hello from a fenced code block");
}
```

    indented code block

## Task list

- [x] Write the fixture
- [ ] Render it
  - [ ] Nested task

## Lists and quotes

1. First
2. Second
   - nested bullet

> A block quote
> spanning two lines.

---

### Deep heading

#### Deeper heading

Final paragraph with a very long line that should wrap in narrow terminals so that the renderer's wrapping logic is exercised by this fixture.
