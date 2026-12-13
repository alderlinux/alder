# Search: what LocalSearch was asked, and what it said (#768)

How this was checked: the image's own LocalSearch (`localsearch-3.12.0-2.fc45`, `tinysparql-3.12.0-2.fc45`,
read from the image `main-200021a`) was run in a container made from that image, on a private session bus,
with a home folder of four small text files. **Not run: the dev VM** (another agent had it running, and the
rule is one VM at a time). So what a real desktop session adds is not seen: the settings the person's
`dconf` holds, the miner's extractor, and so, **content search was not exercised against the index**: in the
container the extractor is not started (the miner starts it itself through a socket we did not provide), so
file contents were never indexed; names were. The content query is the form the documentation gives
(`fts:match`) and is tested against the recorded shape only.

## The interface

| Question | Answer, as observed |
| --- | --- |
| Bus name | `org.freedesktop.LocalSearch3` (also `org.freedesktop.Tracker3.Miner.Files`, the old name, owned by the same process) on the session bus |
| The endpoint | object `/org/freedesktop/Tracker3/Endpoint`, interface `org.freedesktop.Tracker3.Endpoint`: `Query(s, h, a{sv}) -> as`, `Serialize(s, h, i, i, a{sv})`, `Update*`, `Deserialize`, signal `GraphUpdated` |
| What `Query` returns | the variable names; the rows go down the file descriptor in a binary form of the library's own (`02 00 00 00 ...`, strings after offsets). Not read: it is not documented as a wire format |
| What `Serialize` returns | with flags `0` and format `2` (JSON-LD): the `CONSTRUCT` result as `{"@context": ..., "@graph": [{"@id": <url>, "nie:url": <url>}, ...]}`. Flags `2`, format `0` timed out. **Used**: plain JSON, read with `serde_json` |
| Names | `CONSTRUCT { ?f nie:url ?u } WHERE { ?f a nfo:FileDataObject ; nie:url ?u ; nfo:fileName ?n . FILTER(CONTAINS(LCASE(?n), LCASE("text")) && STRSTARTS(?u, "file:///folder/")) } LIMIT n`. Files **and folders** are both `nfo:FileDataObject` with `nfo:fileName` (`nfo:Folder` is not a type of the data object: a query on it returned nothing) |
| Full text | `... ?f fts:match "word word*"` (the documented form). Plain words and a trailing `*` were accepted; a quoted phrase was refused. Words are made of letters and digits only, so no operator reaches the query |
| Is a folder indexed | the settings schema `org.freedesktop.Tracker3.Miner.Files`, key `index-recursive-directories` (and `index-single-directories`), read through GSettings; `$HOME` and `&DOCUMENTS` and the other user directories are expanded. A folder indexed without its subfolders is walked instead |
| Is it still indexing | `org.freedesktop.Tracker3.Miner` `GetStatus` on `/org/freedesktop/Tracker3/Miner/Files`: `"Idle"` when settled. The call also tells whether the indexer is running |
| Never started from here | every call is made with `NO_AUTO_START`. With the indexer stopped, `BusIndex::folders` failed, the search walked, the end said `Unavailable`, and the name was still unowned afterwards (`live_absent_index`) |

## What the defaults are (a correction to the RFC)

The schema's defaults in the image are `index-recursive-directories = ['$HOME']` and
`index-single-directories = []`: **all of Home, not the well-known folders**, and a file under
`~/Groves/rust` was indexed like any other. `ignored-directories-with-content` is `['.trackerignore', '.git',
'.hg', '.nomedia']`, so a folder holding a repository is not indexed. A home folder under `/tmp` was not
indexed at all (the same files under `/var` were). The adapter therefore:

- asks the index about every indexed folder that is the query's folder, inside it or below it;
- **never trusts the index inside a grove's home**: it drops index candidates there and walks `~/Groves`
  itself, so the RFC's test 8 (a grove's file found, with its chip, "searched by walking") holds whatever the
  index holds;
- checks each candidate on disk by the walk's own rule, so a stale entry is dropped.

## Seen, and where

- `crates/alder-search/tests/live.rs` (`live_localsearch`, `live_absent_index`), run by hand in that container
  with the binary built in `alder-buildenv:6`: the indexed folder was reported, the candidate came back, the
  hit was delivered and the end said `Answered`; with the indexer stopped, `Unavailable` and a walk.
- `crates/alder-search/tests/fixtures/names-answer.jsonld`: the recorded answer the unit tests read.
- Not seen: content hits from the index; `StillIndexing` against a real crawl (the status string is only read);
  a removable drive, a network place, a phone.
