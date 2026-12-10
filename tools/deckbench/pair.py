#!/usr/bin/env python3
"""Two OpenDecks on one machine, on Link with each other: tempo master and SYNC.

    tools/deckbench/pair.py [--opendeck target/release/opendeck]
                            [--deckbench ~/sandbox/thirdparty/deckbench]
                            [--track amplificate.mp3] [--keep DIR] [--only NAME,...]
    make link-pair-suite

Each OpenDeck is its own device on the loopback (OPENDECK_LINK_ADDR):
A at 127.0.0.11 as player 1, B at 127.0.0.12 as player 2, so a status or a
master handoff sent to one reaches that one. A Deckbench deck (player 5 at
127.0.0.5, on, never playing) is the observer: every check reads the
status both OpenDecks send it, as any other player on the network would.

  together  Both press PLAY in the same frame (OPENDECK_SCRIPT_EPOCH), SYNC
            on, B 4 % slower, Link 150 ms late as over Wi-Fi
            (OPENDECK_LINK_LATENCY_MS): both take master, and within a few
            seconds exactly one is, and the other plays at its tempo. (Two
            AUTO masters used to stay that way, and SYNC did nothing:
            3fef481.)
  handoff   A plays and becomes master, B syncs. MASTER on B: B is
            master, A lets go and follows B's +3 %. MASTER on A again:
            A is master, B follows A's -3 %.
  leave     A is master, B synced. A quits: B becomes master.
  rejoin    Then A comes back (a new process, as an iPad back from the
            background), playing, SYNC on: B stays the one master, A
            follows it.

Loopback only: these decks take MASTER, which must never happen on a
network with real decks. Audio goes to a null sink. Linux; needs
xvfb-run and pactl. Exit status 0 = every check passed.
"""
import argparse, json, os, signal, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
A = ("127.0.0.11", 1)
B = ("127.0.0.12", 2)
OBSERVER = 5
TOL = 0.05     # BPM


