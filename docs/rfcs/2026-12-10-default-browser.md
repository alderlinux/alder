---
rfc: "2026-12-10-default-browser"
title: "Default browser: Google Chrome without redistributing it"
status: draft
implementation: not-started
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/8
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: accept the Flathub wrapper as the way Chrome arrives, or choose Firefox as the default with Chrome offered (question 1)"
---

# RFC: Default browser: Google Chrome without redistributing it

## Summary and motivation

The owner wants Google Chrome as Alder's default browser "if we can get it". This RFC answers whether Alder can, and how.

**Alder cannot ship Chrome inside its image or its installer.** Google's terms do not let a third party distribute it, and no programme for Linux distributions was found. **Alder can make Chrome the default browser anyway**: the image contains no browser from Google; on first run, Welcome installs Chrome onto the user's machine from Flathub, where the package downloads Google's own build from Google at install time. The user sees one screen, Chrome is pre-selected, and Firefox is the other choice.

That route has a real cost: the Flathub package is a community wrapper that Google neither verifies nor supports, with known gaps (passkeys, installed web apps). The owner decides whether that is acceptable as the default, or whether Firefox should be the default with Chrome one click away. The recommendation is at the end.

This needs an RFC because it decides what goes in the image, puts proprietary software one click from every new user, and makes Alder's first-run experience depend on a package neither Alder nor Google maintains.

## What was checked

Checked on 10 December 2026. **Fetched** means the page or file was retrieved and read; quotes are from those pages. **Not verified** means it comes from memory or a secondary source.

### Chrome cannot be redistributed

- The Google Terms of Service, under "Software in Google services": "You may not copy, modify, distribute, sell, or lease any part of our services or software." The licence it grants is "personal" and "non-assignable". Fetched: <https://policies.google.com/terms>.
- The Chrome additional terms (last modified 30 September 2025) add no redistribution right: "These … Terms of Service apply to the executable code version of Chrome and ChromeOS." Fetched: <https://www.google.com/intl/en/chrome/terms/>.
- The Linux package carries no licence text of its own; its licence field reads "Multiple, see https://chrome.google.com/". Fetched: the RPM from <https://dl.google.com/linux/direct/google-chrome-stable_current_x86_64.rpm>.
- No public programme that lets a Linux distribution preinstall Chrome was found, and no distribution was found that ships the official build in its image. Not verified beyond searching: a statement attributed to a Google employee that a distribution licence exists "for certain specific cases" could not be read.
- Fedora does not do it either, and forbids it for its own images: "Software from third-party repositories cannot be used when creating Fedora images." What Fedora ships is the repository *definition*, disabled, which "the user must explicitly enable". Fetched: <https://docs.fedoraproject.org/en-US/fesco/Third_Party_Repository_Policy/>.

Reading: baking Google's RPM into a publicly redistributed image is "distributing" Google's software, and nothing found permits it. This is a reading of the terms, not legal advice.

### Installing Google's RPM on the user's machine does not work on a bootc system

- `dnf install` on a running bootc system fails: "can't create transaction lock on /usr/share/rpm/.rpm.lock (Read-only file system)". `bootc usroverlay` is a transient overlay: "changes will be lost on reboot". Fetched: <https://docs.fedoraproject.org/en-US/bootc/dnf/>.
- Layering with rpm-ostree works technically but "any local state mutations such as package layering … will cause bootc upgrade to error out". Fetched: <https://docs.fedoraproject.org/en-US/bootc/rpm-ostree/>. That would break the update loop that is Alder's core promise.
- Chrome installs into `/opt`, which on image-based Fedora is a known problem: "Installing into /opt was commonly raised as a problem when users where trying to install Google Chrome." Fetched: <https://docs.fedoraproject.org/en-US/fedora-silverblue/troubleshooting/>.
- A community system extension (sysext) for Chrome exists and is described as "work in progress … Use at your own risk". Fetched: <https://fedora-sysexts.github.io/community/google-chrome/>.

### The Flathub package downloads Chrome from Google on the user's machine

