"""A real Radarr, a real Bazarr and one adapter in front of it: which subtitle files a forget removes.

  probe-bazarr-forget.py <work dir> <bazarr image> <bazarr's user: uid|puid> <adapter image> <id kind: text|number> <expected left after a forget, comma separated>
"""
import datetime, json, os, pathlib, re, secrets, subprocess, sys, time, urllib.error, urllib.parse, urllib.request, zoneinfo

WORK, BAZARR, USER, ADAPTER, KIND, LEFT = sys.argv[1:7]
WORK, LEFT = pathlib.Path(WORK), sorted(LEFT.split(","))
RADARR = os.environ["RADARR"]
KEY, PLUGIN = secrets.token_hex(16), secrets.token_hex(16)
UID = f"{os.getuid()}:{os.getgid()}"
TMDB, NAME = 10331, "Night of the Living Dead (1968)"
FILM = WORK / "data/movies" / NAME
ZONE = "Europe/Amsterdam"


def run(*args, **more):
    return subprocess.run(args, check=True, text=True, capture_output=True, **more).stdout.strip()


def ask(method, url, body=None, headers=None, tries=1):
    data = None if body is None else json.dumps(body).encode()
    for left in range(tries, 0, -1):
        request = urllib.request.Request(url, data=data, method=method, headers={"Content-Type": "application/json", **(headers or {})})
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                text = answer.read().decode()
                return json.loads(text) if text.strip()[:1] in "[{\"ntf0123456789" and text.strip() else text
        except urllib.error.HTTPError as refused:
            why = f"{method} {url.split('?')[0]}: {refused.code} {refused.read()[:300]!r}"
        except OSError as unreachable:
            why = f"{method} {url.split('?')[0]}: {unreachable}"
        if left > 1:
            time.sleep(3)
    raise SystemExit(why)


radarr = lambda method, path, body=None, tries=1: ask(method, f"http://127.0.0.1:7878{path}", body, {"X-Api-Key": KEY}, tries)
bazarr = lambda method, path, tries=1: ask(method, f"http://127.0.0.1:6767{path}", None, {"X-API-KEY": KEY}, tries)


def contract(operation, body, tries=1):
    return ask("POST", f"http://127.0.0.1:8080/lemonfiber/subtitles.fetch/v1/{operation}", body, {"Authorization": f"Bearer {PLUGIN}"}, tries)


def start():
    for one in ("data/movies", "radarr", "bazarr/config", "adapter"):
        (WORK / one).mkdir(parents=True)
    FILM.mkdir(parents=True)
    sound = ["-f", "lavfi", "-i", "sine=duration=60"]
    tracks, maps = [], ["-map", "0:v", "-map", "1:a"]
    for at, (code, tag) in enumerate((("en", "eng"), ("fr", "fre"), ("de", "ger"))):
        track = WORK / f"{code}.srt"
        track.write_text("".join(f"{n}\n00:00:{n:02},000 --> 00:00:{n:02},900\n{code} line {n}\n\n" for n in range(1, 50)))
        tracks += ["-i", str(track)]
        maps += ["-map", str(at + 2), f"-metadata:s:s:{at}", f"language={tag}"]
    run("ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=60:size=320x240:rate=10", *sound, *tracks, *maps, "-c:v", "libx264", "-c:a", "aac", "-c:s", "srt", str(FILM / f"{NAME}.mkv"))
    started = pathlib.Path("config/bazarr/config/config.yaml").read_text()
    (WORK / "bazarr/config/config.yaml").write_text(re.sub(r"\{\{secret:upstream-key\}\}", KEY, started))
    (WORK / "adapter/lemonfiber.key").write_text(PLUGIN)
    (WORK / "adapter/upstream.json").write_text(json.dumps({"api_key": KEY}))
    run("docker", "network", "create", "probe")
    data = ("-v", f"{WORK}/data:/data")
    ids = ("-e", f"PUID={os.getuid()}", "-e", f"PGID={os.getgid()}")
    run("docker", "run", "-d", "--name", "radarr", "--network", "probe", *ids, "-e", f"RADARR__AUTH__APIKEY={KEY}", "-p", "7878:7878", *data, "-v", f"{WORK}/radarr:/config", RADARR)
    who = ids if USER == "puid" else ("--user", UID)
    run("docker", "run", "-d", "--name", "bazarr", "--hostname", "bazarr", "--network", "probe", *who, "-e", "DYNACONF_ANALYTICS__ENABLED=false", "-e", f"TZ={ZONE}", "-p", "6767:6767", *data, "-v", f"{WORK}/bazarr:/config", BAZARR)
    sees = ("-v", f"{WORK}/data:/data:ro") if KIND == "text" else ()
    run("docker", "run", "-d", "--name", "bazarr-adapter", "--network", "probe", "--user", UID, "--read-only", "--cap-drop", "ALL", *sees, "-p", "8080:8080", "-v", f"{WORK}/adapter:/config:ro", ADAPTER)
    radarr("GET", "/api/v3/system/status", tries=60)
    radarr("POST", "/api/v3/rootfolder", {"path": "/data/movies"}, tries=5)
    print("Bazarr", bazarr("GET", "/api/system/status", tries=60)["data"]["bazarr_version"], "Radarr", radarr("GET", "/api/v3/system/status")["version"])


