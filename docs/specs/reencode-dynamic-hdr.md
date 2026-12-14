---
status: todo
created: 2026-12-14
size: M
design: [sofarr.md §7, sofarr.md §9 D22, sofarr.md §9 D31, sofarr.md §9 D35]
media: both
oracle: none
---

# Re-encoding with Dolby Vision (profiles 5 and 8)

## Context

Spec `reencode-rule` excludes every library file whose video carries Dolby Vision or HDR10+
("Dolby Vision/HDR10+ würde verloren gehen"), and spec `reencode-file` refuses such a file on
request, because a plain libx265 encode drops their dynamic metadata (per-frame brightness
data). These are mostly the largest files of the library – 4K remuxes – so the exclusion
leaves exactly the files untouched that would save the most space (the owner's library: 9 files
on 2026-12-14).

D35 (owner, 2026-12-14) decides that sofarr keeps dynamic HDR through the encode. The image's
ffmpeg (FFmpeg 8.1 in Alpine 3.24) passes Dolby Vision profiles 5 and 8 from the decoder to
libx265 by itself; profile 7 (the dual-layer format of UHD Blu-rays) and HDR10+ need
`dovi_tool` and `hdr10plus_tool` and an encode in several steps. This spec does the first part:
the profile in the media info, the new verdicts, and profiles 5 and 8. Spec
`reencode-dovi-tools` adds profile 7 (as 8.1) and HDR10+. Radarr and Sonarr have no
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
  shows Dolby Vision without a configuration record has an **unknown** profile. The profile
  of a file is the one of its first video track.
- **Supported profile** – 5, 8.1, 8.2 and 8.4. Every other profile (7.x, 8.0, 8.6, 4, 9, 10, …)
  is unsupported.
- **Asking ffmpeg** – sofarr asks the ffmpeg it runs for its abilities anew for every
  candidate list and at the start of every attempt. Where ffmpeg cannot be run or its answer
  cannot be read, it is not Dolby Vision capable.
- **Dolby Vision capable** – asking ffmpeg shows libx265 with Dolby Vision output.
- **Switch** – `[reencode] keep_dynamic_hdr`, default `true`.

## Scope

### In scope

- Dolby Vision profile in the media info of a file, and a re-read of files stored without it
- New verdicts for files with dynamic HDR, depending on the switch, ffmpeg and the profile
- Attempts that keep Dolby Vision profiles 5 and 8.x
- The good-result check for Dolby Vision
- The switch in `sofarr.toml` and the new reasons in the API, the CLI and the page
  "Neu encodieren"

### Out of scope

- Dolby Vision profile 7 and HDR10+ — because they need `dovi_tool`/`hdr10plus_tool` and an
  encode in several steps; spec `reencode-dovi-tools` does them (owner, 2026-12-14)
- Profiles 4, 9 (H.264), 10 (AV1), 8.0 and 8.6 — because the owner's library has none, 4 is
  obsolete, 9 and 10 are not HEVC, 8.0 has no defined base layer and 8.6 is a rare broadcast
  variant; they stay excluded as unsupported
- Judging a file whose video would only be copied (spec `reencode-audio`) differently from
  one whose video is encoded — because the verdict comes from the stored media info alone,
  while the audio plan is made at the attempt
- Checking Dolby Vision beyond the first frames of the result — because the media info reads
  only the header and the first frames (spec `mediainfo`, D22) so that checks stay fast
- Comparing with Radarr/Sonarr — because they have no re-encoding

## Acceptance criteria

