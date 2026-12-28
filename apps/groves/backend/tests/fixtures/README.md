Recorded from a real rootless Podman 5.7.0 (API 1.41) on Ubuntu 26.04 with
`curl --unix-socket`, using an `alpine:3.21` container named
`groves-fixture`. Home paths and the user name were replaced with `/home/user`
and `user`; unrelated images were removed from `images.json`.
`spec.json` is the request body that created the container.

`version-4.9.json` is `version.json` with the version fields set to Podman 4.9.3 (Ubuntu
24.04) by hand: it is not a recording. Its shape is the same across 4.x and 5.x; only the
version string and platform name differ. The 4.9 create path is also run for real by the
`e2e-podman-4-9` CI job.
