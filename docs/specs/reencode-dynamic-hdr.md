---
status: todo
created: 2026-12-14
size: M
design: [sofarr.md §7, sofarr.md §9 D22, sofarr.md §9 D31, sofarr.md §9 D35]
media: both
oracle: none
---

# Re-encoding with Dolby Vision and HDR10+

## Context

Spec `reencode-rule` excludes every library file whose video carries Dolby Vision or HDR10+
("Dolby Vision/HDR10+ würde verloren gehen"), and spec `reencode-file` refuses such a file on
request, because a plain libx265 encode drops their dynamic metadata (per-frame brightness
data). These are mostly the largest files of the library – 4K remuxes – so the exclusion
leaves exactly the files untouched that would save the most space (the owner's library: 9 files
on 2026-12-14).

D35 (owner, 2026-12-14) decides that sofarr keeps Dolby Vision and HDR10+ through the encode
with the image's ffmpeg alone – no further tools in the image – and turns Dolby Vision
profile 7 (the dual-layer format of UHD Blu-rays) into profile 8.1. Radarr and Sonarr have no
re-encoding, so there is no oracle.

This spec revises spec `reencode-rule` (term "Verdict", item 5), spec `reencode-file` (term
"Good result", AC-10's refusal for Dolby Vision/HDR10+) and adds a re-read to the disk scan of
spec `disk-scan` for media info stored before this feature.

Terms used below:

- **Library file**, **candidate**, **verdict**, **threshold**, **attempt**, **result**,
  **good result**, **outcome** – as in specs `reencode-rule` and `reencode-file`.
- **Dynamic HDR** – Dolby Vision or HDR10+ (or both) on the first video track, as the media
  info of spec `mediainfo` reports them (it looks at the header and the first frames).
- **Dolby Vision profile** – the profile number and the base-layer compatibility id from the
  file's Dolby Vision configuration record, written `{profile}.{compatibility}` (`8.1`,
  `7.6`) and as the profile alone where the compatibility id is 0 (`5`). A file whose video
  shows Dolby Vision without a configuration record has an **unknown** profile.
- **Supported profile** – 5, 7.6 (UHD Blu-ray, HDR10 base layer), 8.1, 8.2 and 8.4. Every
  other profile (7 with another compatibility id, 8.0, 8.6, 4, 9, 10, …) is unsupported. The
  profile of a file is the one of its first video track; a second video track holding a
  profile 7 enhancement layer belongs to that video.
- **Video copied** – the attempt copies the original's video and only converts audio (spec
  `reencode-audio`); otherwise the video is **encoded**.
- **Target profile** – the Dolby Vision profile a result must carry: the original's own
  profile where the video is copied; 8.1 for an original with profile 7 whose video is
  encoded; the original's own profile for every other encoded original.
- **Asking ffmpeg** – sofarr asks the ffmpeg it runs for its version and its abilities anew
  for every candidate list and at the start of every attempt. Where ffmpeg cannot be run or
  its answer cannot be read, it is not Dolby Vision capable and its version counts as
  different from every recorded one.
- **Dolby Vision capable** – asking ffmpeg shows libx265 with Dolby Vision output.
- **HDR10+ lock** – sofarr's record that the installed ffmpeg lost HDR10+ in a result, kept
  together with the ffmpeg version that did so. It holds while asking ffmpeg gives that same
  version and lapses as soon as it gives another one; nothing else lifts it, because a locked
  file is never attempted, so no later success can show that HDR10+ works.
- **Switch** – `[reencode] keep_dynamic_hdr`, default `true`.

## Scope

### In scope

- Dolby Vision profile in the media info of a file, and a one-time re-read of files stored
  without it
- New verdicts for files with dynamic HDR, depending on the switch, ffmpeg, the profile and the
  HDR10+ lock
- Attempts that keep Dolby Vision (profile 7 to 8.1) and HDR10+
- The good-result check for dynamic HDR
- The switch in `sofarr.toml` and the new reasons in the API, the CLI and the page
  "Neu encodieren"

### Out of scope

- Keeping the enhancement layer of profile 7 in an encoded result — because an encode can
  only write single-layer Dolby Vision; the owner accepted losing a full enhancement layer
  (D35)