- [ ] AC-01 (always): sofarr stores with the media info of a Matroska or MP4 file whose video carries a Dolby Vision configuration record its Dolby Vision profile; a file without such a record has none, and the rest of its media info is the same as before this feature.
- [ ] AC-02 (event): When a disk scan runs, then every library file whose stored media info shows Dolby Vision without a profile is read again, even though it is unchanged; once its profile is stored, it is no longer read again because of this feature; files without Dolby Vision are never read again because of it.
- [ ] AC-03 (always): sofarr gives a file with dynamic HDR, to which none of the verdicts 1 to 4 of spec `reencode-rule` applies, exactly one of these verdicts, the first that applies: excluded "Dolby Vision/HDR10+ würde verloren gehen" where the switch is `false`; excluded "HDR10+ wird noch nicht unterstützt" for HDR10+; excluded "Dolby-Vision-Profil unbekannt" for Dolby Vision with an unknown profile; excluded "Dolby-Vision-Profil {Profil} wird nicht unterstützt" for an unsupported profile; excluded "ffmpeg kann Dolby Vision nicht übernehmen" while ffmpeg is not Dolby Vision capable; else candidate.
- [ ] AC-04 (always): A file that is fine by its size per minute is never reported as excluded for dynamic HDR, whatever the switch, its profile or ffmpeg (spec `reencode-rule` AC-04 stands).
- [ ] AC-05 (event): When an attempt starts on a file whose original carries dynamic HDR, then sofarr judges it by AC-03 as if it were too large, with the original's media info read at that moment and ffmpeg asked at that moment, and refuses it (spec `reencode-file` AC-10: `refused`, the German reason of AC-03, nothing changed) where that gives an exclusion; this holds also for a file that is not too large (spec `reencode-file` AC-13).
- [ ] AC-06 (always): A result of an original with Dolby Vision is a good result only where its video carries Dolby Vision with the original's profile, in addition to everything spec `reencode-file` requires. A result that misses it ends `failed` with the German reason "Dolby Vision fehlt im Ergebnis" or "Dolby-Vision-Profil {Profil} statt {Zielprofil}" ("unbekannt" for a result without configuration record), and the original stays untouched (spec `reencode-file` AC-08).
- ~~AC-07 (event): HDR10+ lock~~ dropped: HDR10+ moved to spec `reencode-dovi-tools` (2026-12-14).
- [ ] AC-08 (always): An original with Dolby Vision profile 5, 8.1, 8.2 or 8.4 whose attempt ends `replaced` is recorded in the library with media info that shows the same Dolby Vision profile; HDR10 and HLG are kept as spec `reencode-file` already requires.
- [ ] AC-09 (event): When a client asks `GET /api/reencode/candidates` or the user runs `amigo-sofarr reencode-candidates`, then files with dynamic HDR appear as candidates or with their exclusion reason of AC-03, and the summary counts each of the new reasons separately (all unsupported profiles together, the per-file reason naming the profile); the numbers of the summary still add up to the number of library files.
- [ ] AC-10 (event): When the user opens the page "Neu encodieren", then every exclusion reason of AC-03 that has files is shown with its German text (for unsupported profiles: "Dolby-Vision-Profil wird nicht unterstützt") and its number of files, like the existing reasons.
- [ ] AC-11 (option): Where `[reencode] keep_dynamic_hdr` is not set, it is `true`; where it is set to something other than `true` or `false`, sofarr (server and CLI) refuses to start with a German message that names the key; `config/sofarr.example.toml` shows the key with its default. An existing `sofarr.toml` without the key keeps working.
- [ ] AC-12 (state): While sofarr runs in shadow mode, the candidate list answers as in live mode, the disk scan reads files as AC-02 says, and no attempt is started (spec `reencode-file` AC-10 stands).
- [ ] AC-13 (always, CI: docker): The ffmpeg of the runtime image is Dolby Vision capable.
- [ ] AC-14 (event, manual: real ffmpeg in the container and a Dolby Vision display): When the owner runs `amigo-sofarr reencode` in the container on a Dolby Vision profile 8.1 file of the own library, then it ends `replaced` (where it ends `no_gain`, the owner repeats the check with another such file), and Jellyfin plays the result on a Dolby Vision capable TV with the TV showing Dolby Vision.

## Technical notes

- Media info (spec `mediainfo`, D22): the reader already parses the
  `DOVIDecoderConfigurationRecord` (Matroska `BlockAdditionMapping`, MP4 `dvcC`/`dvvC`/`dvwC`);
  this feature exposes profile and compatibility id on the video track next to
  `dynamic_range` (serde default, so stored media info without them still parses). The stored
  media info of an unchanged file is otherwise never read again (spec `mediainfo` AC-01);
  AC-02 is the exception, and it ends once the profile is stored. A file whose record is truly
  missing is read again by every scan; such files are few.
- ffmpeg: FFmpeg 7.1 and later have the libx265 option `dolbyvision` (default automatic): with
  Dolby Vision metadata on the decoded frames it writes the RPU and configures x265 for the
  profile; for profiles 4 and 7 it silently writes none, which is why they are unsupported here.
  The capability check reads `ffmpeg -hide_banner -h encoder=libx265` for that option. The
  encoder call stays as in spec `reencode-file`; the result carries Dolby Vision because ffmpeg
  passes it on, and the good-result check proves it.
