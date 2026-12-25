<script lang="ts">
  import type { AccessAnswer } from '../api/generated/AccessAnswer';
  import type { ProviderAccess } from '../api/generated/ProviderAccess';
  import type { ApiResult } from '../api/http';
  import Label from '../library/components/Label.svelte';
  import { dateTimeText } from '../system/format';
  import {
    checkAccess,
    checkText,
    emptyForm,
    fieldsOf,
    removeAccess,
    revealSecret,
    saveAccess,
    saveBody,
    secretOf,
    secretText,
    sourceText,
    type SecretField,
  } from './access';

  // One provider's box on the page "Einstellungen" (spec ui-api-keys): its source, the state
  // of each secret, the last check and – unless sofarr.toml has the provider – a form to
  // save, check, show in full or remove the access.
  type Props = { access: ProviderAccess; onchange: (access: ProviderAccess) => void };
  let { access, onchange }: Props = $props();

  const fields = $derived(fieldsOf(access.provider));
  const locked = $derived(access.source === 'toml');
  const id = $derived(`access-${access.provider}`);

  let form = $state(emptyForm());
  let busy = $state(false);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let shown = $state<Partial<Record<SecretField, string>>>({});

  async function act(run: () => Promise<ApiResult<AccessAnswer>>, clear: boolean): Promise<void> {
    busy = true;
    message = null;
    error = null;
    const result = await run();
    busy = false;
    if (result.ok) {
      message = result.data.message;
      shown = {};
      if (clear) form = emptyForm();
      onchange(result.data.access);
    } else if (result.failure.kind !== 'unauthorized') {
      error = result.failure.message;
    }
  }

  async function reveal(field: SecretField): Promise<void> {
    error = null;
    const result = await revealSecret(access.provider, field);
    if (result.ok) shown = { ...shown, [field]: result.data.value };
    else if (result.failure.kind !== 'unauthorized') error = result.failure.message;
  }

  const tone = $derived(
    access.check === 'valid' ? 'success' : access.check === 'invalid' ? 'danger' : 'neutral',
  );
</script>

<section class="box" aria-labelledby="{id}-title" data-testid="access-{access.provider}">
  <div class="box-header head">
    <h2 id="{id}-title">{access.label}</h2>
    <Label
      text={sourceText(access.source)}
      tone={access.source === 'none' ? 'neutral' : 'accent'}
    />
    {#if access.check !== null}
      <span data-testid="access-check">
        <Label text={checkText(access.check)} {tone} />
        {#if access.checked_at !== null}
          <span class="muted small">geprüft {dateTimeText(access.checked_at)}</span>
        {/if}
      </span>
    {/if}
  </div>

  <div class="box-row">
    {#if locked}
      <p class="muted">
        Eingetragen in <code>sofarr.toml</code> – hier nicht änderbar. Ohne den Abschnitt in der Datei
        gilt ein hier gespeicherter Zugang.
      </p>
    {/if}
    <form
      class="fields"
      onsubmit={(event) => {
        event.preventDefault();
        void act(() => saveAccess(access.provider, saveBody(access.provider, form)), true);
      }}
    >
      {#each fields as field (field.key)}
        <div class="field">
          <label for="{id}-{field.key}">{field.label}</label>
          {#if field.secret}
            {const state = $derived(secretOf(access, field.key as SecretField))}
            <div class="state">
              <span class="muted small" data-testid="secret-{field.key}">{secretText(state)}</span>
              {#if access.source === 'ui' && state?.set}
                {#if shown[field.key as SecretField] === undefined}
                  <button
                    type="button"
                    class="btn btn-sm"
                    aria-label="{field.label} von {access.label} anzeigen"
                    onclick={() => void reveal(field.key as SecretField)}>Anzeigen</button
                  >
                {:else}
                  <code class="secret" data-testid="shown-{field.key}"
                    >{shown[field.key as SecretField]}</code
                  >
                {/if}
              {/if}
            </div>
          {:else if access.username !== null}
            <span class="muted small">aktuell: {access.username}</span>
          {/if}
          {#if !locked}
            <input
              id="{id}-{field.key}"
              class="form-control"
              type={field.secret ? 'password' : 'text'}
              autocomplete="off"
              spellcheck="false"
              maxlength="1000"
              placeholder={field.secret && access.source === 'ui' ? 'leer lassen: bleibt' : ''}
              bind:value={form[field.key]}
            />
          {/if}
        </div>
      {/each}
      {#if !locked}
        <div class="buttons">
          <button type="submit" class="btn btn-primary" disabled={busy}>Speichern</button>
          {#if access.source !== 'none'}
            <button
              type="button"
              class="btn"
              disabled={busy}
              onclick={() => void act(() => checkAccess(access.provider), false)}>Prüfen</button
            >
          {/if}
          {#if access.provider === 'tvdb' && access.source === 'ui' && access.pin?.set}
            <button
              type="button"
              class="btn"
              disabled={busy}
              onclick={() =>
                void act(() => saveAccess(access.provider, { remove_pin: true }), true)}
              >PIN entfernen</button
            >
          {/if}
          {#if access.source === 'ui'}
            <button
              type="button"
              class="btn btn-danger"
              disabled={busy}
              onclick={() => void act(() => removeAccess(access.provider), true)}>Entfernen</button
            >
          {/if}
        </div>
      {:else}
        <div class="buttons">
          <button
            type="button"
            class="btn"
            disabled={busy}
            onclick={() => void act(() => checkAccess(access.provider), false)}>Prüfen</button
          >
        </div>
      {/if}
    </form>
    <p class="result" role="status" data-testid="access-message">{message ?? ''}</p>
    {#if error !== null}
      <p class="error" role="alert" data-testid="access-error">{error}</p>
    {/if}
  </div>
</section>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--base-size-8);
  }

  .head h2 {
    margin-right: auto;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--base-size-12);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--base-size-4);
    min-width: 0;
  }

  .state {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--base-size-8);
  }

  .secret {
    overflow-wrap: anywhere;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--base-size-8);
  }

  .small {
    font-size: var(--text-body-size-small);
  }

  p {
    margin: 0;
  }

  .result:empty {
    display: none;
  }

  .error {
    color: var(--fgColor-danger);
  }
</style>
