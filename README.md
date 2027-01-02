# Bazarr for lemonfiber

**Finds and downloads subtitles.**
Bazarr is one of the parts the stack lemonfiber ships is built from.
Without it: No automatic subtitles.

## How lemonfiber carries it

The default bundle in
[lemonfiber-plugins](https://github.com/lemonfiber/lemonfiber-plugins) pins this
repository by a revision and the digests of its manifest and its tree, and
lemonfiber compiles that tree in.
lemonfiber reaches Bazarr through the adapter this repository holds, which
speaks lemonfiber's `subtitles.fetch` contract in front of it: a Rust crate built
on the core's adapter kit, into the image `ghcr.io/lemonfiber-plugins/bazarr`,
published from every commit on `main` and from each tag the release train cuts.
lemonfiber mints the key Bazarr answers its API to, writes it into Bazarr's
starting `config/config.yaml` and into the adapter's `upstream.json`, and hands
it to nothing else.

Bazarr runs from an image this repository builds under `images/bazarr/`,
`ghcr.io/lemonfiber-plugins/bazarr/bazarr`: linuxserver.io's image at the release and digest
its `Dockerfile` pins, with `patch.py` changing three of Bazarr's files, started by
`start.sh` as a user of its own rather than by linuxserver.io's init, which starts as root.
Bazarr asks neither `api.github.com` for its release list nor `cdn.jsdelivr.net` or
`raw.githubusercontent.com` for its announcements, as it starts or later. The build fails
where a line the patch replaces is gone. A pull request changing `images/` builds it on both
platforms; each commit on `main` changing it publishes it under `main-<commit>` and
`<release>-<commit>`. Those changes are under the GNU General Public License, version 3, as
Bazarr is (`images/bazarr/NOTICE.md`).

What the adapter removes, for a flag or for a title the curator no longer holds, is only a
file whose newest entry in Bazarr's history is a fetch, and only while it is as Bazarr left
it: last changed no later than that entry, and at most five minutes before. The history knows
no more of a file than its name, so the adapter sees the library, read-only, and looks at the
file's own times: when it was written, and when it was put there, renamed or given another
owner. These stay where they are:

- a subtitle a person put beside the media or uploaded through Bazarr;
- one changed since Bazarr fetched it, by a person, or by Bazarr when somebody asks it to
  time a subtitle anew;
- one that cannot be told apart: where the library is not mounted, where Bazarr names no known
  time zone, or where its clock showed that hour twice.

The adapter reports none of what it left. Bazarr keeps no trash: what it removes is gone.

Bazarr drops a title, and its history of it, moments after the curator does, so the adapter
then finds nothing to remove. Asked while Bazarr holds the title, it names every subtitle that
is still as Bazarr left it, by the same measure, and lemonfiber remembers those and removes them
itself once the title stays gone. The adapter looks at no file outside the library.

Bazarr's analytics are off on every install. As Bazarr ships it, each subtitle placed and
each provider that throttles it is an event sent to `www.google-analytics.com`; the manifest
sets `DYNACONF_ANALYTICS__ENABLED` to `false` in Bazarr's environment, which its settings
read over its `config/config.yaml`. Bazarr writes that `false` under
`analytics` in the file itself, so an `enabled: true` already there becomes `enabled: false`.
Turning analytics on in Bazarr's own settings does not hold.

## What is here

| Path | What it is |
| --- | --- |
| `plugin.toml` | The part's manifest |
| `config/bazarr/` | The files Bazarr starts with, written into its configuration directory |
| `recordings/bazarr/` | The responses its proofs are held to |
| `src/` | The adapter |
| `conformance/subtitles.fetch@1/` | The adapter's answer to each conformance case, in front of the pinned Bazarr |
| `Dockerfile` | The adapter's image |
| `images/bazarr/` | Bazarr's own image: linuxserver.io's, patched |
| `targets.toml` | The lemonfiber its checks run against, and the core the adapter is built on |
| `proofs.json` | What those checks said, committed |

## Checks

The plugin verdict is one job of spec's
[`first-party-plugin`](https://github.com/lemonfiber/spec/blob/main/.github/workflows/first-party-plugin.yml)
workflow: the manifest as the lemonfiber `targets.toml` names reads it, every
proof against its recording, and every pinned digest. The adapter is held to its
format, its lints, its tests, full line coverage and its dependency policy, its
image runs as lemonfiber runs it, and `recordings` takes every conformance case
again against the pinned Bazarr. `just ci` runs the gates that need nothing but
this tree.

## Licence

The code and data in this repository are under the licence in `LICENSE`.
Bazarr itself is under GPL-3.0-only. This repository holds none of Bazarr's source:
`images/bazarr/` holds the changes its own image makes to linuxserver.io's, under the same
licence (`images/bazarr/LICENSE`).
