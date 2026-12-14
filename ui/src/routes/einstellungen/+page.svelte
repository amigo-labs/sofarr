<script lang="ts">
  import { onMount } from 'svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Loading from '#lib/components/Loading.svelte';
  import PageError from '#lib/components/PageError.svelte';
  import type { ProviderAccess } from '#lib/api/generated/ProviderAccess.ts';
  import { createResource } from '#lib/resource.svelte.ts';
  import AccessBox from '#lib/settings/AccessBox.svelte';
  import { getAccess } from '#lib/settings/access.ts';

  // The page "Einstellungen" with the section "Zugänge" (spec ui-api-keys, D36).
  const access = createResource(getAccess);
  onMount(() => access.start());

  let providers = $state<ProviderAccess[] | null>(null);
  $effect(() => {
    if (access.data !== null) providers = [...access.data.providers];
  });

  function replace(updated: ProviderAccess): void {
    if (providers === null) return;
    providers = providers.map((p) => (p.provider === updated.provider ? updated : p));
  }
</script>

<svelte:head>
  <title>Einstellungen – sofarr</title>
</svelte:head>

<PageHeader title="Einstellungen" />

{#if providers !== null}
  <h2 class="section">Zugänge</h2>
  <p class="muted intro">
    Eigene Zugänge zu TMDB, TVDB und OpenSubtitles. Ein Zugang in <code>sofarr.toml</code> hat Vorrang.
    Gespeicherte Zugänge prüft sofarr beim Speichern und nutzt sie sofort.
  </p>
  <div class="boxes">
    {#each providers as provider (provider.provider)}
      <AccessBox access={provider} onchange={replace} />
    {/each}
  </div>
{:else if access.failure !== null}
  <PageError
    title="Die Einstellungen sind nicht verfügbar"
    message={access.failure.message}
    action="Erneut versuchen"
    onaction={() => void access.reload()}
  />
{:else}
  <Loading label="Einstellungen werden geladen …" />
{/if}

<style>
  .section {
    margin: 0 0 var(--base-size-4);
    font-size: var(--text-title-size-small);
  }

  .intro {
    margin: 0 0 var(--base-size-16);
  }

  .boxes {
    display: flex;
    flex-direction: column;
    gap: var(--base-size-16);
  }
</style>