- Pure rule in `sofarr_core::reencode`: the judge takes the switch and the Dolby Vision
  capability as input (no IO).
- Order of AC-03: from what the owner decides (the switch), over what a later sofarr changes
  (HDR10+) and what only a different file can change (profile), to what a different ffmpeg can
  change, so the reason names the change that would make the file a candidate.
- The job of spec `reencode-job` needs no change: a refused file rests 24 hours, a failure
  streak rests 7 days and stops after three.

## Edge cases

| Scenario | Expected behavior |
| -------- | ----------------- |
| 2160p profile 8.1 WEB file at 200 MiB/min, ffmpeg capable | Candidate; the result carries profile 8.1 (AC-08) |
| Profile 8.1 file, ffmpeg without the `dolbyvision` option | Excluded "ffmpeg kann Dolby Vision nicht übernehmen" (AC-03) |
| ffmpeg is updated between the candidate list and the attempt | The attempt asks ffmpeg anew (AC-05) |
| 2160p profile 7.6 remux at 400 MiB/min | Excluded "Dolby-Vision-Profil 7.6 wird nicht unterstützt" until spec `reencode-dovi-tools` |
| Profile 8.1 with HDR10+ | Excluded "HDR10+ wird noch nicht unterstützt" (AC-03) |
| Dolby Vision found only by RPU units (no configuration record) | Excluded "Dolby-Vision-Profil unbekannt"; read again at every disk scan, because its profile never gets stored (AC-02, AC-03) |
| Profile 5 file (no HDR10 fallback) | Candidate; result keeps profile 5 (AC-08) |
| Result without Dolby Vision (e.g. ffmpeg dropped it) | `failed` "Dolby Vision fehlt im Ergebnis", original untouched (AC-06) |
| `keep_dynamic_hdr = false` | Behaviour as before this feature: "Dolby Vision/HDR10+ würde verloren gehen" |
| Stored media info from before this feature on a profile 8.1 file | Read again at the next disk scan, then judged by its profile (AC-02) |

## Assumptions

| Assumption | Reason | Risk |
| ---------- | ------ | ---- |
| The pinned Alpine 3.24 image's ffmpeg (8.1.4) is built against an x265 new enough for Dolby Vision output | Alpine 3.24 ships x265 4.1; FFmpeg gates the option on x265 API 167; AC-13 proves it in CI | If not, every Dolby Vision file is excluded "ffmpeg kann Dolby Vision nicht übernehmen" – the build stops and asks |
| ffmpeg's Matroska muxer writes the Dolby Vision configuration record of the encoded stream, so the media info reads the profile of the result | FFmpeg exports the encoder's Dolby Vision configuration as stream side data, which the Matroska muxer writes | If not, AC-06 fails every result – the build stops and asks |

## Open questions

<!-- One bullet per open question; empty means: everything settled, spec-build may start -->

## Evidence

