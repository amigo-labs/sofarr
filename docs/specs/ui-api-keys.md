---
status: todo
created: 2026-12-14
size: M
design: [sofarr.md §7, sofarr.md §8, sofarr.md §9 D15, sofarr.md §9 D16, sofarr.md §9 D36]
media: none
oracle: none
---

# Provider access in the web UI

## Context

sofarr reads the access to its metadata and subtitle providers only from `sofarr.toml`:
`[tmdb] api_key`, `[tvdb] api_key` and `pin`, `[opensubtitles] api_key`, `username` and
`password`. The file is read once at start, and the owner has to edit it on the server and
restart the container. Radarr and Sonarr need no own keys because they use the Servarr
project's metadata servers; sofarr may not use those (owner, 2026-12-14), so every owner needs
own TMDB and TVDB keys, and entering them should be possible in the web UI.

D36 (owner, 2026-12-14): access entered in the UI is stored in sofarr's database; a provider's
section in `sofarr.toml` takes precedence as a whole and is shown as locked; a saved value works at once,
without a restart, after one check with the provider. Indexers and the download client
follow in spec `ui-indexers`.

Terms used below:

- **Provider** – TMDB, TVDB or OpenSubtitles.
- **Access** – what a provider needs: TMDB an API key (v3 key or v4 read access token);
  TVDB an API key and an optional subscriber PIN; OpenSubtitles an API key, a user name and a
  password.
- **Secret** – every part of an access except the OpenSubtitles user name.
- **Source** of a provider's access – `toml` when `sofarr.toml` has its section, `ui` when the
  database holds an access saved in the UI and the file has none, `none` otherwise.
- **Effective access** – the access sofarr uses for a provider: the file's section where the
  source is `toml` (a database value never fills a part the section leaves out, e.g. a TVDB
  PIN), the saved one where it is `ui`, none where it is `none`.
- **Operation** – one thing sofarr does with a provider: answering one page request, one run of
  a job (metadata refresh, series refresh, import list sync, trailer or subtitle round), one
  check.
- **Check** – one request to the provider with the access (TMDB: its configuration endpoint;
  TVDB: its login; OpenSubtitles: its login), waiting at most 10 seconds, with one of three
  results: `valid` (a success answer), `invalid` (the provider answers 401 or 403) or
  `unreachable` (every other answer, no answer, or no answer within the 10 seconds).
- **Last check** – the result and time of the latest check of a provider's effective access,
  kept per provider whatever its source, in memory until the next start and stored only for a
  saved access; a save that ends `invalid` and a check of an access that was replaced or
  removed while it ran leave it unchanged; a removal, and a start at which the source or the
  file's access differs from the checked one, clear it.
- **Ending** – the last four characters of a secret, shown as `…1a2b`; a secret of up to
  eight characters shows no ending.
- **Page "Einstellungen"** – a new page under "Verwaltung" in the sidebar, after "System", with
  the section "Zugänge" and one box per provider.

## Scope

### In scope

- Entering, replacing and removing the access of TMDB, TVDB and OpenSubtitles in the web UI
- Storing it in the database, with `sofarr.toml` taking precedence
- A check with the provider on saving, and on request
- Using a saved access at once in every feature that needs the provider, without a restart
- Showing a secret in full on request

### Out of scope

- Newznab indexers and the download client — because they are lists with URLs, categories,
  tags and limits; spec `ui-indexers` does them (owner, 2026-12-14)
- Radarr and Sonarr access (`[radarr]`, `[sonarr]`) — because it serves only the one-time
  import and the comparisons from the CLI
- The provider URLs (`url`) and the OpenSubtitles pause (`pause_ms`) — because they exist for
  test setups and need no UI
- Writing `sofarr.toml` — because the file may be mounted read-only, and rewriting it would
  lose the owner's comments (D36)
- Encrypting stored secrets — because sofarr needs them in plain text for every request, and a
  key to decrypt them would sit next to them in `/config`; the database gets the same
  protection as `sofarr.toml` (owner, 2026-12-14)