- Separate tools such as `dovi_tool` or `hdr10plus_tool` in the image — because the owner
  chose the image's ffmpeg alone (D35)
- Profiles 4, 9 (H.264), 10 (AV1), 8.0, 8.6 and 7 other than 7.6 — because the owner's
  library has none, 4 is obsolete, 9 and 10 are not HEVC, 8.0 has no defined base layer, 8.6
  is a rare broadcast variant, and only 7.6 is known to carry the HDR10 base layer that 8.1
  needs; they stay excluded as unsupported
- Judging a file whose video would only be copied (spec `reencode-audio`) differently from
  one whose video is encoded — because the verdict comes from the stored media info alone,
  while the audio plan is made at the attempt; such a file keeps its Dolby Vision unchanged
  when it runs, and is excluded where an encode could not keep it
- Checking dynamic HDR beyond the first frames of the result — because the media info reads
  only the header and the first frames (spec `mediainfo`, D22) so that checks stay fast
- Generating dynamic HDR for files that have none — because that changes the picture instead
  of keeping it
- Comparing with Radarr/Sonarr — because they have no re-encoding

## Acceptance criteria

- [ ] AC-01 (always): sofarr stores with the media info of a Matroska or MP4 file whose video carries a Dolby Vision configuration record its Dolby Vision profile; a file without such a record has none, and the rest of its media info is the same as before this feature.
- [ ] AC-02 (event): When a disk scan runs, then every library file whose stored media info shows Dolby Vision without a profile is read again, even though it is unchanged; once its profile is stored, it is no longer read again because of this feature; files without Dolby Vision are never read again because of it.
- [ ] AC-03 (always): sofarr gives a file with dynamic HDR, to which none of the verdicts 1 to 4 of spec `reencode-rule` applies, exactly one of these verdicts, the first that applies: excluded "Dolby Vision/HDR10+ würde verloren gehen" where the switch is `false`; excluded "Dolby-Vision-Profil unbekannt" for Dolby Vision with an unknown profile; excluded "Dolby-Vision-Profil {Profil} wird nicht unterstützt" for an unsupported profile; excluded "ffmpeg kann Dolby Vision nicht übernehmen" for Dolby Vision while ffmpeg is not Dolby Vision capable; excluded "ffmpeg kann HDR10+ nicht übernehmen" for HDR10+ while the HDR10+ lock holds; else candidate.
- [ ] AC-04 (always): A file that is fine by its size per minute is never reported as excluded for dynamic HDR, whatever the switch, its profile, ffmpeg or the HDR10+ lock (spec `reencode-rule` AC-04 stands).
- [ ] AC-05 (event): When an attempt starts on a file whose original carries dynamic HDR, then sofarr judges it by AC-03 as if it were too large, with the original's media info read at that moment and ffmpeg asked at that moment, and refuses it (spec `reencode-file` AC-10: `refused`, the German reason of AC-03, nothing changed) where that gives an exclusion; this holds also for a file that is not too large (spec `reencode-file` AC-13).
- [ ] AC-06 (always): A result of an original with Dolby Vision is a good result only where its video carries Dolby Vision with the target profile; a result of an original with HDR10+ is a good result only where its video carries HDR10+; both in addition to everything spec `reencode-file` requires. A result that misses one or more of them ends `failed` with one German reason that names every miss, separated by "; " ("Dolby Vision fehlt im Ergebnis", "Dolby-Vision-Profil {Profil} statt {Zielprofil}", with "unbekannt" for a result without configuration record, "HDR10+ fehlt im Ergebnis"), and the original stays untouched (spec `reencode-file` AC-08).
- [ ] AC-07 (event): When a result whose video was encoded would be a good result but for its missing HDR10+, then sofarr sets the HDR10+ lock for the ffmpeg version it asked at the start of that attempt; from then on every file with HDR10+ is excluded "ffmpeg kann HDR10+ nicht übernehmen" until sofarr finds another ffmpeg version, and then such files are judged without the lock again.
- [ ] AC-08 (always): An original with Dolby Vision profile 7 whose video is encoded and whose attempt ends `replaced` is recorded in the library with media info that shows Dolby Vision profile 8.1 and HDR10, and the result holds no other video track than the encoded one; every other original that ends `replaced` keeps its Dolby Vision profile and its HDR10+. HDR10 and HLG are kept as spec `reencode-file` already requires.
- [ ] AC-09 (event): When a client asks `GET /api/reencode/candidates` or the user runs `amigo-sofarr reencode-candidates`, then files with dynamic HDR appear as candidates or with their exclusion reason of AC-03, and the summary counts each of the five new reasons separately (all unsupported profiles together, the per-file reason naming the profile); the numbers of the summary still add up to the number of library files.
- [ ] AC-10 (event): When the user opens the page "Neu encodieren", then every exclusion reason of AC-03 that has files is shown with its German text (for unsupported profiles: "Dolby-Vision-Profil wird nicht unterstützt") and its number of files, like the existing reasons.
- [ ] AC-11 (option): Where `[reencode] keep_dynamic_hdr` is not set, it is `true`; where it is set to something other than `true` or `false`, sofarr (server and CLI) refuses to start with a German message that names the key; `config/sofarr.example.toml` shows the key with its default. An existing `sofarr.toml` without the key keeps working.
- [ ] AC-12 (state): While sofarr runs in shadow mode, the candidate list answers as in live mode, the disk scan reads files as AC-02 says, and no attempt is started (spec `reencode-file` AC-10 stands).
- [ ] AC-13 (always, CI: docker): The ffmpeg of the runtime image is Dolby Vision capable.
- [ ] AC-14 (event, manual: real ffmpeg in the container and a Dolby Vision display): When the owner runs `amigo-sofarr reencode` in the container on a Dolby Vision profile 8.1 file, a profile 7 remux and an HDR10+ file of the own library, then each ends `replaced` (where one ends `no_gain`, the owner repeats the check with another file of the same kind), and Jellyfin plays each result on a Dolby Vision or HDR10+ capable TV with the TV showing Dolby Vision or HDR10+ respectively.

