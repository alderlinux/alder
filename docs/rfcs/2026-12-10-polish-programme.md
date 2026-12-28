---
rfc: "2026-12-10-polish-programme"
title: "The polish programme: finish, measured on named hardware"
status: draft
implementation: not-started
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/14
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: name the reference machines"
---

# RFC: The polish programme: finish, measured on named hardware

## Summary and motivation

A design language and a list of features do not make a desktop feel finished. Sharp and consistent text, colour that is right, motion that follows the hand, speakers that do not sound thin, a touchpad tuned for the machine, and no flicker between the power button and the desktop: that is what people mean when they say a computer feels good. Stock distributions cannot do this work because they do not choose hardware. Alder can, and it is the main reason Alder is worth building.

"Sharp" and "smooth" cannot be judged in general. They can be judged on a specific panel at a specific scale with a specific GPU. So the programme starts with a decision that is not technical: **name two or three reference machines, and treat everything else as unsupported until someone adopts it.** Every item below is then a test on those machines whose result is a photograph, a recording or a number.

Polish that depends on goodwill is cut first. This RFC makes it a standing part of every milestone, with budgets a milestone can fail.

## Observable behaviour

On a reference machine:

- Text in the shell, in Alder's and GNOME's apps, in Ghostty, in Chrome and in VS Code has one texture: the same antialiasing, a matched weight and contrast.
- The display runs at an integer scale by default, with a measured colour profile on.
- Keys, pointer and gestures respond inside stated budgets, and no transition misses a frame.
- Everything that moves starts from the thing that was touched, can be interrupted and reversed, and is over within 250 ms. Reduce motion is honoured everywhere.
- The speakers have a tuned profile. The touchpad's speed, tap and palm rejection are set for that model. A swipe scrolls about the same distance in every default app.
- From the firmware logo to the desktop there is one look, one scale and no flash of black or of a text console. The lock screen, the login screen, the disk unlock prompt, the file chooser and the authentication dialog are in Alder's type and colours. The cursor is one size everywhere.
- When something is wrong (no network, disk full, an app not responding, an update failed, a grove failed to start, the shell itself restarted), the system says what happened, what it will do and how to undo it, in a surface that was designed.
- Suspend, resume, battery, webcam, fingerprint and video decoding work, and the release notes say so per machine.

Off the reference machines Alder runs, and promises less. Each release publishes what was tested where.

## Claims and acceptance tests

No kernel decision logic. The acceptance tests are budgets and golden samples. **A milestone that misses a budget on reference hardware does not close.**

### Budgets (to be revised after the first measurements)

| Measure | Budget on reference hardware |
| --- | --- |
| Key press to character on screen in Ghostty, 60 Hz panel | Under 35 ms at the 95th percentile |
| Pointer motion to cursor motion | Within one refresh |
| `Super` to the launcher accepting keys | Under 80 ms, and no typed key lost |
| Opening and closing a shell panel | No missed frame at the panel's refresh rate |
| Workspace gesture | Follows the fingers one to one; no missed frame |
| Dragging and resizing the default apps' windows | No missed frame |
| Shell memory, idle | Stated and tracked per release |
| Shell CPU, idle | Zero wake-ups per second when nothing changes |

### Golden samples, kept in the repository

- **Text lab photographs:** fixed strings at 11, 13, 15 and 19 px, light on dark and dark on light, rendered by each stack on the default desk (GTK, Chromium, Ghostty, the shell, the QML lock screen) at scales 1, 1.25, 1.5 and 2 on each reference panel, photographed with a macro lens.
- **Transition recordings** at 120 frames per second, stepped through frame by frame.
- **Latency numbers** from a click-to-photon rig.
- **The hardware checklist** results per machine.

A change to fonts, FreeType, GTK, Chromium's flags, KWin's effects or the base image is judged against the samples of the last release.

## Design and boundaries

### Reference hardware

A proposed set; the models are the owner's choice:

- a laptop whose panel is made for scale 2 (the 13.5-inch 2880 × 1920 class);
- a common laptop at scale 1 (a 14-inch 1920 × 1200 panel), because that is what most people have and where Linux text looks worst;
- a desktop with a 4K monitor at scale 2 and a 1440p monitor at scale 1, on a discrete GPU.

Per machine, a written checklist run at every release: suspend and resume (lid, idle, low battery), resume with an external monitor attached and detached, battery drain asleep overnight, battery life on a fixed browsing loop, fingerprint, webcam, speakers, microphone, Bluetooth, docking, external displays at mixed scales, fan behaviour, hardware video decoding in Chrome.

### Text

- **One antialiasing mode: greyscale**, with slight hinting. GTK 4 has no subpixel mode, so greyscale is the only choice that can be the same everywhere.
- **Tune Chromium to GTK, not the reverse.** Chrome and VS Code are started through Alder's desktop entries, so their text gamma and contrast switches can be set there.
- **Choose weights for the renderer Alder has**, in the design: no thin text on dark surfaces, nothing under 12 px on dark.
- **Static font files as well as variable ones**, until every stack on the desk is confirmed to handle the variable axes.
- **Integer scale by default** on reference hardware. Fractional scales are offered and described plainly as less sharp.
- **Not done:** FreeType stem darkening switched on globally; subpixel antialiasing; a promise of another system's text. The promise is one consistent, well-chosen texture.