def add():
    found = radarr("GET", f"/api/v3/movie/lookup/tmdb?tmdbId={TMDB}", tries=10)
    found |= {"rootFolderPath": "/data/movies", "path": f"/data/movies/{NAME}", "qualityProfileId": 1, "monitored": True, "addOptions": {"searchForMovie": False}}
    film = radarr("POST", "/api/v3/movie", found)["id"]
    try:
        until("Radarr has the film's file", lambda: radarr("GET", f"/api/v3/movie/{film}")["hasFile"], 120)
    except SystemExit:
        for one in radarr("GET", f"/api/v3/manualimport?folder={urllib.parse.quote(f'/data/movies/{NAME}')}&movieId={film}&filterExistingFiles=false"):
            print("  Radarr on", one.get("name"), [why["reason"] for why in one.get("rejections", [])])
        raise
    return film


def until(what, holds, seconds, now=lambda: ""):
    began = time.time()
    while time.time() - began < seconds:
        if holds():
            return time.time() - began
        time.sleep(1)
    raise SystemExit(f"not within {seconds} s: {what}; {now()}")


def held(film):
    return bool(bazarr("GET", f"/api/movies?radarrid%5B%5D={film}")["data"])


def subtitles():
    return sorted(one.name.removeprefix(f"{NAME}.").removesuffix(".srt") for one in FILM.glob("*.srt"))


def settled():
    """The subtitle files there once none came or went for thirty seconds: Bazarr fetches by itself what a film it
    is told of lacks."""
    began, since, seen = time.time(), time.time(), subtitles()
    while time.time() - since < 30:
        if time.time() - began > 300:
            raise SystemExit(f"Bazarr does not come to rest: {subtitles()}")
        time.sleep(1)
        if subtitles() != seen:
            since, seen = time.time(), subtitles()
    return seen


def missing(film):
    return {one["code2"] for one in bazarr("GET", f"/api/movies?radarrid%5B%5D={film}")["data"][0]["missing_subtitles"]}


def recorded(film, codes, began):
    """Whether Bazarr's newest entry of each of the files was made since `began`."""
    newest = stamped(film)
    return all(newest.get(code, (0, 0))[1] >= began for code in codes)


def stamped(film):
    """The newest entry of each file in Bazarr's own history: its action and when it was made, in seconds since the epoch."""
    newest = {}
    for one in bazarr("GET", f"/api/movies/history?radarrid={film}")["data"]:
        if one["subtitles_path"]:
            at = datetime.datetime.strptime(one["parsed_timestamp"], "%m/%d/%y %H:%M:%S").replace(tzinfo=zoneinfo.ZoneInfo(ZONE))
            newest.setdefault(pathlib.PurePath(one["subtitles_path"]).name.removeprefix(f"{NAME}.").removesuffix(".srt"), (one["action"], int(at.timestamp())))
    return newest


