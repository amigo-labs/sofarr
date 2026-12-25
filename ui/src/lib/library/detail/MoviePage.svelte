<script lang="ts">
  import { onMount } from 'svelte';
  import Loading from '../../components/Loading.svelte';
  import PageError from '../../components/PageError.svelte';
  import { changeMovie, getMovie, previewMovieChange } from '../../api/library';
  import { ensureOptions, options } from '../options.svelte';
  import { searchBody } from '../actions';
  import Label from '../components/Label.svelte';
  import type { Freshness } from '../../api/generated/Freshness';
  import CastBox from '../../discover/CastBox.svelte';
  import FreshnessNote from '../../discover/components/FreshnessNote.svelte';
  import RatingLine from '../../imdb/RatingLine.svelte';
  import ImdbAttribution from '../../imdb/ImdbAttribution.svelte';
  import { imdb } from '../../imdb/info.svelte';
  import SubtitlesBox from '../../subtitles/SubtitlesBox.svelte';
  import TrailerBox from '../../trailers/TrailerBox.svelte';
  import DetailHead from './DetailHead.svelte';
  import FileBox from './FileBox.svelte';
  import FilesBox from './FilesBox.svelte';
  import HistoryBox from './HistoryBox.svelte';
  import SettingsBox from './SettingsBox.svelte';
  import { createItemActions } from './detail.svelte';
  import { STAGE_TEXT, availabilityText, dateText } from '../format';
  import { notify } from '../notices.svelte';
  import { createResource } from '../../resource.svelte';

  // A movie (spec web-ui-library AC-05, AC-09 to AC-13, AC-15 to AC-17).
  type Props = { id: number };
  let { id }: Props = $props();

  // When the cast was fetched; its line stands at the page's end (spec ui-polish AC-10).
  let castFreshness: Freshness | null = $state(null);

  const movie = createResource(() => getMovie(id));
  const actions = createItemActions(() => void movie.reload());

  onMount(() => {
    void ensureOptions();
    return movie.start();
  });
</script>

<svelte:head>
  <title>{movie.data?.title ?? 'Film'} – sofarr</title>
</svelte:head>

{#if movie.data !== null}
  {const m = $derived(movie.data)}
  <DetailHead
    kind="movie"
    id={m.id}
    title={m.title}
    year={m.year}
    otherTitles={[m.title_de, m.original_title, ...m.alternative_titles].filter(
      (t): t is string => t !== null && t !== m.title,
    )}
    overview={m.overview}
    hasPoster={m.has_poster}
    backdrop={m.backdrop}
    monitored={m.monitored}
    busy={actions.busy.has('monitor')}
    searching={actions.busy.has('search')}
    onmonitor={() =>
      void actions.setMonitored('monitor', !m.monitored, [{ kind: 'movie', id: m.id }])}
    onsearch={() => void actions.search('search', m.title, searchBody({ movie_id: m.id }))}
  >
    {#snippet chips()}
      {#if m.missing}<Label text="fehlt" tone="danger" />{/if}
      {#if m.cutoff_unmet}<Label text="Cutoff nicht erreicht" />{/if}
      <Label
        text={m.available ? 'verfügbar' : 'noch nicht verfügbar'}
        tone={m.available ? 'success' : 'neutral'}
      />
    {/snippet}
    {#snippet rating()}
      <RatingLine rating={m.imdb_rating} votes={m.imdb_votes} attribution={false} />
    {/snippet}
    {#snippet facts()}
      <dl class="facts facts-compact">
        <div>
          <dt>Status</dt>
          <dd data-testid="stage">{STAGE_TEXT[m.stage]}</dd>
        </div>
        <div>
          <dt>Mindestverfügbarkeit</dt>
          <dd>{availabilityText(m.minimum_availability)}</dd>
        </div>
        <div>
          <dt>Im Kino</dt>
          <dd>{dateText(m.release_dates.in_cinemas)}</dd>
        </div>
        <div>
          <dt>Digital</dt>
          <dd>{dateText(m.release_dates.digital)}</dd>
        </div>
        <div>
          <dt>Disc</dt>
          <dd>{dateText(m.release_dates.physical)}</dd>
        </div>
        <div>
          <dt>Qualitätsprofil</dt>
          <dd>{m.quality_profile.name}</dd>
        </div>
        <div>
          <dt>Tags</dt>
          <dd>{m.tags.length === 0 ? 'keine' : m.tags.map((t) => t.name).join(', ')}</dd>
        </div>
        {#if m.runtime_minutes > 0}<div>
            <dt>Laufzeit</dt>
            <dd>{m.runtime_minutes} Min.</dd>
          </div>{/if}
      </dl>
    {/snippet}
  </DetailHead>

  <CastBox kind="movie" id={m.id} bind:freshness={castFreshness} />

  <div class="detail-columns">
    <div class="detail-main">
      <FileBox file={m.file} cutoffReason={m.cutoff_reason} />
      <SubtitlesBox movieId={m.id} title={m.title} hasFile={m.file !== null} />
      <HistoryBox
        kind="movie"
        grabs={m.grabs}
        blocklist={m.blocklist}
        onchanged={() => void movie.reload()}
      />
    </div>
    <div class="detail-side">
      <SettingsBox
        profiles={options.value?.movie_profiles ?? []}
        profile={m.quality_profile}
        availability={m.minimum_availability}
        preview={(c) =>
          previewMovieChange(m.id, {
            quality_profile_id: c.profile,
            minimum_availability: c.availability,
          })}
        save={async (c) => {
          const r = await changeMovie(m.id, {
            quality_profile_id: c.profile,
            minimum_availability: c.availability,
          });
          if (r.ok) {
            notify('info', 'Einstellungen gespeichert; sie gelten ab der nächsten Entscheidung.');
            await movie.reload();
          } else if (r.failure.kind !== 'unauthorized') {
            notify('danger', `Nicht gespeichert: ${r.failure.message}`);
          }
          return r.ok;
        }}
      />
      <FilesBox
        kind="movie"
        id={m.id}
        title={m.title}
        folder={m.folder}
        fileActions={m.file_actions}
        onchanged={() => void movie.reload()}
      />
      <TrailerBox kind="movie" id={m.id} title={m.title} />
    </div>
  </div>
  <FreshnessNote part="line" freshness={castFreshness} />
  <ImdbAttribution info={imdb.info} />
{:else if movie.failure !== null}
  <PageError
    title={movie.failure.status === 404 ? 'Film nicht gefunden' : 'Der Film ist nicht verfügbar'}
    message={movie.failure.message}
    action="Erneut versuchen"
    onaction={() => void movie.reload()}
  />
{:else}
  <Loading label="Film wird geladen …" />
{/if}