- `com.google.Chrome` on Flathub: "This community-provided package is not verified by, affiliated with, or supported by Google." Fetched: <https://flathub.org/apps/com.google.Chrome>.
- It is an `extra-data` package: its manifest names Google's `.deb` at `dl.google.com` with a pinned checksum, and unpacks it on the user's machine at install time. Flathub does not host Chrome, and neither would Alder. Fetched: <https://github.com/flathub/com.google.Chrome> (`com.google.Chrome.yaml`, `apply_extra.sh`).
- It replaces Chrome's own sandbox with zypak, and grants `--device=all` and `--filesystem=host-etc`. It bundles Widevine and reads enterprise policies from the host's `/etc/opt/chrome/policies`. Fetched: the same manifest and `chrome.sh`.
- Open issues in its tracker include "Passkeys don't work" (#230), installed web apps creating invalid launchers or opening as ordinary windows (#347, #435), and fullscreen exiting on another compositor (#597). Fetched: issue titles at <https://github.com/flathub/com.google.Chrome/issues>. Whether native-messaging hosts (password-manager helpers) work was not verified.
- Updates arrive through Flathub. Because the checksum is pinned, an update exists only when the wrapper's maintainers publish one.

### What comparable desktops do

Bluefin preinstalls `org.mozilla.firefox` as a Flatpak; Bazzite's installer lists and KDE Linux's Flatpak list contain it too. None ships Chrome and none was found offering it at first run. Fetched: the preinstall and Flatpak lists in the projectbluefin/common, ublue-os/bazzite and KDE/kde-linux repositories.

### The alternatives to Chrome

- **Firefox** from Flathub is verified by Mozilla. Mozilla's distribution policy: "You may distribute unaltered copies of Mozilla Firefox … without express permission from Mozilla", provided, among other conditions, that "you may not add any extensions to Firefox, change default settings, or alter search codes". Fetched: <https://www.mozilla.org/en-US/about/partnerships/distribution/>. So Firefox could even be seeded into the installer, unmodified.
- **Chromium** is not a substitute for people who want Chrome. Since 15 March 2021, third-party Chromium builds cannot sign in to Google accounts for sync. Fetched: <https://groups.google.com/a/chromium.org/g/chromium-packagers/c/SG6jnsP4pWM>. Chrome also adds H.264 and AAC. Fetched: <https://chromium.googlesource.com/chromium/src/+/main/docs/chromium_browser_vs_google_chrome.md>.

### How Chrome behaves on Alder

- Native Wayland is the default since Chrome 140. Fetched: <https://wiki.archlinux.org/title/Chromium>.
- Chrome follows the portal's light/dark setting since Chromium 114 (same page). Whether it follows the portal's accent colour in the stable channel was not verified. A "Use GTK" appearance option exists.

## Observable behaviour

**The image and the ISO contain no browser from Google and no Google repository.**

**First run.** Welcome has a Browser step with two cards. Chrome is selected by default.

- **Google Chrome**: "Downloaded from Google and installed on this computer. Chrome is Google's software, under Google's terms. Packaged for Flatpak by the community, not by Google." Continuing installs `com.google.Chrome` from Flathub for the user and makes it the default browser.
- **Firefox**: installs `org.mozilla.firefox` from Flathub.
- "Not now" leaves the machine without a browser and puts "Choose a browser" on the launcher's first screen until one is installed.

**Offline first run.** The step says a browser will be installed when the machine is online and keeps the choice. Nothing else in first run waits for it.

**Afterwards.** The browser is an ordinary Flatpak: it updates from Flathub, can be removed in Bazaar, and the other browser is one install away. Settings → Apps → Default apps shows and changes the default.

**Look.** Chrome follows light and dark from the portal. Design v3 draws it with its own tab strip, tinted by the GTK theme, which needs its "Use GTK" setting on; how to make that the default without removing the user's choice is open in the theming RFC. Alder ships a recommended Chrome policy for the theme colour only if the theming research confirms it works through the wrapper ([theming RFC](2026-12-10-theming-tiers.md)).

## Claims and acceptance tests

No kernel decision logic. Acceptance tests:

- Inspect the image and the ISO: no file from Google Chrome, no `google-chrome.repo`, no Chrome payload in any Flatpak seed. This runs in CI as part of the image checks, so a later change cannot add it by accident.
- On a fresh install, online: accept the defaults in Welcome; within the first-run flow Chrome is installed, opens on Wayland, follows a light/dark switch without restart, and `xdg-settings get default-web-browser` names it. A link clicked in Ghostty opens in it.
- Same, choosing Firefox.
- Same, offline: first run completes; when the network returns, the chosen browser is installed and a notification says so.
- In Chrome from the wrapper: sign in to a Google account and sync; play DRM video; a file chooser is the portal's; screen-share one window; fractional scaling is sharp. Record passkey and installed-web-app behaviour as known limitations, with the upstream issue numbers.
- Remove Chrome in Bazaar: nothing else breaks; the launcher offers "Choose a browser" again.

## Design and boundaries

- **Welcome** (`alder-welcome`, edge) owns the step. It asks Flatpak to install the chosen application ID for the user. It does not download anything from Google itself.
- **The choice list is data** shipped in the image under `/usr/share/alder/welcome/`: application ID, remote, name, the sentence shown, and whether it is selected by default. Changing the default browser is a one-line change to that file.
- **No browser in `/usr`.** Nothing about the browser is in the image except that list, the default-apps association it writes for the user, and (if adopted) a policy file under `/etc/opt/chrome/policies/recommended/` that sets appearance only.
- **Flathub** is already the system's app remote ([default apps RFC](2026-12-10-default-apps.md)).

## Compatibility and reversibility

Fully reversible: the browser is user-installed data, and the default is one line of shipped data. If Google publishes terms that allow redistribution, or a supported Linux package for image-based systems, the image can seed it and Welcome's step becomes a confirmation. If the wrapper stops working, switching the default to Firefox is the same one-line change, shipped in the next image.

An existing install is unaffected by a change of default: the step runs once.

## Alternatives

| Option | Legal | Technical | Verdict |
| --- | --- | --- | --- |
| **A. Bake Google's RPM into the image** | Nothing found permits it; the terms say "may not … distribute". | Needs the `/opt` workaround; updates only with image rebuilds. | Rejected. |
| **B. Install Google's RPM on the user's machine at first run** | Clean: the user fetches from Google. | Not possible on bootc without breaking `bootc upgrade` or using a work-in-progress sysext. | Rejected for now. Watch sysexts and bootc's planned client-side layering. |
| **C. Flathub `com.google.Chrome` at first run, selected by default** | Clean: neither Alder nor Flathub hosts Chrome; the user's machine downloads it from Google. | Works today. Community wrapper, not supported by Google; passkeys and web-app gaps. | **Proposed**, as what "Chrome by default" can honestly mean. |
| **D. Firefox by default, Chrome offered (C, not pre-selected)** | Clean; Firefox is verified and may be distributed unmodified. | What every comparable desktop does. Lowest risk. | The fallback, and the alternative for the owner to weigh. |
| **E. Chromium by default** | Clean. | No Google sync, weaker codecs. Does not give Chrome users what they want. | Rejected. |
| **F. Ask Google for written permission to preinstall** | Would make A possible. | Unknown timeline; a small project is unlikely to get an answer quickly. | Worth one email from the owner; the design does not wait for it. |

What would change the choice: a verified or Google-supported Flatpak or sysext (move to it); the wrapper failing Alder's acceptance tests on KWin (fall back to D); written permission from Google (A becomes possible, though keeping proprietary software out of the image would still be the cleaner rule).

## Evidence and rollout

1. Decide between C and D (owner question 1).
2. Build the Welcome step and the choice list ([default apps epic, #23](https://github.com/alderlinux/alder/issues/23)).
3. Run the acceptance tests on the first image that boots on a reference machine; record the wrapper's limitations in the release notes and on the "not supported yet" page.
4. Add the image check that fails CI if Chrome files appear in the image.

Nothing in this RFC has been run on Alder: no image has booted yet.

## Unresolved questions

1. **Owner:** is the community wrapper acceptable as the default path (C), knowing Google does not support it and passkeys are reported broken? Or is Firefox the default with Chrome offered (D)? The drafter's recommendation is **C with D as the tested fallback**: it gives the owner the Chrome default they asked for, redistributes nothing, and reverting is one line. If first impressions matter more than the Chrome default, choose D.
2. Should Welcome keep Firefox installed alongside Chrome as a spare? Proposed: no. One browser, chosen once.
3. Does the wrapper pass the acceptance tests on KWin? Answered by running them.
4. Will the owner write to Google about preinstallation (F)?

## Decision log

2026-12-10: Direction from the owner: Chrome is the default browser "if we can get it". This draft finds that Alder cannot redistribute Chrome and proposes installing it at first run from Flathub, with Firefox as the alternative. No owner decision on the route yet.