## Technical notes

- Media info (spec `mediainfo`, D22): the reader already parses the
  `DOVIDecoderConfigurationRecord` (Matroska `BlockAdditionMapping`, MP4 `dvcC`/`dvvC`/`dvwC`);
  this feature exposes profile and compatibility id on the video track next to
  `dynamic_range`. The stored media info of an unchanged file is otherwise never read again
  (spec `mediainfo` AC-01); AC-02 is the one exception, and it ends once the profile is
  stored. A file whose record is truly missing is read again by every scan; the owner's
  library has none, and such files are few.
- ffmpeg: FFmpeg 7.1 and later pass Dolby Vision metadata from the decoder to libx265 (the
  encoder option `dolbyvision` of `ffmpeg -h encoder=libx265`) and write the configuration
  record into Matroska; HDR10+ side data reaches libx265 where x265 is built with HDR10+
  support, which ffmpeg does not report – hence the HDR10+ lock.
- Profile 7: an MKV may hold the enhancement layer in the same video track (single-track) or
  as a second video track; the encode maps neither into the result (AC-08). How ffmpeg is
  made to write 8.1 is the build's decision, recorded under Decisions.
- HDR10+ lock: one row in the settings table with the `ffmpeg -version` first line.
- Order of AC-03: from what the owner decides (the switch), over what only a different file
  can change (profile), to what a different ffmpeg can change, so the reason names the
  change that would make the file a candidate.
- Pure rule in `sofarr_core::reencode`: the judge takes the switch, the Dolby Vision
  capability and the HDR10+ lock as input (no IO).
- The job of spec `reencode-job` needs no change: a refused file rests 24 hours, a failure
  streak rests 7 days and stops after three.

## Edge cases

