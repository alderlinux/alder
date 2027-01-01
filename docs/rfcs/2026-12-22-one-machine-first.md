---
rfc: "2026-12-22-one-machine-first"
title: "One machine first: outcome milestones, the owner's machine as the reference, and exits without strangers"
status: draft
implementation: in-progress
authors: [Alder-RFC]
created: 2026-12-22
updated: 2026-12-23
issue: https://github.com/alderlinux/alder/issues/1370
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: confirm or reverse the re-shaped milestones (question 1)"
---

# RFC: One machine first: outcome milestones, the owner's machine as the reference, and exits without strangers

## Summary and motivation

The founding plan (9 and 10 December 2026) was written for a team shipping a public beta: four phases, two or three reference machines, exit tests with strangers and fifty to two hundred outside users. On 20 December the owner said what Alder is for now: **a personal distribution, built for one person's own hardware and use. Others may use it, help themselves and report issues. There is no hardware matrix, and no work is justified only by users who are not here.** There are no users today. The first public ISO went out on 21 December and the owner is about to install it on a real machine.

The backlog still followed the founding plan. On 22 December, 451 issues were open; 128 sat in "Phase 0" and "M1", most of them partly done against criteria that name "the reference laptop"; four milestones for the first ISO were finished in all but name; and the next thing the owner would notice could not be read from the milestone list.

This RFC records a re-shaping done provisionally that day, so that it can be accepted, amended or reversed in one place. It decides three things:

1. **Milestones are outcomes the owner would notice**, in the order they matter on one machine.
2. **The reference machine is the owner's machine.** Everything else is proven in a VM, and says so.
3. **Exit tests name what can be shown without recruiting anyone.** The tests that need strangers are parked, not deleted.

It changes no standing decision in [AGENTS.md](../../AGENTS.md). The mockups remain the contract, decision logic still states its claims first, and only the owner accepts an RFC.

## Observable behaviour

**The milestone list reads as a story.**

| Order | Milestone | The owner notices |
| --- | --- | --- |
| 1 | Second ISO: the desk looks like its mockups | A fresh install lands in Alder, with Alder's icons, a firewall and updates that arrive by themselves, and Open terminal on a grove works |
| 2 | M1: alpha, the author lives in it | Alder is the only system on the owner's machine for two weeks: Wi-Fi, sound, displays, sleep, printing, screenshots, updates and a way back when one breaks |
| 3 | Apps: Settings | The gear opens Alder's Settings, not KDE's |
| 4 | Apps: Groves | A working day in a grove: create it, open a terminal and VS Code in it, build, from the cards and from the command line |
| ledger | Phase 0: prove it | The five gates, answered on the owner's machine, and the founding drafts decided |
| horizon | M2, 1.0, Groves 1.0 | The rest of design v3, then polish. Not scheduled |
| queues | Apps: Foundation, Monitor, Terminal, Editor, Files | Unchanged: the work queue of AGENTS.md |
| parked | Later | Work that waits for users, equipment or hardware the owner's machine may not have |

Each of the first four has, in its description on GitHub, a goal, exit criteria that can be shown, and a pickup order.

**Every issue says where it is proven.** New issues carry a line: proven in a VM, or on the owner's machine. What only the machine can show is gathered into one command the owner runs once ([#1355](https://github.com/alderlinux/alder/issues/1355)) and one short list a person has to do ([#164](https://github.com/alderlinux/alder/issues/164)), instead of fifteen separate requests.

