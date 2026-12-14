import { AxeBuilder } from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import type { AccessPage } from '../src/lib/api/generated/AccessPage';
import type { ProviderAccess } from '../src/lib/api/generated/ProviderAccess';
import { json } from './helpers';
import { LIBRARY } from './library-helpers';

// The page "Einstellungen" (spec ui-api-keys): every state of a provider's box.

const TMDB: ProviderAccess = {
  provider: 'tmdb',
  label: 'TMDB',
  source: 'ui',
  api_key: { set: true, ending: '…1a2b' },
  pin: null,
  username: null,
  password: null,
  check: 'valid',
  checked_at: '2026-12-14T10:00:00Z',
};

const TVDB: ProviderAccess = {
  provider: 'tvdb',
  label: 'TVDB',
  source: 'toml',
  api_key: { set: true, ending: '…9z8y' },
  pin: { set: false, ending: null },
  username: null,
  password: null,
  check: 'unreachable',
  checked_at: '2026-12-14T09:00:00Z',
};

const OPENSUBTITLES: ProviderAccess = {
  provider: 'opensubtitles',
  label: 'OpenSubtitles',
  source: 'none',
  api_key: { set: false, ending: null },
  pin: null,
  username: null,
  password: { set: false, ending: null },
  check: null,
  checked_at: null,
};

const PAGE: AccessPage = { providers: [TMDB, TVDB, OPENSUBTITLES] };

async function open(page: Page, answer: AccessPage = PAGE): Promise<void> {
  await page.route('**/api/settings/access', (route) => json(route, answer));
  await page.goto(`${LIBRARY}/einstellungen`);
  await expect(page.getByRole('heading', { level: 1, name: 'Einstellungen' })).toBeVisible();
}

async function expectNoViolations(page: Page): Promise<void> {
  const result = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  expect(
    result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`),
  ).toEqual([]);
}

test.describe('page "Einstellungen" (ui-api-keys)', () => {
  test('is in the navigation under Verwaltung', async ({ page }) => {
    await page.goto(`${LIBRARY}/`);
    await page.getByRole('link', { name: 'Einstellungen' }).first().click();
    await expect(page).toHaveURL(/\/einstellungen$/);
    await expect(page.getByRole('heading', { level: 2, name: 'Zugänge' })).toBeVisible();
  });

  test('each box shows its source, the secrets masked and the last check (AC-01, AC-04)', async ({
    page,
  }) => {
    await open(page);
    const tmdb = page.getByTestId('access-tmdb');
    await expect(tmdb).toContainText('in sofarr gespeichert');
    await expect(tmdb.getByTestId('secret-api_key')).toHaveText('gesetzt (endet auf …1a2b)');
    await expect(tmdb.getByTestId('access-check')).toContainText('gültig');
    await expect(tmdb.getByRole('button', { name: 'Entfernen' })).toBeVisible();

    const tvdb = page.getByTestId('access-tvdb');
    await expect(tvdb).toContainText('aus sofarr.toml');
    await expect(tvdb).toContainText('hier nicht änderbar');
    await expect(tvdb.getByRole('textbox')).toHaveCount(0);
    await expect(tvdb.locator('input')).toHaveCount(0);
    await expect(tvdb.getByRole('button', { name: /anzeigen/ })).toHaveCount(0);
    await expect(tvdb.getByRole('button', { name: 'Entfernen' })).toHaveCount(0);
    await expect(tvdb.getByTestId('access-check')).toContainText('nicht geprüft');

    const os = page.getByTestId('access-opensubtitles');
    await expect(os).toContainText('nicht eingerichtet');
    await expect(os.getByLabel('Benutzername')).toBeVisible();
    await expect(os.getByRole('button', { name: 'Prüfen' })).toHaveCount(0);
  });

  test('saving sends only filled fields and shows the answer (AC-02)', async ({ page }) => {
    await open(page);
    let sent: unknown = null;
    await page.route('**/api/settings/access/opensubtitles', async (route) => {
      sent = route.request().postDataJSON();
      await json(route, {
        access: { ...OPENSUBTITLES, source: 'ui', username: 'anna', check: 'valid' },
        message: 'gültig',
      });
    });
    const os = page.getByTestId('access-opensubtitles');
    await os.getByLabel('API-Key').fill('  schluessel ');
    await os.getByLabel('Benutzername').fill('anna');
    await os.getByRole('button', { name: 'Speichern' }).click();
    await expect(os.getByTestId('access-message')).toHaveText('gültig');
    await expect(os).toContainText('in sofarr gespeichert');
    expect(sent).toEqual({ api_key: 'schluessel', username: 'anna' });
    await expect(os.getByLabel('API-Key')).toHaveValue('');
  });

  test('a refused save shows the German message (AC-02)', async ({ page }) => {
    await open(page);
    await page.route('**/api/settings/access/tmdb', (route) =>
      json(route, { error: 'Zugang abgelehnt – nicht gespeichert' }, 422),
    );
    const tmdb = page.getByTestId('access-tmdb');
    await tmdb.getByLabel('API-Key oder Read-Access-Token', { exact: true }).fill('falsch');
    await tmdb.getByRole('button', { name: 'Speichern' }).click();
    await expect(tmdb.getByTestId('access-error')).toHaveText(
      'Zugang abgelehnt – nicht gespeichert',
    );
  });

  test('a secret is shown in full on request (AC-06)', async ({ page }) => {
    await open(page);
    await page.route('**/api/settings/access/tmdb/reveal', (route) =>
      json(route, { value: 'ganzer-schluessel-1a2b' }),
    );
    const tmdb = page.getByTestId('access-tmdb');
    await tmdb
      .getByRole('button', { name: 'API-Key oder Read-Access-Token von TMDB anzeigen' })
      .click();
    await expect(tmdb.getByTestId('shown-api_key')).toHaveText('ganzer-schluessel-1a2b');
  });

  for (const width of [1440, 360]) {
    test(`meets WCAG 2.1 AA in every state at ${width} px (AC-12)`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await open(page);
      await page.route('**/api/settings/access/tmdb', (route) =>
        json(route, { error: 'API-Key fehlt' }, 400),
      );
      await page.getByTestId('access-tmdb').getByRole('button', { name: 'Speichern' }).click();
      await expect(page.getByTestId('access-tmdb').getByTestId('access-error')).toBeVisible();
      await expectNoViolations(page);
      const scroll = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(scroll).toBeLessThanOrEqual(0);
    });
  }
});
