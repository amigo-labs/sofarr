import { describe, expect, it } from 'vitest';
import { checkText, emptyForm, fieldsOf, saveBody, secretText, sourceText } from './access';

describe('provider access texts (spec ui-api-keys AC-01)', () => {
  it('names the source', () => {
    expect(sourceText('toml')).toBe('aus sofarr.toml');
    expect(sourceText('ui')).toBe('in sofarr gespeichert');
    expect(sourceText('none')).toBe('nicht eingerichtet');
  });

  it('names the result of the last check', () => {
    expect(checkText('valid')).toBe('gültig');
    expect(checkText('invalid')).toBe('abgelehnt');
    expect(checkText('unreachable')).toBe('nicht geprüft – Dienst nicht erreichbar');
  });

  it('shows a secret only as set and its ending', () => {
    expect(secretText(null)).toBe('nicht gesetzt');
    expect(secretText({ set: false, ending: null })).toBe('nicht gesetzt');
    expect(secretText({ set: true, ending: null })).toBe('gesetzt');
    expect(secretText({ set: true, ending: '…1a2b' })).toBe('gesetzt (endet auf …1a2b)');
  });
});

describe('the form of a provider', () => {
  it('has the fields of its access', () => {
    expect(fieldsOf('tmdb').map((f) => f.key)).toEqual(['api_key']);
    expect(fieldsOf('tvdb').map((f) => f.key)).toEqual(['api_key', 'pin']);
    expect(fieldsOf('opensubtitles').map((f) => f.key)).toEqual([
      'api_key',
      'username',
      'password',
    ]);
  });

  it('sends only filled fields of the provider, trimmed (AC-02: empty keeps the stored value)', () => {
    const form = { ...emptyForm(), api_key: '  abc ', pin: '1234', username: 'anna' };
    expect(saveBody('tmdb', form)).toEqual({ api_key: 'abc' });
    expect(saveBody('tvdb', form)).toEqual({ api_key: 'abc', pin: '1234' });
    expect(saveBody('opensubtitles', { ...form, password: '   ' })).toEqual({
      api_key: 'abc',
      username: 'anna',
    });
  });
});
