# Security policy

## Supported versions

Groves is released with Alder Linux. The latest release receives fixes.

## Reporting a fault

This is a personal project with one maintainer and user. Report any fault,
including one that breaks a stated guarantee, as an ordinary
[issue](https://github.com/alderlinux/alder/issues/new/choose).

Include the version or the source commit, the distribution and Podman
version, the steps and input that trigger it, and what you expected. Never
paste a real secret into an issue; use an invented value.

## Scope

In scope:

- Groves' own code: the app, the Podman client, the `groves enter` and
  `groves run` commands, the D-Bus interface, and later the init program;
- what Groves asks Podman to do: a grove that gets more access to the host
  than its definition states, a name or image reference that reaches a shell,
  a delete that removes more than the user confirmed;
- the Flatpak's permissions: any that is broader than the manifest explains.

A grove is not a security boundary. It is a development environment that
shares the user's session with the host on purpose (its home, the network,
devices), in the same way a Distrobox box does. "A program inside a grove can
reach the host" is the design, stated in the app, not a vulnerability.

Out of scope here, and reported to their own projects: Podman, the container
images, Distrobox's scripts as upstream ships them, Flatpak, and software
installed inside a grove.
