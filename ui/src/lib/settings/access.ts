// Provider access on the page "Einstellungen" (spec ui-api-keys): the API calls and the
// German texts of a provider's box. Pure apart from the API client.

import { api } from '../auth/session.svelte';
import type { AccessAnswer } from '../api/generated/AccessAnswer';
import type { AccessPage } from '../api/generated/AccessPage';
import type { CheckResult } from '../api/generated/CheckResult';
import type { Provider } from '../api/generated/Provider';
import type { ProviderAccess } from '../api/generated/ProviderAccess';
import type { Revealed } from '../api/generated/Revealed';
import type { SecretState } from '../api/generated/SecretState';
import type { Source } from '../api/generated/Source';
import type { ApiResult } from '../api/http';

/** The secrets a provider has, in the order of its box. */
export type SecretField = 'api_key' | 'pin' | 'password';

/** What the user typed into a provider's form; empty secrets keep the stored value. */
export type AccessForm = {
  api_key: string;
  pin: string;
  username: string;
  password: string;
};

const BASE = '/api/settings/access';

export const getAccess = (): Promise<ApiResult<AccessPage>> => api.read(BASE);

export const saveAccess = (
  provider: Provider,
  body: Record<string, unknown>,
): Promise<ApiResult<AccessAnswer>> =>
  api.write('Zugang speichern', 'PUT', `${BASE}/${provider}`, body);

export const removeAccess = (provider: Provider): Promise<ApiResult<AccessAnswer>> =>
  api.write('Zugang entfernen', 'DELETE', `${BASE}/${provider}`);

export const checkAccess = (provider: Provider): Promise<ApiResult<AccessAnswer>> =>
  api.write('Zugang prüfen', 'POST', `${BASE}/${provider}/check`, {});

export const revealSecret = (
  provider: Provider,
  field: SecretField,
): Promise<ApiResult<Revealed>> =>
  api.write('Geheimnis anzeigen', 'POST', `${BASE}/${provider}/reveal`, { field });

/** The source line of a box (AC-01). */
export function sourceText(source: Source): string {
  switch (source) {
    case 'toml':
      return 'aus sofarr.toml';
    case 'ui':
      return 'in sofarr gespeichert';
    case 'none':
      return 'nicht eingerichtet';
  }
}

/** The result of the last check, as a label. */
export function checkText(result: CheckResult): string {
  switch (result) {
    case 'valid':
      return 'gültig';
    case 'invalid':
      return 'abgelehnt';
    case 'unreachable':
      return 'nicht geprüft – Dienst nicht erreichbar';
  }
}

/** A secret as the box shows it: whether it is set and its ending. */
export function secretText(state: SecretState | null): string {
  if (state === null || !state.set) return 'nicht gesetzt';
  return state.ending === null ? 'gesetzt' : `gesetzt (endet auf ${state.ending})`;
}

/** The fields of a provider's form, with their German labels. */
export function fieldsOf(
  provider: Provider,
): readonly { key: keyof AccessForm; label: string; secret: boolean }[] {
  switch (provider) {
    case 'tmdb':
      return [{ key: 'api_key', label: 'API-Key oder Read-Access-Token', secret: true }];
    case 'tvdb':
      return [
        { key: 'api_key', label: 'API-Key', secret: true },
        { key: 'pin', label: 'Abo-PIN (optional)', secret: true },
      ];
    case 'opensubtitles':
      return [
        { key: 'api_key', label: 'API-Key', secret: true },
        { key: 'username', label: 'Benutzername', secret: false },
        { key: 'password', label: 'Passwort', secret: true },
      ];
  }
}

/** The body of a save: only the provider's fields, empty ones left out (they keep the stored value). */
export function saveBody(provider: Provider, form: AccessForm): Record<string, string> {
  const body: Record<string, string> = {};
  for (const field of fieldsOf(provider)) {
    const value = form[field.key].trim();
    if (value !== '') body[field.key] = value;
  }
  return body;
}

/** The secret state of a field of a box. */
export function secretOf(access: ProviderAccess, field: SecretField): SecretState | null {
  if (field === 'api_key') return access.api_key;
  if (field === 'pin') return access.pin;
  return access.password;
}

export const emptyForm = (): AccessForm => ({ api_key: '', pin: '', username: '', password: '' });
