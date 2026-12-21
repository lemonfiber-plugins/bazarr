# SPDX-License-Identifier: GPL-3.0-only
"""Bazarr asking nobody for its release list or its announcements."""

import pathlib
import py_compile
import sys

ROOT = pathlib.Path("/app/bazarr/bin")
INIT = "bazarr/init.py"
MAIN = "bazarr/main.py"
SCHEDULER = "bazarr/app/scheduler.py"

CHANGES = (
    (
        INIT,
        """if not os.path.exists(os.path.join(args.config_dir, 'config', 'releases.txt')):
    from app.check_update import check_releases
    check_releases(startup=True)
    logging.debug("BAZARR Created releases file")

if not os.path.exists(os.path.join(args.config_dir, 'config', 'announcements.txt')):
    from app.announcements import get_announcements_to_file
    get_announcements_to_file(startup=True)
    logging.debug("BAZARR Created announcements file")

""",
        "",
    ),
    (
        MAIN,
        """# Check for new update and install latest
if args.no_update or not settings.general.auto_update:
    # user have explicitly requested that we do not update or is using some kind of package/docker that prevent it
    check_releases(startup=True)
else:
    # we want to update to the latest version before loading too much stuff. This should prevent deadlock when
    # there's missing embedded packages after a commit
    check_if_new_update()

""",
        "",
    ),
    (
        MAIN,
        """get_announcements_to_file(startup=True)

""",
        "",
    ),
    (
        SCHEDULER,
        """    def __update_bazarr_task(self):
        if not args.no_update and os.environ["BAZARR_VERSION"] not in ['', 'unknown']:
            task_name = 'Update Bazarr'

            if settings.general.auto_update:
                self.aps_scheduler.add_job(
                    check_if_new_update, 'interval', hours=6, max_instances=1, coalesce=True,
                    misfire_grace_time=15, id='update_bazarr', name=task_name, replace_existing=True)
            else:
                self.aps_scheduler.add_job(
                    check_if_new_update, 'cron', year=in_a_century(), hour=4, id='update_bazarr', name=task_name,
                    replace_existing=True)
                self.aps_scheduler.add_job(
                    check_releases, 'interval', hours=3, max_instances=1, coalesce=True, misfire_grace_time=15,
                    id='update_release', name='Update Release Info', replace_existing=True,
                    kwargs=dict(wait_for_completion=True))

        else:
            self.aps_scheduler.add_job(
                check_releases, 'interval', hours=3, max_instances=1, coalesce=True, misfire_grace_time=15,
                id='update_release', name='Update Release Info', replace_existing=True,
                kwargs=dict(wait_for_completion=True))

        self.aps_scheduler.add_job(
            get_announcements_to_file, 'interval', hours=6, max_instances=1, coalesce=True, misfire_grace_time=15,
            id='update_announcements', name='Update Announcements File', replace_existing=True,
            kwargs=dict(wait_for_completion=True))
""",
        """    def __update_bazarr_task(self):
        return
""",
    ),
)


def main(root: pathlib.Path = ROOT) -> int:
    texts = {name: (root / name).read_text(encoding="utf-8") for name, _, _ in CHANGES}
    for name, old, new in CHANGES:
        found = texts[name].count(old)
        if found != 1:
            print(f"{name}: the lines this patch replaces are there {found} times, not once", file=sys.stderr)
            return 1
        texts[name] = texts[name].replace(old, new)
    for name, text in texts.items():
        (root / name).write_text(text, encoding="utf-8")
        py_compile.compile(str(root / name), doraise=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
