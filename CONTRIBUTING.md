# Contributing to `sbx-command-win`

Thank you for your interest in contributing to `sbx-command-win`!

## License & Developer Certificate of Origin (DCO)

`sbx-command-win` is dual-licensed under **`MIT OR Apache-2.0`** (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)).

All contributions must include a **Developer Certificate of Origin (DCO)** sign-off line in every commit message:

```text
Signed-off-by: Your Name <you@example.com>
```

You can add this automatically with `git commit -s`. By signing off, you certify that you have the right to submit the contribution under `MIT OR Apache-2.0` under the terms of the [DCO v1.1](https://developercertificate.org/).

## License Boundary with `termitll/sbx-command` (`GPL-2.0-or-later`)

The sibling Linux repository `termitll/sbx-command` is licensed under `GPL-2.0-or-later` (`kernel/` is `GPL-2.0`).

- Do **not** copy or port third-party pull requests, patches, or code from `sbx-command` (or any other GPL-licensed project) into `sbx-command-win` without explicit written permission from the copyright holder(s) to relicense under `MIT OR Apache-2.0`.
- Only original work authored by you or dependencies compatible with `deny.toml` may be submitted.

## Prohibited Files

Never commit proprietary Creative binaries (`.sys`, `.dll`, `.exe`, `.hda`, `.cat`, `.inf`, `.pnf`, `.pdb`), raw registry exports (`.reg`), memory dumps (`.dmp`), or hardware probe/TypeLib outputs.

## Development & Verification

```bash
# Tests & lint (Linux / mock mode)
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings

# License compliance check
cargo deny check licenses
```

On Windows 11 (`x86_64-pc-windows-msvc`), run `cargo test --workspace --locked` and verify packaging with `scripts\package-portable.ps1` and `scripts\package-installer.ps1`.
Please include `// SPDX-License-Identifier: MIT OR Apache-2.0` at the top of any new `.rs` source files.
