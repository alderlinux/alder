# Design tokens: source

`tokens.json` is a copy of Alder's design tokens, v3.1 (`design/tokens.json` in the
repository `alderlinux/alder`, commit `af696ca`, sha256
`1de56261730fa42fb0f1cdb1bbfae99a4270ac5fcddea84f424df70a372f7662`). Do not edit it
here: change it upstream and copy it again at a new recorded commit.

`crates/groves-ui/resources/gtk-light.css` and `gtk-dark.css` are generated from it by
`cargo run -p groves-xtask -- css`; `cargo run -p groves-xtask -- css --check` (run in CI)
fails when they differ.

v3.1 has four dark palettes; the generated `gtk-dark.css` uses the one that
`color.dark.default` names (charcoal). The other three and the seven accents are not
generated yet: choosing them is Settings' job, not the app's.
