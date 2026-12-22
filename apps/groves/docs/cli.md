# The `groves` command

What the command does today. Making, starting, stopping and updating a grove from the command line are [planned](https://github.com/alderlinux/alder/issues/961). The contract behind it is the [one lifecycle writer RFC](../../../docs/rfcs/2026-12-14-groves-authority.md).

| Command | What it does |
| --- | --- |
| `groves` | Open Groves, or raise its window |
| `groves --grove NAME` | The same, on that grove's page |
| `groves [--json] list` | Every grove: name, kind, state, default |
| `groves [--json] show NAME` | One grove |
| `groves [--json] doctor` | Check the session bus, the service, Groves' list of groves and Podman |
| `groves enter NAME [--expect ID]` | A shell in the grove, starting it first |
| `groves run NAME [--expect ID] -- PROGRAM [ARG…]` | One program in the grove, with its output and exit status |
| `groves default` | Print the grove new terminals open in; needs no bus |
| `groves default set NAME`, `groves default clear` | Change it |
| `groves --version`, `groves --help` (`-h`) | Answer offline |

Anything else is a usage error. It never opens a window.

## Reading

`list`, `show` and `doctor` need no display, only the logged-in user's session bus (over SSH too). `list` and `show` start the Groves service if it is not running; `doctor` starts nothing. None of the three turns on Podman's socket, installs a file, checks for package updates or repairs anything.

```console
$ groves list
NAME  KIND     STATE          DEFAULT
rust  managed  running        yes
web   adopted  stopped        -

$ groves show rust
name     rust
kind     managed
state    running
default  yes

$ groves doctor
bus       ok              the session bus
service   ok              running, interface 4
store     ok              2 groves
engine    ok              Podman 5.7.0
```

Results are on stdout; everything else is on stderr, with no colour or other terminal controls. With no grove, `list` prints nothing on stdout and says so on stderr. When `doctor` knows a command that may help, it prints it on stderr and does not run it.

## JSON

`--json`, before the verb, prints one line: `version` (now 1), `command`, and `result` or `error` (the other is `null`). Later versions of Groves may add fields within version 1.

```console
$ groves --json list
{"command":"list","error":null,"result":[{"default":true,"kind":"managed","name":"rust","state":"running"}],"version":1}

$ groves --json show nowhere
{"command":"show","error":{"code":"not-found","step":"select"},"result":null,"version":1}
```

| Result of | `result` |
| --- | --- |
| `list` | An array of rows: `name`, `kind` (`managed`, `adopted`), `state` (`creating`, `stopped`, `running`, `updating`, `error`, `image-missing`, `deleting`), `default` |
| `show` | One row |
| `doctor` | `components`: `bus`, `service`, `store` and `engine`, each with `status` and `detail`. Branch on `status`; `detail` is for people |

An `error` has a `code` (`not-found`, `unavailable`, `incompatible`, `starting`, `engine`, `store`, `malformed`, `environment`) and the `step` that failed (`bus`, `service`, `store`, `engine`, `select`). A usage error has no JSON.

`status` is `ok` or, for `bus`: `unavailable`; `service`: `missing`, `incompatible`, `failed`, `not-answering`, `unknown`; `store`: `unreadable`; `engine`: `socket-off`, `not-installed`, `docker-only`, `too-old`, `missing-subids`, `unreachable`.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | A result, an empty list included |
| 1 | Podman, the list of groves or the operation failed, or its outcome is not known |
| 2 | Usage, a malformed name, or `HOME` is not set |
| 3 | There is no grove of that name |
| 4 | No session bus or service, one too old, or still starting at the deadline |
| 5 | Refused: the grove is busy or was replaced |
| 130 | Cancelled |

`run` exits with the program's own status. `groves default` alone exits 1 when no grove is chosen. `doctor` exits 4 for a bus or service problem, otherwise 1 for any other.
