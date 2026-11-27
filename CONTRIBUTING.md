# Contributing

The most useful contribution is a report where a size looks wrong.

## Report a problem

- A size that disagrees with `du`: use the [wrong size form](https://github.com/0xCydral/spacemap/issues/new?template=wrong-size.yml). Include both outputs.
- A crash, a hang or an error: use the [bug report form](https://github.com/0xCydral/spacemap/issues/new?template=bug-report.yml).

Check the [troubleshooting section](README.md#troubleshooting-and-faq) first. Unreadable folders and the difference from `du --apparent-size` are covered there.

## Change the code

1. Keep a pull request to one change.
2. Add or update a test. Scanner and report tests sit beside the code in `src/`, and CLI and MCP tests sit in `tests/cli.rs`.
3. Run the same four commands as CI and expect all of them to pass:

   ```sh
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   cargo build --release
   ```

4. Use [Conventional Commits](https://www.conventionalcommits.org/), for example `fix: count a hard link once per root`.

spacemap is read-only and has no network code, by design. Raise it in an issue before you add either.

## Set up

```sh
git clone https://github.com/0xCydral/spacemap
cd spacemap
cargo test
```

The layout of `src/` is described in the [README](README.md#repository-layout).
