# Files: from a cached PNG to a picture (#925)

**Keep the generic icon for now.** On native Linux, Glycin's external loader with
mandatory Bubblewrap is a candidate for #403, not a verified end-to-end isolation
or resource guarantee. #405 could show the same validated thumbnail as a
`GtkPicture` paintable. This does not authorise decoding the selected original.

## What the sources establish

- Alder's [lockfile](../../../../Cargo.lock) has `gtk4` and `gdk4` 0.11.5, not
  Glycin. [GTK 4.24.2](https://gitlab.gnome.org/GNOME/gtk/-/blob/2938ffc815387baf7c7894dfe6e345fa35761eaf/gdk/gdktexture.c#L576-724)
  warns against untrusted input: the file constructor goes through bytes and
  PNG goes straight to [libpng](https://gitlab.gnome.org/GNOME/gtk/-/blob/2938ffc815387baf7c7894dfe6e345fa35761eaf/gdk/loaders/gdkpng.c#L300-474).
  Installing loaders does not change that API. [`GdkMemoryTexture`](https://docs.rs/gdk4/0.11.5/gdk4/struct.MemoryTexture.html#method.new) takes pixels.
- The [image recipe](../../../../image/Containerfile) requests `glycin-loaders`
  and `glycin-thumbnailer`. Fedora 45 lists both at **2.2.6-1.fc45**:
  [loader binaries and configuration](https://packages.fedoraproject.org/pkgs/glycin/glycin-loaders/fedora-45-updates.html)
  (including `glycin-image-rs`, [PNG mapping](https://gitlab.gnome.org/GNOME/glycin/-/blob/99d38215dc3034360f66efb14f1bba881bd7b6f1/glycin-loaders/glycin-image-rs/glycin-image-rs.conf#L15-23))
  versus [thumbnail generation](https://packages.fedoraproject.org/pkgs/glycin/glycin-thumbnailer/fedora-45-updates.html).
  The loaders require [bubblewrap](https://packages.fedoraproject.org/pkgs/bubblewrap/bubblewrap/fedora-45-updates.html)
  (listed **0.13.1-1.fc45**). These are catalogue entries, not installed versions.
- The Rust API has separate versioning: [`glycin-external` 4.0.5](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin/glycin-external/Cargo.toml)
  enables `glycin-core`'s external backend. In **4.0.5**, the default
  [`Auto` selector](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/common.rs#L21-83)
  normally chooses `Bwrap` on the host and `FlatpakSpawn` in Flatpak. It chooses
  `NotSandboxed` [under an environment override](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/util.rs#L150-206),
  when a Flatpak build's app ID ends in `Devel`,
  or when the [host probe](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/sandbox.rs#L651-725)
  recognises blocked syscalls or namespace setup. A missing executable is not
  that probe result. An unsandboxed child is still a child, not isolation.

## Conditions before enabling display

1. **Before load**, require an external-only feature graph (no built-ins),
   trusted `bwrap` resolution and system PNG [loader configuration](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/config.rs#L629-638)
   rather than ambient user overrides. Set `SandboxSelector::Bwrap` explicitly:
   the [spawn path](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/sandbox.rs#L191-217)
   does not retry bare. Require `SandboxMechanism::Bwrap` from
   [`Image::active_sandbox_mechanism()`](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/loader.rs#L536-544)
   too; that reports the selection, not proof of confinement. On uncertainty,
   missing support or any failure, keep the icon. Never retry via `Auto`, GTK
   file/byte APIs, a pixbuf or a direct command.
2. Apply the RFC's original-file policy (local, under 50 MB by default).
   Separately cap actual cache bytes read from one regular file, reject links
   and non-PNG input, and pass an immutable snapshot to [`Loader::new_bytes`](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/loader.rs#L65-167)
   without directory exposure. Disable client-side EXIF transforms and ICC
   conversion. Check the loader's `metadata_key_value()` against the original:
   require matching `Thumb::URI` and `Thumb::MTime`; compare `Thumb::Size` if
   present. Require PNG and nonzero dimensions within the requested
   [cache class](https://specifications.freedesktop.org/thumbnail-spec/latest/creation.html)
   (at most 1024 × 1024) before requesting one still frame. Recheck dimensions,
   format, stride and buffer length with checked arithmetic before building
   a `GdkMemoryTexture` (at most 4 MiB for tightly packed RGBA8). Reject
   unexpected profiles or animation.
3. Set [`Limits::max_dimensions` and `timeout`](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/limits.rs),
   but [frame checks](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/loader.rs#L771-909)
   follow decode. The [backend](https://gitlab.gnome.org/GNOME/glycin/-/blob/99d38215dc3034360f66efb14f1bba881bd7b6f1/glycin-loaders/glycin-image-rs/src/lib.rs#L73-121)
   reads the stream during initialisation. Its [process memory limit](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/sandbox.rs#L587-615)
   is best effort. Require enforceable memory and whole-job time limits from
   startup, a bounded off-UI queue, worker count and aggregate retained bytes.
   [Pool reuse](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/pool.rs#L80-118)
   and [per-call timeouts](https://gitlab.gnome.org/GNOME/glycin/-/blob/21fab33bb25a3ad76f0032b2cfbc7f3459197d87/glycin-core/src/api/loader.rs#L419-445)
   do not establish worker termination. Cancel via
   `gio::Cancellable` on scroll-out, tab, selection or file change; discard late
   results unless tab, request generation, entry and file stamp still match.

## Still open for #403

The [accepted RFC](../../../rfcs/2026-12-12-alder-files.md#what-files-may-start)
and [spawn list](../../../../rings.toml) cover installed sandboxed thumbnailers
and `net usershare`, not a separate loader launch. The [independent review](https://github.com/alderlinux/alder/issues/1036)
should check these constraints. Enabling the loader would require an accepted
RFC clarification or amendment and explicit spawn, dependency, feature,
licence and `deny.toml` review. Candidate location:
`alder-files` (ring 4, edge), behind the model's `Thumbnails` port and fake.

Static review only. No cache read, build, decoder run, session or image test.
On both the Fedora 45 build environment and installed image, inventory versions
and image/PDF/video thumbnailers. With synthetic fixtures verify the actual
child, no network or unrelated files, private scratch, metadata round-trip and
pixel output. Test absent/denied sandbox, overrides, malformed and oversized
input, hangs, crashes, cancellation and recycled tiles. Measure peak memory,
deadline cleanup and 1,000-photo scrolling before claiming parity.
