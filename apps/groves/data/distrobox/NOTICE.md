# Bundled Distrobox scripts

`1.8.2.6/distrobox-init`, `distrobox-export` and `distrobox-host-exec` are copied unmodified
from Distrobox 1.8.2.6 (https://github.com/89luca89/distrobox, release tag `1.8.2.6`,
published 2026-11-23). Each file carries `SPDX-License-Identifier: GPL-3.0-only` and the
upstream copyright notice; `1.8.2.6/COPYING.md` is upstream's licence text.

Groves is GPL-3.0-only, the same licence. The scripts are not linked into Groves: they are
installed to `$XDG_DATA_HOME/groves/distrobox/<version>/`, bind-mounted read-only into each
grove and run there as separate programs. Not reviewed by a lawyer.

| File | sha256 |
| --- | --- |
| distrobox-init | `da17256a59ba48c7b42014fcee7c38652eb9866534f23df59d8359bee02722f5` |
| distrobox-export | `153b9682c3f677a1711dc51e89b29c01a7e128d9a1c7124aee4d6571e6fef5ce` |
| distrobox-host-exec | `9da000ae33519632428000a5cd29cf383f78c7e74e624d543519bc35c752240e` |

To bump: replace the three files in a new `<version>/` directory, update
`DISTROBOX_VERSION` in `groves-core/src/spec.rs`, re-read Distrobox's `create` against
`spec::CONTRACT` and re-run the e2e test.
