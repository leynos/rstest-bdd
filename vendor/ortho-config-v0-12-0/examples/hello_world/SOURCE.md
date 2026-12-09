# Source of the mirrored `hello_world` example

This directory mirrors the upstream `examples/hello_world/README.md` only. The
example's Rust source and manifests are not copied into this repository, and
the workspace has no `hello_world` package, so commands such as
`cargo run -p hello_world` do not run in this checkout.

The complete example at the pinned revision is available at:

<https://github.com/leynos/ortho-config/tree/00d273c3bf3fa0b8009195c67be354df907c4a41/examples/hello_world>

When the example is run from that checkout, set `LC_ALL` rather than only
`LANG`. The example consults `LC_ALL` before `LC_MESSAGES` and `LANG`, so an
inherited `LC_ALL` that selects English overrides the README's
`LANG=ja_JP.UTF-8` prefix. Use `LC_ALL=ja_JP.UTF-8` for the Japanese help
output, for example:

```sh
LC_ALL=ja_JP.UTF-8 cargo run -p hello_world --bin hello_world -- --help
```

The README beside this note is an unedited copy from the same revision.
