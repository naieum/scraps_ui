# From input to pixels

A scrapsUI view is a tree of **Rust values**. Edit this file on the left to see the Markdown renderer update.

## 1. Build a view

Each control can observe a signal. The slider below writes to the same value that the label reads.

```rust
let n = ui.signal("amount", 32.0_f32);
col().gap(12.)
    .child(text("").bind_text(n.clone()))
    .child(slider(n, 0., 100., 1.))
```

## 2. Draw a frame

| Stage | Work |
| :--- | :--- |
| Layout | Flex and grid sizing |
| Paint | Record ordered commands |
| GPU | Batch shapes, images and glyphs |

> Try dragging the divider, then switch to the Rust file to test the code editor and minimap.

## 3. Explore

- [x] Change the preview text.
- [ ] Inspect the tree with **F12**.
- [ ] Try the terminal's input loop.

Inline math works too. The area of a disk is $A = \pi r^2$.

