# Releasing Groves

Groves has its own cadence: a release is a tag, a changelog entry in the metainfo, and a pull
request to the Flathub repository. Steps 1 to 5 are routine; step 6 is outward-facing and is done by
the owner or with the owner's say-so.

## Versioning

Semantic versioning, `MAJOR.MINOR.PATCH`, one version for the whole workspace (`Cargo.toml`).

- **Major**: a break in the definition file format (`groves.json`, `version`), in the D-Bus
  interface (a new `dev.alderlinux.Groves2`; version 1 keeps working for one major release), or in
  what a user must do to keep their groves.
- **Minor**: a feature, a new D-Bus method, signal or property, a new minimum Podman.
- **Patch**: fixes only.

The definition file carries its own `version`; a build refuses a file with a newer one.

## Steps

1. **Prepare.** All issues of the milestone closed or moved. `main` is green on every CI job.
2. **Version.** Set `version` in `Cargo.toml`; add a `<release version=... date=...>` entry (with a
   short description) at the top of `<releases>` in `data/dev.alderlinux.Groves.metainfo.xml`.
3. **Screenshots.** Retake the screenshots in `docs/screenshots/` against the release build with
   rootless Podman and a neutral prompt (`PS1='$ '`), no user name and no path in any picture.
   Compare with `docs/design/` and update `docs/parity.md`.
4. **Sources.** If `Cargo.lock` changed, regenerate `flatpak/cargo-sources.json` with
   `flatpak-cargo-generator.py` from flatpak-builder-tools (CI fails when they differ:
   `python3 flatpak/check-sources.py`).
5. **Verify locally.**
   ```sh
   flatpak-builder --user --install --force-clean build-dir flatpak/dev.alderlinux.Groves.yaml
   # the linter comes from: flatpak install flathub org.flatpak.Builder
   flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest flatpak/dev.alderlinux.Groves.yaml
   flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo repo
   appstreamcli validate --pedantic data/dev.alderlinux.Groves.metainfo.xml
   ```
   Then tag: `git tag -s vX.Y.Z && git push origin vX.Y.Z`. The metainfo's screenshot links point at
   that tag, so the tag must exist before Flathub builds.
6. **Flathub.** See `docs/flathub-submission.md`. For a new version of an accepted app, change the
   `groves` module source in the Flathub repository to the new tag and commit
   (`type: git`, `tag`, `commit`) and keep `cargo-sources.json` in step.

## What is automated

CI runs on every push and pull request: format, clippy, tests, tauten, `cargo deny`, the stylesheet
and crate-sources checks, a Flatpak build, and the end-to-end tests on Podman 4.9 and 5.7. The pull
request to Flathub is not automated yet: a dry run is steps 1 to 5.