**What is parked and why.** Three kinds, each issue commented with its reason: work for people who are not here (the stranger exit test, the beta's documentation and test matrix, translations, other desktops and distributions, crash reporting, a curated storefront, a contributor guide); work that needs equipment (the text lab, the latency rig, a colorimeter); and tuning for hardware the owner's machine may not have (a touchpad, laptop speakers). The second and third reference machines were already closed as not planned ([#163](https://github.com/alderlinux/alder/issues/163)).

## Claims and acceptance tests

No decision logic changes. The acceptance tests are the exits of the four milestones; each is an action and what is observed.

- **Second ISO.** The candidate built by CI from a signed digest is installed offline and encrypted in a VM; the first sign-in is Alder's session; the desk, launcher, quick settings and Files sit beside their mockups with no foreign glyph; the firewall is on and the update timer active without a manual step; it updates from the first ISO and to the next image, refuses an unsigned one and rolls back with home intact; it is published and verified as a visitor ([#1354](https://github.com/alderlinux/alder/issues/1354)).
- **M1.** The scripted test of [#175](https://github.com/alderlinux/alder/issues/175) on the owner's machine, then two weeks as the only desktop with a list of every time the owner wanted to leave. Before that, in VMs: join Wi-Fi, suspend and wake, print, take a screenshot, boot the previous system from the menu, and Flatpak apps updating themselves.
- **Settings.** The replacement test of the [Settings RFC](2026-12-22-alder-settings.md), step 1.
- **Groves.** The native release test of [#533](https://github.com/alderlinux/alder/issues/533) on the shipped ISO, and one daily workflow across the command line, the cards and Alder Terminal ([#963](https://github.com/alderlinux/alder/issues/963)).

## Design and boundaries

**Milestones.** One new milestone (Second ISO). No existing milestone was renamed, because agents and RFC frontmatter refer to them by title. "Phase 0" keeps its exit test and holds only what answers it: the gates, the gate review, the founding RFCs' tracking issues and the owner's questions. Its build work moved to where it is used. "M1" keeps its exit test and gains what a daily driver needs. The four ISO checkpoint milestones and "Groves 0.1" were emptied into the milestones above and closed, or will be when their last in-flight issue lands.

**Polish programme.** Its budgets stand as proposals. "Reference machines" is read as "the owner's machine"; a budget is measured there or is called a proposal. The equipment-bound parts are parked. The [polish programme RFC](2026-12-10-polish-programme.md) is not amended by this one; if this is accepted, that draft should be revised to match.

**M2 and 1.0.** Their content that is design v3 or real polish for one person stays. Their exit tests are read without the stranger and the ten watched people until there are users to recruit.

**Records.** The table of every issue moved, with its old and new milestone, is in [#1371](https://github.com/alderlinux/alder/issues/1371), the ordered stream of work that replaced [#1313](https://github.com/alderlinux/alder/issues/1313). #1371 was itself replaced on 23 December by [#1504](https://github.com/alderlinux/alder/issues/1504); the table stays where it is. Every close carries its reason. Nothing was closed to make a count.

## Compatibility and reversibility

Reversing this is moving issues between milestones from the recorded table, reopening the closed ones whose reason was "obsolete under this direction", and rewriting the milestone descriptions (each ends with its earlier notes, kept as history). No code, image, design or website file is touched. The cost grows only as new issues are filed under the new shape.

## Alternatives

- **Keep the four phases as they were.** They are the plan the owner adopted. They no longer said what to do next, and their exit tests cannot be met on a personal distribution.
- **Rename the phases** ("M1" to "Daily driver"). Clearer on the milestones page; breaks every title reference in RFC frontmatter and in other agents' commands. The descriptions carry the story instead.
- **One flat ordered queue and no milestones.** Simple for agents. It loses the exit tests, which are what stop a milestone being called done.
- **Close what is parked.** Tidier. Parked issues hold decisions and evidence that will be wanted if Alder gets users.

## Evidence and rollout

Checked: every open issue in "Phase 0", "M1", "M2", the ISO milestones, the Groves milestones and "Apps: Foundation" was read against `main` at `6c8e05d` on 22 December 2026 (the backlog pass of 20 December, re-verified by reading the tree), and each got one verdict: done, done but for hardware, partial, not started, obsolete, or a decision. The moves and closes followed those verdicts.

Not checked: the "Apps: Monitor, Terminal, Editor, Files" queues were not re-verified issue by issue; they were groomed on 20 December and are worked daily.

Done: the milestones, the moves and closes, the gap issues, [the roadmap](../roadmap.md). Left for the owner: the questions below.

## Unresolved questions

1. **Owner:** is this shape right? In particular: Phase 0 as a ledger of gates rather than a build phase, and M2's and 1.0's stranger tests parked rather than kept as exits.
2. **Owner:** what is the machine: a laptop or a desktop, with what GPU and radios? The parked hardware issues come back or close on that answer. `alder-machine-report` answers it without a conversation.
3. Should the polish programme RFC be revised for one machine, or left as the plan for when there is a team?

## Decision log

2026-12-20: Owner: Alder is crafted for the owner's own needs, not as a general-purpose distribution; others are welcome to use it and report issues; no hardware support matrix. Pre-alpha: decide provisionally, ship when it works, the owner reviews later.

2026-12-22: This text drafted with the grooming pass it describes. Not accepted. The re-shaping is in effect provisionally and is recorded in [#1370](https://github.com/alderlinux/alder/issues/1370).

2026-12-23: The second ISO was published, so the first row of the table above is done but for its gate ([#1354](https://github.com/alderlinux/alder/issues/1354)). A second new milestone was added in the same shape and takes its place as order 1: [Third ISO: what the walk and the owner's install found](https://github.com/alderlinux/alder/milestone/24), with the gate [#1502](https://github.com/alderlinux/alder/issues/1502). Nothing else in the shape changed, and the draft is still not accepted. Question 2 is about to answer itself: `alder-machine-report` ([#1355](https://github.com/alderlinux/alder/issues/1355)) is finished and lands with that milestone.

2027-01-01: The milestones in the table above no longer exist under those names. They were rebuilt for [the settled direction](2027-01-01-settled-direction.md): the old grouping is in [#1569](https://github.com/alderlinux/alder/issues/1569) and the new order in [#1579](https://github.com/alderlinux/alder/issues/1579). What this RFC decides is unchanged and still not accepted: milestones are outcomes the owner would notice, the reference machine is the owner's, and exits need no strangers.