### Colour

- A measured ICC profile for each reference panel, on by default.
- Untagged content verified to display as sRGB on each panel.
- HDR available in Settings and off by default until the reference machines are checked for KWin's known regressions.
- Night light on a schedule with a warm default.
- The palette and wallpapers are authored in sRGB, and the tokens file says so.

### Latency, frame pacing and motion

- A click-to-photon rig (a microcontroller, a photodiode and a switch), KWin's frame statistics, and a high-speed camera for gestures.
- **A motion specification in the tokens:** a small set of named curves and durations used by the shell, the KWin effects and the apps alike.
- **KWin effects in Alder's curves** ([KWin platform](2026-12-10-kwin-platform.md)): window open and close, maximise, minimise to the taskbar entry, workspace slide, the overview.
- Gestures track the fingers exactly and settle with a spring that takes the release velocity.

### Sound and input

- A measured equalisation profile per reference laptop, shipped as a PipeWire filter.
- A small set of system sounds designed with the identity, quiet by default and off in do not disturb.
- Microphone noise suppression as a toggle; Bluetooth codec defaults checked.
- Per-device touchpad settings; scroll distance compared across GTK apps, Chrome and VS Code and adjusted where possible.

### The seams

Boot splash, disk unlock, login and lock in one look at one scale; KWin's decoration matched to libadwaita's radius, shadow and buttons; one cursor size across the login screen, the shell, GTK apps, Chromium and X11 apps; one file chooser and one authentication dialog; light and dark reaching GTK, Qt, Chromium and Electron apps at the same moment.

### Defaults and error states

- A written decision, with its reason, for each default: font sizes, scale, natural scrolling, tap to click, the window button layout, what `Super` does, the screenshot key, clipboard history, the browser's first-run state, the terminal's font and palette, autostart of nothing.
- Every error and waiting state in the list above is designed and written with the same care as the main surfaces, and has a mockup.

### Making it stick

1. **Every milestone carries a polish section** beside its mockups: the measurements for the surfaces it touched, with photographs, recordings and numbers. Design parity is extended to cover it ([design parity](../design-parity.md)).
2. **A paper-cuts budget:** one fifth of each cycle spent on small defects found by using the system, chosen by the owner.
3. **Golden samples in the repository**, so a regression is visible.

## What was checked

From the independent review's reading on 10 December 2026; nothing was measured.

- GTK 4 renders greyscale text only. Chromium's text gamma and contrast are command-line switches on Linux. FreeType's documentation warns that stem darkening looks heavy without gamma-correct blending.
- KWin has colour management, ICC profiles with HDR, and night light.
- Two published measurements of KWin's input latency in 2026 used a photodiode rig and reported best cases of a few milliseconds. No cross-compositor comparison exists in public.
- Fedora ships Mesa without H.264 and HEVC decoding; how the image gets it is undecided.
- The review's own spike found one stack (GPUI) drawing variable fonts at a single weight, which is why static files are kept.

**Not verified:** every budget above is a proposal with no measurement behind it. No number in Alder's documents about latency, frame time, memory or power comes from a test.

## Compatibility and reversibility

Budgets and defaults can be revised by a recorded change. A reference machine can be retired with notice in the release notes. Profiles and tuning are data in the image and can be removed.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Support hardware broadly and polish none | What every stock distribution does. It is the thing Alder exists to do differently. |
| Polish at the end, before 1.0 | Rejected: it is cut when time is short, and regressions go unseen without samples. |
| Judge by eye, without rigs and photographs | Rejected: "feels laggy" cannot be tracked or regressed against. |
| Sell or bless one machine only | Possible later. Two or three machines keep the work honest across scales and GPUs. |

## Evidence and rollout

- **Phase 0:** name the machines; build the text lab and take the first photographs (a gate); build the latency rig; write the motion tokens; the first KWin effect.
- **M1:** integer scale and greyscale defaults; Chromium tuned; the colour profile for the first laptop; touchpad and speaker tuning for it; the seams from login to desktop; the defaults document; the hardware checklist run on each release.
- **M2:** every budget measured and met on two machines; every error state designed and built; system sounds; HDR checked; the second machine tuned.
- **1.0:** the third machine; hibernate or its stated absence; the full checklist on every release.

Tracked by the [polish programme epic, #27](https://github.com/alderlinux/alder/issues/27) and its five sub-epics.

## Unresolved questions

1. **Owner:** which machines?
2. Who owns a colorimeter, a measurement microphone and the latency rig, and where do the measurements happen?
3. Are the budgets right? They are revised after the first measurements, by a recorded change.
4. How does the image get hardware video decoding within Fedora's and Alder's rules for what may be in the image?
5. Which power daemon per machine?

## Decision log

2026-12-10: The independent review found polish absent from the plan and proposed this programme.

2026-12-10: Owner approved the polish programme: reference hardware, the text lab, colour profiles, latency and motion budgets, speaker tuning, touchpad tuning, the seams and error states. The first text-lab photographs are a Phase 0 gate.

2026-12-10: This text drafted. Not yet accepted.

2026-12-28: Concrete 1×/2× font crispness, color contrast, concentric geometry, and blur/grain fixes surfaced by the visual audit are drafted in [Visual crispness and materials](2026-12-28-visual-crispness-and-materials.md).
