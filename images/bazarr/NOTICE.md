# What this image changes in linuxserver.io's Bazarr image

This image is `lscr.io/linuxserver/bazarr` at the release and digest its `Dockerfile` names,
as linuxserver.io ships it, with three of Bazarr's files changed by `patch.py` beside this
file, and started as a user of its own:

- `bazarr/main.py` and `bazarr/init.py`: as it starts, Bazarr asks neither
  `api.github.com` for its release list nor `cdn.jsdelivr.net`, or
  `raw.githubusercontent.com` where that fails, for its announcements, and checks for no
  update of itself;
- `bazarr/app/scheduler.py`: it schedules none of those three tasks, so it asks for neither
  every few hours either;
- `/usr/local/bin/lemonfiber-bazarr`, `start.sh` beside this file: it starts Bazarr itself,
  with `--no-update` as linuxserver.io's start does, under `catatonit`, as the user the
  container runs as, `1000:1000` unless it is given another. linuxserver.io's init, which
  starts as root and hands `/config` to its own user, is not run. The container is stopped
  with `SIGINT`, which `catatonit` hands to Bazarr and the process it starts alike: Bazarr
  closes its database and its web server, and the stop Bazarr reports as asked for, its
  status `-100`, ends the container with `0`.

Bazarr shows no releases and no announcements. The build fails where any line `patch.py`
replaces is not there exactly once, or where a changed file no longer compiles. Nothing else
of linuxserver.io's or Bazarr's is changed.

Bazarr is under the GNU General Public License, version 3, and so are these changes,
`patch.py` and `start.sh`: see `LICENSE` beside this file. Each change's date is the commit
that made it in <https://github.com/lemonfiber-plugins/bazarr>, which holds their source and
the `Dockerfile`; Bazarr's is at <https://github.com/morpheus65535/bazarr>, and
linuxserver.io's image's at <https://github.com/linuxserver/docker-bazarr>.