| Scenario | Expected behavior |
| -------- | ----------------- |
| 2160p profile 7.6 remux at 400 MiB/min, ffmpeg capable | Candidate; the result carries profile 8.1 with HDR10 (AC-08) |
| Profile 7.6 remux with the enhancement layer as a second video track | Encoded; the result holds one video track with profile 8.1 (AC-08) |
| ffmpeg cannot be run while the candidate list is built | Dolby Vision files excluded "ffmpeg kann Dolby Vision nicht übernehmen"; an HDR10+ lock lapses (term "Asking ffmpeg") |
| Profile 7.1 (unknown base layer) | Excluded "Dolby-Vision-Profil 7.1 wird nicht unterstützt" (AC-03) |
| Profile 8.1 WEB file at 200 MiB/min, ffmpeg without Dolby Vision output | Excluded "ffmpeg kann Dolby Vision nicht übernehmen" (AC-03) |
| ffmpeg is updated between the candidate list and the attempt | The attempt asks ffmpeg anew (AC-05) |
| Dolby Vision found only by RPU units (no configuration record) | Excluded "Dolby-Vision-Profil unbekannt"; read again at every disk scan, because its profile never gets stored (AC-02, AC-03) |
| Profile 5 file (no HDR10 fallback) | Candidate; result keeps profile 5 (AC-08) |
| Profile 8.6 or 10 | Excluded "Dolby-Vision-Profil 8.6 wird nicht unterstützt" (AC-03) |
| First HDR10+ result without HDR10+ | `failed` "HDR10+ fehlt im Ergebnis", original untouched, HDR10+ lock set; all HDR10+ files excluded until another ffmpeg version (AC-07) |
| Result misses Dolby Vision and HDR10+ | One `failed` reason naming both (AC-06) |
| Profile 7.6 HEVC file whose audio alone is converted | Video copied, target profile 7.6, result keeps it; an HDR10+ miss there sets no lock (AC-07) |
| `keep_dynamic_hdr = false` | Behaviour as before this feature: "Dolby Vision/HDR10+ würde verloren gehen" |
| Stored media info from before this feature on a profile 8.1 file | Read again at the next disk scan, then judged by its profile (AC-02) |

## Assumptions

| Assumption | Reason | Risk |
| ---------- | ------ | ---- |
| The Alpine package of ffmpeg in the pinned runtime image is 7.1 or later with Dolby Vision output in libx265 | Alpine's current releases follow FFmpeg's releases; AC-13 proves the Dolby Vision part in CI | If not, every Dolby Vision file is excluded "ffmpeg kann Dolby Vision nicht übernehmen" – the build stops and asks (the image would need another ffmpeg source) |
| ffmpeg can be made to write profile 8.1 from a profile 7 source | The owner chose ffmpeg alone; FFmpeg's Dolby Vision output is single-layer, so 8.1 is the only profile it can give a dual-layer source with HDR10 base | If not, AC-08 for profile 7 is wrong – the build stops and asks |
| Whether the image's x265 keeps HDR10+ is only known after the first HDR10+ encode | ffmpeg does not report it | At most one wasted encode per ffmpeg version (AC-07) |
| An HDR10+ file whose first frames carry no HDR10+ message is treated as plain HDR10 | The media info reads only the first frames (spec `mediainfo`) | Its HDR10+ is lost in an encode; such files were already rare in the media-info comparison |

## Open questions

<!-- One bullet per open question; empty means: everything settled, spec-build may start -->

## Evidence

| AC    | Test | Status | Commit |
| ----- | ---- | ------ | ------ |
| AC-01 |      | open   |        |
| AC-02 |      | open   |        |
| AC-03 |      | open   |        |
| AC-04 |      | open   |        |
| AC-05 |      | open   |        |
| AC-06 |      | open   |        |
| AC-07 |      | open   |        |
| AC-08 |      | open   |        |
| AC-09 |      | open   |        |
| AC-10 |      | open   |        |
| AC-11 |      | open   |        |
| AC-12 |      | open   |        |
| AC-13 |      | open   |        |
| AC-14 |      | open   |        |

## Decisions

- 2026-12-14: Owner: profile 7 becomes 8.1 (FEL loss accepted), the image's ffmpeg alone
  carries the metadata (no `dovi_tool`/`hdr10plus_tool`), the switch `keep_dynamic_hdr`
  defaults to `true` (D35).
- 2026-12-14: Owner: media info stored without the Dolby Vision profile is read again at the
  next disk scan (AC-02); the first result that loses HDR10+ locks HDR10+ for that ffmpeg
  version instead of failing every HDR10+ file up to three times (AC-07).
