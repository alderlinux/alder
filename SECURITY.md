# Security policy

## Supported versions

Alder Linux is pre-alpha. Public pre-alpha ISOs exist and an installed machine
follows the `testing` channel; only the newest `testing` image receives fixes,
and nothing here should be relied on to protect a real machine yet. From the
first public beta, the latest image on the `stable` channel will receive fixes.

## Reporting a fault

This is a personal project with one maintainer and user. Report any fault,
including one that breaks a stated guarantee, as an ordinary
[issue](https://github.com/alderlinux/alder/issues/new/choose).

Include the image version or the source commit, the steps and input that
trigger it, and what you expected. Never
paste a real secret into an issue; use an invented value.

## Scope

In scope:

- Alder's own code: the shell, the notification service, `alder-update`,
  Settings, the theme bridges, Alder's KWin effects and scripts, and the
  installer front end;
- the image recipe, its defaults and the files it ships;
- the build, signing and release pipeline, and the signature policy an
  installed machine uses to verify an update;
- the lock and login screens as Alder configures and themes them: any way
  to reach the session without authenticating.

Out of scope here, and reported to their own projects: the kernel, Fedora
packages, KWin and Plasma's services, GTK, VTE, Flatpak apps, and
software installed inside a grove. Groves itself is reported here too. If you are unsure where a problem belongs, report it here and
we will route it.

What Alder promises and what it does not is stated in
[docs/scope-and-risks.md](docs/scope-and-risks.md). A way to break a stated
promise is in scope even when it needs a hostile local process.
