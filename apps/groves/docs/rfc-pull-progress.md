# Proposed RFC amendment: pull progress is steps, not bytes

**Finding.** Podman's libpod pull endpoint (`POST /libpod/images/pull`, verified on
Podman 5.7.0) streams newline-delimited JSON of the form `{"stream":"Copying blob sha256:..."}`
and ends with `{"id":"..."}`. It carries no byte counters, so "bytes pulled of bytes total"
cannot be shown from the API alone.

**Proposal.** Amend the RFC wording from "pull with progress in bytes" to "pull with progress
as steps": Groves shows the current step ("Copying blob", "Copying config", "Writing manifest"),
a count of blobs finished, and an indeterminate bar. Groves already does this.

**If bytes are wanted later.** Pulling through `skopeo` or the `podman pull` CLI emits
progress bars with sizes, but that means running a host command, which the Flatpak permission
set does not otherwise need. Not proposed for 1.0.