## Acceptance criteria

- [ ] AC-01 (event): When the user opens the page "Einstellungen", then each provider's box shows its source ("aus sofarr.toml", "in sofarr gespeichert" or "nicht eingerichtet"), for each secret of the effective access only whether it is set and its ending, the OpenSubtitles user name in full, and the result and time of the last check where there was one.
- [ ] AC-02 (event): When the user saves an access for a provider whose source is not `toml`, then sofarr checks it (where the source is `ui`, a secret field sent empty or only with spaces keeps the stored value, and the TVDB PIN is removed with its own "PIN entfernen"); with `valid` or `unreachable` it stores the access, makes it the effective access at once and shows the result ("gültig" or "Dienst nicht erreichbar – gespeichert, aber nicht geprüft"); with `invalid` it stores nothing, keeps the previous access and shows "Zugang abgelehnt – nicht gespeichert".
- [ ] AC-03 (always): Every operation that uses a provider (metadata refresh, discover, people, import lists, trailers, backdrops, series refresh, subtitles) uses the effective access at its start; every operation that starts after a save or a removal uses the new one, without a restart.
- [ ] AC-04 (state): While a provider's source is `toml`, its box shows the access from the file as locked, offers no input, no removal and no showing in full, and a request to save or remove its access through the API is refused with a German message; an access saved before stays stored and becomes effective again when the file loses the section and sofarr restarts.
- [ ] AC-05 (event): When the user removes the saved access of a provider whose source is `ui`, then sofarr deletes it and its last check, the source becomes `none` at once, and the operations of AC-03 behave as they do today without that provider's section.
- [ ] AC-06 (event): When the user asks to show a secret of a saved access in full, then sofarr answers with that secret alone; no other answer of the API carries a secret or more of it than its ending.
- [ ] AC-07 (event): When the user asks to check a provider's effective access again, then sofarr checks it, shows the result, and stores the result and its time without changing the access.
- [ ] AC-08 (error): If a saved access is incomplete or malformed – no API key, OpenSubtitles without user name or password (both counting stored values kept by AC-02), a value longer than 1,000 characters, a field the provider does not have, a body that is no valid JSON – then sofarr stores nothing, does not ask the provider, and names the problem in German.
- [ ] AC-16 (error): If storing or removing an access fails after the check (e.g. the database cannot be written), then the effective access stays the one before, nothing is half stored, and the page shows "Speichern fehlgeschlagen" without the secret.
- [ ] AC-14 (error): If a request names an unknown provider, asks to check or remove a provider whose source is `none` (remove: also `toml`), or asks to show a field that is no secret, is not set, or comes from `sofarr.toml`, then sofarr answers with an error and a German message and changes nothing.
- [ ] AC-15 (always): Saves, removals and checks of one provider never mix: two saves running at the same time end with one of the two accesses stored completely, and the last check belongs to the effective access.
- [ ] AC-09 (state): While auth is on (`[auth] enabled`), every request of this feature needs a session or the API key like every other API request; secrets never appear in the log, also not in a failed check's message.
- [ ] AC-10 (state): While sofarr runs in shadow mode, the page and the API work as in live mode, because they change no library file.
- [ ] AC-11 (always): A backup made after a save contains the saved access, and a restored backup brings it back (spec `backups`).
- [ ] AC-12 (always): Every state of the page – each source, each check result, a box with a field error – meets WCAG 2.1 AA in the dark palette at 1440 px and 360 px, and the page works at 360 px without horizontal scrolling.
- [ ] AC-13 (event, manual: real providers): When the owner enters own TMDB and TVDB keys in the UI of an instance without `[tmdb]` and `[tvdb]` in `sofarr.toml`, then both checks say "gültig", and a metadata refresh and the discover page work without a restart.

## Technical notes

