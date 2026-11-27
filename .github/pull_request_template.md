## Summary

<!-- The smallest view that shows the change: a short paragraph, plus pseudocode, a call tree or a `diff` if it helps. -->

## Evidence

<!-- A before and an after. For a size or report change: the failing test, then the passing one. For a browser change: a screenshot or a short recording. Paste the output of `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo build --release`. -->

## Merge Danger

- **Door**: one-way or two-way? One-way means a revert needs more than a plain revert, for example a changed report format or MCP argument that other tools already read.
- **Blast radius**: what breaks if this is wrong, and who sees it? For example, a total that changes for every scan, or an MCP client that stops parsing the reply.