class Run:
    """Start OpenDecks, watch them from the bench, keep the bench's view of
    each every 0.25 s.

    A deck's start is `0` (at once) or `(label, s)`: s seconds after
    `label` shows up on Link. Each takes 4–9 s to decode its track and
    claim its number, and one starting together with another can be ready
    seconds before it, so a scenario that needs an order starts the second
    deck only once the first is there."""

    def __init__(self, a, work, name):
        self.a, self.work, self.name = a, work / name, name
        self.work.mkdir(parents=True, exist_ok=True)
        self.launched, self.seen, self.blank = {}, {}, set()

    def go(self, decks, until):
        """decks: [(label, (ip, player), start, script)]; until: (label, s),
        the end. Returns [(t, {label: status or None})]."""
        sys.path.insert(0, self.a.deckbench)
        from deckbench.testing import Bench
        timeline, procs = [], {}
        due = lambda when: when == 0 or (when[0] in self.seen and el >= self.seen[when[0]] + when[1])
        with Bench(numbers=[OBSERVER], on=True, shift=0) as bench:
            t0 = self.t0 = time.time()
            try:
                while (el := time.time() - t0) < 120 and not (until[0] in self.seen and el >= self.seen[until[0]] + until[1]):
                    for label, (ip, player), when, script, *env in decks:
                        if label not in procs and due(when):
                            procs[label] = self.start(label, ip, player, script, *env)
                            self.launched[label] = el
                    s = bench.state()
                    view = {}
                    for label, (ip, player), *_ in decks:
                        st = self.status(s, ip, player) if label in self.launched else None
                        view[label] = st
                        # A deck at the address of one before it (A2 after
                        # A) counts as seen only once that one has gone.
                        if st is None and label in self.launched:
                            self.blank.add(label)
                        shared = any(o != label and decks_addr(decks, o) == (ip, player) and self.launched.get(o, 1e9) < self.launched[label]
                                     for o in self.launched) if label in self.launched else False
                        if st and label not in self.seen and (not shared or label in self.blank):
                            self.seen[label] = el
                    timeline.append((el, view))
                    time.sleep(0.25)
            finally:
                # Each deck runs in a group of its own (timeout, xvfb-run,
                # Xvfb, OpenDeck): stop the whole group, or an OpenDeck left
                # running is still on Link in the next scenario.
                for p in procs.values():
                    try:
                        os.killpg(p.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    p.wait()
                json.dump({"seen": self.seen, "launched": self.launched, "timeline": timeline},
                          open(self.work / "timeline.json", "w"), indent=0)
        return timeline

    def start(self, label, ip, player, script, extra=None):
        env = {k: v for k, v in os.environ.items() if k != "WAYLAND_DISPLAY"}
        home = self.work / f"xdg-{label}"
        env.update(XDG_DATA_HOME=str(home), XDG_CONFIG_HOME=str(home), OPENDECK_LINK_ADDR=ip,
                   OPENDECK_AUTOPLAY="0", OPENDECK_STEMS="0", OPENDECK_SCRIPT=script, RUST_LOG="info,wgpu=off,naga=off",
                   PULSE_SINK=self.a.sink, PIPEWIRE_NODE=self.a.sink, **(extra or {}))
        log = open(self.work / f"opendeck-{label}.log", "w")
        return subprocess.Popen(["timeout", "150", "xvfb-run", "-a", "-s", "-screen 0 1700x1000x24", self.a.opendeck,
                                 "--player", str(player), "--link-send", self.a.track],
                                env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)

    @staticmethod
    def status(state, ip, player):
        for d in state.get("protocols", {}).get("prolink", {}).get("devices", []):
            if d.get("number") == player and d.get("ip") == ip and d.get("status"):
                st = d["status"]
                return {"master": bool(st.get("master")), "sync": bool(st.get("sync")),
                        "play": bool(st.get("play", st.get("playing"))), "bpm": st.get("bpm") or 0.0}
        return None


def decks_addr(decks, label):
    return next(d[1] for d in decks if d[0] == label)


# A deck shows up on Link about this long into its script (PLAYER No.
# claimed); script time T is about seen - SEEN_AT + T on the timeline.
SEEN_AT = 4.0


def at(timeline, t):
    """The view nearest after t."""
    for el, v in timeline:
        if el >= t:
            return v
    return timeline[-1][1] if timeline else {}


def between(timeline, t1, t2):
    return [v for el, v in timeline if t1 <= el < t2]


def show(v, only=None):
    return ", ".join(f"{k}: " + ("gone" if s is None else
                                 f"{'MASTER ' if s['master'] else ''}{'sync ' if s['sync'] else ''}{s['bpm']:.2f}")
                     for k, s in v.items() if not only or k in only)


class Pair:
    def __init__(self, a, work):
        self.a, self.work, self.results = a, work, []

    def check(self, name, ok, detail):
        self.results.append((name, bool(ok)))
        print(f"{'PASS' if ok else 'FAIL':5s} {name:9s} {detail}", flush=True)

    def wanted(self, name):
        return not self.a.only or name in self.a.only

    @staticmethod
    def masters(v, among=None):
        return [k for k, s in v.items() if s and s["master"] and (among is None or k in among)]

    @staticmethod
    def follows(v, leader, follower, moved_from=None):
        l, f = v.get(leader), v.get(follower)
        if not (l and f):
            return False
        ok = l["master"] and not f["master"] and f["sync"] and abs(l["bpm"] - f["bpm"]) < TOL
        return ok and (moved_from is None or abs(l["bpm"] - moved_from) > 1.0)

    def together(self):
        """PLAY on both in the same frame (one script clock), B 4 % slower,
        Link 150 ms late as over Wi-Fi: each takes master 2 s after PLAY
        before it hears the other has. It must settle on one, and the other
        plays at its tempo."""
        r = Run(self.a, self.work, "together")
        epoch = time.time() + 20      # the script's 0 s: every deck is up by then
        env = {"OPENDECK_SCRIPT_EPOCH": f"{epoch:.3f}", "OPENDECK_LINK_LATENCY_MS": "150"}
        tl = r.go([
            ("A", A, 0, "3:play; 3:sync", env),
            ("B", B, 0, "2:tempo=-4; 3:play; 3:sync", env),
        ], ("B", 30))
        o = epoch - r.t0
        late = between(tl, o + 9, 1e9)
        one = bool(late) and all(len(self.masters(v)) == 1 for v in late)
        end = late[-1] if late else {}
        lead = (self.masters(end) or ["?"])[0]
        self.check("together", one and self.follows(end, lead, "B" if lead == "A" else "A"),
                   f"masters at 5.5 s: {self.masters(at(tl, o + 5.5)) or 'none'}; from 9 s "
                   f"{'always one' if one else 'NOT always one'}; at the end {show(end)}")

    def handoff(self):
        """A plays first and becomes master; B syncs, then MASTER on B and
        B +3 %; later MASTER on A and A -3 %."""
        r = Run(self.a, self.work, "handoff")
        # A's script: B shows up ~8 s after A, and is done by ~A + 30 s.
        tl = r.go([
            ("A", A, 0, "3:play; 3:sync; 42:press=MASTER; 45:tempo=-3"),
            ("B", B, ("A", 3), "3:play; 3:sync; 8:press=MASTER; 10:tempo=3"),
        ], ("A", 46))
        a0, b0 = r.seen.get("A", 1e9) - SEEN_AT, r.seen.get("B", 1e9) - SEEN_AT
        v0, v1, v2 = at(tl, b0 + 7), at(tl, a0 + 41), at(tl, 1e9)
        base = (v0.get("A") or {}).get("bpm", 0)
        self.check("synced", self.follows(v0, "A", "B"), f"A playing first, B synced: {show(v0)}")
        self.check("handoff", self.follows(v1, "B", "A", base), f"MASTER on B, B +3 %: {show(v1)}")
        self.check("handback", self.follows(v2, "A", "B", (v1.get("B") or {}).get("bpm", 0)),
                   f"MASTER on A again, A -3 %: {show(v2)}")

    def leave(self):
        """A master, B synced; A quits: B takes master. A comes back (a new
        process, an iPad back from the background), playing, SYNC on: B
        stays the one master and A follows it."""
        r = Run(self.a, self.work, "leave")
        tl = r.go([
            ("A", A, 0, "3:play; 3:sync; 22:quit"),
            ("B", B, ("A", 3), "3:play; 3:sync"),
            ("A2", A, ("B", 22), "3:play; 3:sync"),
        ], ("A2", 12))
        a0, b0 = r.seen.get("A", 1e9) - SEEN_AT, r.seen.get("B", 1e9) - SEEN_AT
        before, after = at(tl, b0 + 7), at(tl, a0 + 22 + 10)
        b = after.get("B") or {}
        self.check("leave", self.follows(before, "A", "B") and b.get("master") and b.get("play"),
                   f"before: {show(before, ('A', 'B'))}; 10 s after A quit, {show(after, ('B',))}")
        if self.wanted("rejoin"):
            a2 = r.seen.get("A2", 1e9) - SEEN_AT
            late = between(tl, a2 + 4, 1e9)
            one = bool(late) and all(self.masters(v, ("B", "A2")) == ["B"] for v in late)
            end = late[-1] if late else {}
            self.check("rejoin", one and self.follows(end, "B", "A2"),
                       f"A back, playing, SYNC on: B {'the only' if one else 'NOT the only'} master; "
                       f"at the end {show(end, ('B', 'A2'))}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--opendeck", default=str(ROOT / "target/release/opendeck"))
    ap.add_argument("--deckbench", default=os.path.expanduser("~/sandbox/thirdparty/deckbench"))
    ap.add_argument("--track", default=str(ROOT / "amplificate.mp3"))
    ap.add_argument("--keep", help="keep the logs and the bench's view in this folder")
    ap.add_argument("--only", type=lambda v: v.split(","), help="run only these (together,synced,handoff,handback,leave,rejoin)")
    a = ap.parse_args()
    for p, what in ((a.opendeck, "OpenDeck (cargo build --release -p opendeck-app)"), (a.deckbench, "Deckbench"), (a.track, "the track")):
        if not os.path.exists(p):
            sys.exit(f"no {what} at {p}")
    work = Path(a.keep or tempfile.mkdtemp(prefix="deckbench-pair-")).resolve()
    work.mkdir(parents=True, exist_ok=True)

    # Both decks play: into a sink of their own, not the speakers.
    a.sink = "odpair"
    mod = subprocess.run(["pactl", "load-module", "module-null-sink", f"sink_name={a.sink}", "rate=48000"],
                         capture_output=True, text=True).stdout.strip()
    try:
        p = Pair(a, work)
        if p.wanted("together"):
            p.together()
        if p.wanted("synced") or p.wanted("handoff") or p.wanted("handback"):
            p.handoff()
        if p.wanted("leave") or p.wanted("rejoin"):
            p.leave()
    finally:
        if mod:
            subprocess.run(["pactl", "unload-module", mod])

    failed = [n for n, ok in p.results if not ok]
    print(f"\n{len(p.results) - len(failed)} passed" + (f"; FAILED: {', '.join(failed)}" if failed else "")
          + f"\nlogs and the bench's view: {work}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