def lay(film):
    """en: fetched by Bazarr from the film itself. nl: put there by a person. fr: fetched, then replaced by a person's
    upload through Bazarr. de: fetched, then corrected by a person in an editor."""
    print("  Bazarr fetched by itself:", settled())
    for one in FILM.glob("*.srt"):
        one.unlink()
    began = int(time.time())
    bazarr("PATCH", f"/api/movies?radarrid={film}&action=scan-disk")
    time.sleep(3)
    (FILM / f"{NAME}.nl.srt").write_text("1\n00:00:01,000 --> 00:00:09,000\nby hand\n")
    bazarr("PATCH", f"/api/movies?radarrid={film}&action=scan-disk")
    until("Bazarr misses the three it can fetch", lambda: {"en", "fr", "de"} <= missing(film), 60, lambda: f"missing {sorted(missing(film))}, there {subtitles()}")
    said = contract("fetch", item(film))
    print("  the adapter's fetch answered: placed", [one["language"] for one in said["placed"]], "unfound", [one["language"] for one in said["unfound"]])
    print(f"  the three files are there {until('Bazarr fetched the three', lambda: {'en', 'fr', 'de'} <= set(subtitles()), 180):.0f} s after that answer")
    until("Bazarr recorded the three", lambda: recorded(film, ("en", "fr", "de"), began), 60, lambda: stamped(film))
    time.sleep(3)
    for code, (action, at) in sorted(stamped(film).items()):
        written = (FILM / f"{NAME}.{code}.srt").stat().st_mtime
        print(f"  {code}: action {action}, recorded {at - int(written)} s after the file was last written")
    corrected = FILM / f"{NAME}.de.srt"
    corrected.write_text(corrected.read_text() + "\n2\n00:00:10,000 --> 00:00:12,000\na person's correction\n")
    upload = WORK / "person.srt"
    upload.write_text("1\n00:00:01,000 --> 00:00:09,000\na person's own\n")
    run("curl", "-sSf", "-X", "POST", "-H", f"X-API-KEY: {KEY}", f"http://127.0.0.1:6767/api/movies/subtitles?radarrid={film}&language=fr&forced=false&hi=false", "-F", f"file=@{upload}")
    until("Bazarr recorded the upload", lambda: stamped(film)["fr"][0] == 4, 60)
    bazarr("PATCH", f"/api/movies?radarrid={film}&action=scan-disk")
    listed = lambda: sorted(one["code2"] for one in bazarr("GET", f"/api/movies?radarrid%5B%5D={film}")["data"][0]["subtitles"] if one["path"])
    until("Bazarr lists the four files", lambda: listed() == ["de", "en", "fr", "nl"], 60)


def item(film):
    return {"item": {"which": "movies", "id": str(film) if KIND == "text" else film}}


def main():
    start()
    contract("languages", {"languages": {"codes": ["en", "nl", "fr", "de"]}}, tries=30)
    run("curl", "-sSf", "-X", "POST", "-H", f"X-API-KEY: {KEY}", "http://127.0.0.1:6767/api/system/settings", "--data", "settings-general-use_embedded_subs=false")
    contract("use_providers", {"chosen": {"names": ["embeddedsubtitles"]}}, tries=3)
    contract("watch", {"watched": {"which": "movies", "host": "radarr", "port": 7878, "api_key": KEY}}, tries=5)
    film = add()
    print(f"Bazarr holds the film {until('Bazarr holds the film', lambda: held(film), 300):.0f} s after Radarr has its file")

    print("\nA. A forget while Bazarr still holds the film")
    lay(film)
    print("  placed:", [one["file"].split(".")[-2] for one in contract("placed", item(film))])
    contract("forget", item(film))
    left = subtitles()
    print("  left after the forget:", left)

    print("\nB. The film taken out of Radarr, its files kept, Bazarr running")
    lay(film)
    radarr("DELETE", f"/api/v3/movie/{film}?deleteFiles=false")
    print(f"  Bazarr dropped the film after {until('Bazarr dropped the film', lambda: not held(film), 4500):.0f} s")
    contract("forget", item(film))
    print("  left after the forget:", subtitles())

    print("\nC. The film taken out of Radarr, its files kept, while Bazarr is stopped")
    film = add()
    until("Bazarr holds the film", lambda: held(film), 300)
    lay(film)
    run("docker", "stop", "bazarr")
    radarr("DELETE", f"/api/v3/movie/{film}?deleteFiles=false")
    run("docker", "start", "bazarr")
    began = time.time()
    bazarr("GET", "/api/system/status", tries=60)
    print(f"  Bazarr answers {time.time() - began:.0f} s after its start, and holds the film: {held(film)}")
    contract("forget", item(film), tries=5)
    print("  left after a forget asked then:", subtitles())
    if held(film):
        print(f"  Bazarr dropped the film {until('Bazarr dropped the film', lambda: not held(film), 4500):.0f} s later")
    print(f"\nExpected left in A: {LEFT}")
    if left != LEFT:
        raise SystemExit(f"left {left}")


main()