- API (sofarr's own JSON, types generated for the UI):
  `GET /api/settings/access` (all providers: source, set flags, endings, user name, last check);
  `PUT /api/settings/access/{provider}` (save with check); `DELETE /api/settings/access/{provider}`;
  `POST /api/settings/access/{provider}/check`; `POST /api/settings/access/{provider}/reveal`
  with the field name (a POST, so no secret lands in a URL or a proxy log).
  `provider` is `tmdb`, `tvdb` or `opensubtitles`.
- Storage: the existing settings table, one row per provider (JSON with the access and the last
  check); no migration that drops data.
- Effective access: today `metadata::tmdb`/`tvdb` build a client from `app.config` per call;
  they become async lookups (file first, then database). The OpenSubtitles client is built once
  at start today; it is rebuilt when its access changes. Checks of `app.config.tmdb.is_some()`
  become checks of the effective access.
- The provider URLs: a saved access uses the same API roots as a file section without `url`
  (`App::tmdb_api`, `tvdb_api` and the OpenSubtitles default), which test setups already
  point at fake providers.
- Saves, removals and checks of one provider run one at a time (a lock per provider) (AC-15).
- An operation takes its clients once at its start (AC-03): a job run builds its TMDB/TVDB
  clients when it starts and keeps them, instead of looking the access up per call.
- A failed database read during an operation fails that operation with its usual error, like
  every other database error.
- An OpenSubtitles round that runs while its access changes finishes with the old client.
- 1,000 characters: no provider key comes close; the limit keeps a pasted text from landing in
  the database and the check.
- Showing in full and the page are reachable only like every other API request (AC-09);
  with auth off, everyone who can reach sofarr can show the secrets, as they could read
  `/config` today.

## Edge cases

| Scenario | Expected behavior |
| -------- | ----------------- |
| TMDB key saved while TMDB answers 503 | Stored, effective at once, "Dienst nicht erreichbar – gespeichert, aber nicht geprüft" (AC-02) |
| Wrong TVDB key | Not stored, the previous access (or none) stays, "Zugang abgelehnt – nicht gespeichert" (AC-02) |
| `[tmdb]` in `sofarr.toml` and a TMDB key in the database | The file's key is used; the box is locked and says "aus sofarr.toml" (AC-04) |
| The owner removes `[tmdb]` from the file and restarts | The saved key becomes effective again (AC-04) |
| A discover request runs while the key is replaced | It uses the key that was effective when it started; the next request the new one (AC-03) |
| OpenSubtitles: only the user name changes, password field left empty | The stored password is kept; the new pair is checked (AC-02) |
| Check asked for TMDB without any access | Error "TMDB ist nicht eingerichtet" (AC-14) |
| A check of the old key ends after the key was replaced | Its result is dropped; the last check stays the new key's (AC-15) |
| TVDB key without PIN | Saved; the PIN is shown as not set (AC-01) |
| Key with leading or trailing spaces | Trimmed before the check and storing (AC-08 rejects only blank keys) |
| OpenSubtitles login answers 429 (too many requests) | `unreachable`: stored, not checked (AC-02) |
| Shadow mode | The page works as in live mode (AC-10) |

## Assumptions

| Assumption | Reason | Risk |
| ---------- | ------ | ---- |
| Only secrets saved in the UI can be shown in full, not those from `sofarr.toml` | The file's owner can read the file; the API need not hand out what it did not store | The owner cannot see a file key in the UI |
| A provider's 5xx and 429 answers count as `unreachable`, every 401/403 as `invalid` | Only a refusal of the access itself says the access is wrong | A provider that answers 403 for a blocked IP makes a valid key look invalid |

## Open questions

<!-- One bullet per open question; empty means: everything settled, spec-build may start -->

## Evidence

| AC    | Test | Status | Commit |
| ----- | ---- | ------ | ------ |
| AC-01 | `ui/e2e/settings-access.spec.ts`: „each box shows its source, the secrets masked and the last check (AC-01, AC-04)“; `ui/src/lib/settings/access.test.ts`: „provider access texts“; `access_tests::a_valid_access_is_stored_and_used_at_once` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-02 | `access_tests::a_valid_access_is_stored_and_used_at_once`, `a_refused_access_is_not_stored_and_an_unreachable_one_is`, `empty_secrets_keep_stored_values_and_the_pin_has_its_own_removal` (`crates/sofarr-server/src/access_tests.rs`); `ui/e2e/settings-access.spec.ts`: „saving sends only filled fields …“, „a refused save shows the German message“ | built |        |
| AC-03 | `access_tests::a_valid_access_is_stored_and_used_at_once` (TMDB client, discover status, import lists, TVDB client, subtitles), `a_removed_access_is_gone_at_once` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-04 | `access_tests::a_file_section_wins_and_is_locked` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-05 | `access_tests::a_removed_access_is_gone_at_once` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-06 | `access_tests::only_the_reveal_carries_a_secret` (`crates/sofarr-server/src/access_tests.rs`); `ui/e2e/settings-access.spec.ts`: „a secret is shown in full on request“ | built |        |
| AC-07 | `access_tests::a_check_on_request_stores_its_result_only` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-08 | `access_tests::incomplete_or_malformed_saves_ask_no_provider` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-09 | `auth_tests::provider_access_needs_a_credential` (`crates/sofarr-server/src/auth_tests.rs`); `access_tests::secrets_never_reach_the_log` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-10 | `access_tests::shadow_mode_works_like_live_mode` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-11 | `access_tests::a_backup_carries_the_saved_access` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-12 | `ui/e2e/settings-access.spec.ts`: „meets WCAG 2.1 AA in every state at 1440 px / 360 px (AC-12)“ | built |        |
| AC-13 |      | open   |        |
| AC-14 | `access_tests::requests_that_do_not_fit_are_answered_in_german` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-15 | `access_tests::saves_of_one_provider_do_not_mix` (`crates/sofarr-server/src/access_tests.rs`) | built |        |
| AC-16 | `access_tests::a_failed_write_changes_nothing` (`crates/sofarr-server/src/access_tests.rs`) | built |        |

## Decisions

- 2026-12-14: Owner: TMDB, TVDB and OpenSubtitles in this spec, indexers and download client
  in spec `ui-indexers`; stored in the database with `sofarr.toml` taking precedence; effective
  at once after one check; a page "Einstellungen"; secrets masked with a button that shows
  them in full; stored in plain text like `sofarr.toml` (D36).
- 2026-12-14: Clarification passes: precedence per section; an operation uses the access of its
  start; empty secret fields keep stored values, the TVDB PIN has its own removal; the last
  check is per provider and cleared on removal or a changed access at start; checks wait at
  most 10 s, 401/403 is `invalid`, everything else `unreachable`; errors for unknown
  providers, missing access and malformed bodies (AC-14, AC-08); one save at a time per
  provider (AC-15); a failed write changes nothing (AC-16).
- 2026-12-14 (build): The saved accesses live in memory next to the file's sections
  (`App::access`) and are loaded at start; the effective access is read synchronously where
  `app.config.tmdb`/`tvdb`/`opensubtitles` was read before. The schedules of import lists,
  trailers and subtitles now start whenever their job is on, whatever access there is, and a
  run without its access does nothing (`Job::schedule`, `Job::has_access`): otherwise an access
  saved later would only work after a restart (AC-03). A save that ends `invalid` answers
  HTTP 422, a locked provider 409, an unknown provider or a missing access 404, a malformed
  body 400. The server tests were written together with the code; they were proven by
  breaking the precedence, storing a refused access and leaking a whole key, each of which
  turned them red. The backup test uses a database file, because the in-memory test database
  is not copied by `VACUUM INTO`.
- 2026-12-14 (build): The page's boxes keep their state in the page; a save, check or removal
  replaces its box with the answer, without reloading the page. The e2e tests drive the page
  with answers of the API (`page.route`), like the other management pages.