| AC    | Test | Status | Commit |
| ----- | ---- | ------ | ------ |
| AC-01 | `matroska::tests::dolby_vision_from_block_addition_mapping`, `matroska::tests::no_dolby_vision_profile_without_a_configuration_record` (`crates/sofarr-mediainfo/src/matroska/tests.rs`); `mp4::tests::moov_after_a_huge_mdat_is_reached_by_seeking` (`crates/sofarr-mediainfo/src/mp4/tests.rs`) | built |        |
| AC-02 | `media_refresh_tests::dolby_vision_without_a_profile_is_read_again`, `media_refresh_tests::the_disk_scan_reads_dolby_vision_without_a_profile_in_both_modes` (`crates/sofarr-server/src/media_refresh_tests.rs`) | built |        |
| AC-03 | `reencode::tests::dynamic_hdr_verdicts_come_in_their_order` (`crates/sofarr-core/src/reencode.rs`); `reencode::tests::dynamic_hdr_files_are_candidates_or_counted_by_their_reason` (`crates/sofarr-server/src/reencode/tests.rs`) | built |        |
| AC-04 | `reencode::tests::a_fine_file_is_never_excluded_for_dynamic_hdr`, `reencode::tests::every_file_gets_the_first_verdict_that_applies` (`crates/sofarr-core/src/reencode.rs`) | built |        |
| AC-05 | `reencode::run::tests::requests_are_refused_and_recorded` (a file far below every threshold, ffmpeg asked per attempt), `reencode::run::tests::dolby_vision_is_kept_through_the_encode` (`crates/sofarr-server/src/reencode/run/tests.rs`); `reencode::job::tests::job::a_refused_file_rests_and_the_round_goes_on` (`crates/sofarr-server/src/reencode/job/tests.rs`) | built |        |
| AC-06 | `reencode::run::tests::dolby_vision_is_kept_through_the_encode` (`crates/sofarr-server/src/reencode/run/tests.rs`) | built |        |
| AC-07 |      | dropped |       |
| AC-08 | `reencode::run::tests::dolby_vision_is_kept_through_the_encode` (profiles 5, 8.1, 8.2, 8.4 stored after `replaced`) (`crates/sofarr-server/src/reencode/run/tests.rs`) | built |        |
| AC-09 | `reencode::tests::dynamic_hdr_files_are_candidates_or_counted_by_their_reason`, `reencode::tests::media_info_stored_before_the_profile_still_parses`, `reencode::tests::the_api_answers_the_same_in_shadow_and_live_mode_and_changes_nothing` (`crates/sofarr-server/src/reencode/tests.rs`); `reencode::ffmpeg::tests::dolby_vision_output_is_read_from_the_encoder_help` (`crates/sofarr-server/src/reencode/ffmpeg.rs`) | built |        |
| AC-10 | `ui/src/lib/reencode/reencode.test.ts`: „names the reasons of dynamic HDR“; `ui/e2e/reencode-page.spec.ts` (left-out list) | built |        |
| AC-11 | `config::tests::keep_dynamic_hdr_is_on_by_default_and_checked` (`crates/sofarr-server/src/config.rs`) | built |        |
| AC-12 | `media_refresh_tests::the_disk_scan_reads_dolby_vision_without_a_profile_in_both_modes` (`crates/sofarr-server/src/media_refresh_tests.rs`); `reencode::tests::the_api_answers_the_same_in_shadow_and_live_mode_and_changes_nothing` (`crates/sofarr-server/src/reencode/tests.rs`); `reencode::run::tests::shadow_mode_encodes_nothing` (`crates/sofarr-server/src/reencode/run/tests.rs`) | built |        |
| AC-13 | CI job `docker` (`.github/workflows/ci.yml`): `ffmpeg -h encoder=libx265` of the image lists `-dolbyvision`, the line `offers_dolby_vision` looks for; first proof is the job's run on this branch | built |        |
| AC-14 |      | open   |        |

## Decisions

- 2026-12-14: Owner: profile 7 becomes 8.1 (FEL loss accepted), the switch `keep_dynamic_hdr`
  defaults to `true` (D35).
- 2026-12-14: Owner: media info stored without the Dolby Vision profile is read again at the
  next disk scan (AC-02).
- 2026-12-14: Revised before any build. FFmpeg's libx265 passes Dolby Vision profiles 5 and 8
  on by itself but writes nothing for profile 7 and has no HDR10+ path; `dovi_tool` and
  `hdr10plus_tool` are not Alpine packages, and x265 takes an RPU file only on its own command
  line. The owner chose the tools and to split: this spec keeps profiles 5 and 8.x with ffmpeg
  alone, spec `reencode-dovi-tools` adds profile 7 and HDR10+. AC-07 (HDR10+ lock) moved there.
- 2026-12-14 (build): A result that misses Dolby Vision fails with the reason of AC-06 alone,
  without the "Ergebnis unbrauchbar: " prefix of the other checks, because the spec names the
  exact text. The core's `VideoFacts` carries its own `DolbyVisionProfile`, because
  `sofarr-core` must not depend on `sofarr-mediainfo` (D22). The rule's and the attempt's
  tests were written against the new interface and proved red by disabling the new check
  (`hdr.exclusion`, the Dolby Vision part of `check_result`) before it was turned back on.
- 2026-12-14 (build): AC-13 is checked in the CI job `docker` with the same test sofarr's
  `offers_dolby_vision` makes (a help line starting with `-dolbyvision`), as a shell `grep`,
  because the job has no sofarr database to run `reencode-candidates` against. It cannot run
  locally (no Docker here); its first CI run is the proof.
