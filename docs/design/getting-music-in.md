# Getting music into freedj: streaming services, slayer, and what works now

**Status:** notes and a plan, 2026-12-02. Nothing new is built. The first
route below works with what exists today.

## The short version

- **Major streaming services:** none lets an independent DJ app play its
  catalog without a partner deal. Beatport, Spotify, Apple Music, TIDAL and
  Deezer are all closed for DJ use; SoundCloud is unclear. Audius is the one
  open service.
- **Your own files are the way in.** Spotify (through
  spotify-slayer, a separate repo) is where tracks are found and
  sets are planned. slayer gets the files (Soulseek, etc.), and freedj plays
  the files.
- **The bridge works today, with nothing new:** slayer builds a set folder,
  an OpenDeck on the same machine serves that folder over LINK, and every
  freedj deck on the network, and any real CDJ, browses it and loads from it.

## 1. Streaming services (checked 2026-12-01)

| Service | Can freedj stream it? | Why |
|---|---|---|
| **Beatport / Beatsource** | Partner deal only | It streams into rekordbox, Serato, Traktor, Engine, djay, VirtualDJ and DJ.Studio, each under a deal. There's no public SDK. The v4 API docs are public, but streaming through them breaks the terms. Users need an Advanced or Professional plan. |
| **Spotify** | No | In DJ apps only through partner deals, and its terms exclude playing in venues. Developer terms (as remembered, not re-checked) forbid mixing. New apps are limited to a few test users unless Spotify approves them. |
| **Apple Music** | No | Copy-protected (no raw audio); DJ use is partner-only. |
| **TIDAL** | Previews only | The SDK is open source, but full tracks only play inside TIDAL's own player, so we can't pitch, stretch or scratch them. |
| **Deezer** | No | Partner-only for DJ use (not re-checked). |
| **SoundCloud** | Unclear | A public API you can sign up for yourself (needs Artist Pro). It bans ripping and radio apps, and says it is generally not for commercial use. Live DJ playback of public tracks would need SoundCloud's answer in writing. |
| **Audius** | Yes | An open API (free: 10 requests a second, 500k a month) and an SDK with user login. No deal needed. No DJ app supports it yet. |

What any of these needs in freedj is small, because the pieces exist:
- a browse source (beside USB and LINK);
- the streaming loader (5bc2e1e, playable 4 s past the cue);
- our own analysis.

Streamed tracks must never be served to other decks over LINK.

If we ever pursue the closed services: email Beatport and TIDAL partnerships.
The pitch is an open-source, App Store-listed deck that works with CDJ LINK.

## 2. Spotify without its audio

What Spotify can legitimately be for a deck:
- **Allowed:** a playlist source. Read the playlists through the Web API,
  match each track to a local file by ISRC, else by artist + title + length,
  and grey out what's missing.
- **Not worth it:** remote-controlling the Spotify app. You get no pitch,
  sync, scratch or waveform, and it is likely against the developer terms.

slayer already does the Spotify half: sign-in, playlists, ISRC and
MusicBrainz enrichment, finding the files, and set folders.

## 3. The bridge today: slayer's set folders over LINK

```
Spotify ──▶ spotify-slayer ──▶ MUSIC_DIR (the files)
                 │
                 └─ "build set folder" ─▶ dj-sets/<set>/01 … .mp3 + .m3u8
                                              │
             OpenDeck (OPENDECK_MUSIC=dj-sets) serves it over LINK
                                              │
            freedj decks, iPad, Pi, a real CDJ: LINK → OpenDeck → <set>
```

- slayer's `POST /api/sets/folder` builds `dj-sets/<set name>/`:
  - numbered hard links to the library files, in set order (no disk cost);
  - an `.m3u8`;
  - `_MISSING.txt` for the gaps.
- On that machine, run OpenDeck with `OPENDECK_MUSIC=<path to dj-sets>`. Its
  media server serves that folder over LINK with our analysis (waveforms,
  grid, key, art), as tested against a CDJ-3000 and between two OpenDecks.
- On a deck: BROWSE → LINK → that OpenDeck → the set's folder → load.

**Not yet tried:** this exact setup, slayer's set folders served this way.
First test:
1. Build a set in slayer.
2. Run OpenDeck against `dj-sets`.
3. On a second freedj: browse to the set, load one track, and check that
   the order and the gaps look right.

The catch: slayer keeps its sets in the browser (localStorage), so a set
folder only updates when you click "build set folder" in slayer.

## 4. Later, if needed

**A. slayer serves OpenSubsonic** (freedj pulls over HTTP, no LINK needed)

Subsonic is like Plex for music: a server on your own machine, pointed at
your own files, and apps stream from it. No catalog and no subscription.
Navidrome, gonic and Airsonic speak it, and so do many phone apps.
- **In slayer:**
  - move sets out of localStorage into a JSON file on the server;
  - add six routes: `ping`, `getOpenSubsonicExtensions`, `getPlaylists` /
    `getPlaylist`, `search3`, `download` with HTTP Range, `getCoverArt`;
  - put in/out points and energy in a few extra fields.
  - About 1–2 days.
- **In freedj:**
  - a SUBSONIC source;
  - an HTTP Range reader into the streaming loader;
  - a disk cache.
  - About 3–4 days.
- **What it gets us:**
  - anyone's Navidrome works with freedj;
  - an iPad doesn't need a LINK server running.

**B. Stems ready before the gig (stemd)**

freedj already finds a stemd server on the network and asks it for stems
([stemd-server.md](stemd-server.md)). slayer could have every track in a set
split ahead of time on the GPU box:
- run OpenDeck headless as the stemd server, plus a "prepare these files"
  command;
- slayer adds a "prepare stems" button.
- **The catch:** a stemd server only recognises a finished split if the
  uploaded audio is identical sample for sample. ffmpeg and our decoder
  differ, so the prep must use OpenDeck's own decoder, and the deck should
  send the file's hash so a prepared track is found at once. That is a small
  optional addition to stemd that plain clients like cdj3k-mods never send.

## 5. Order

1. Try §3 (no code). If it works, that's the bridge.
2. Audius as a streaming source, if an open catalog is wanted.
3. §4A Subsonic, when pulling without LINK matters (iPad on the go,
   Navidrome users).
4. §4B stems prep.
5. Partner emails (Beatport, TIDAL) whenever there's appetite.

## Sources

- [Beatport Streaming](https://stream.beatport.com/)
- [DJ.Studio and Beatport](https://intercom.help/djstudio-457ee3a5f4ca/en/articles/8660745-beatport-integration)
- [djay and Beatport](https://algoriddim.com/beatport)
- [Spotify with DJ software](https://support.spotify.com/us/article/dj-integration/)
- [TIDAL SDK](https://github.com/tidal-music/tidal-sdk)
- [SoundCloud API terms](https://developers.soundcloud.com/docs/api/terms-of-use)
- [SoundCloud API usage policies](https://help.soundcloud.com/hc/en-us/articles/115003446727-API-usage-policies)
- [Audius API](https://docs.audius.org/api)
