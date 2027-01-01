import { randomUUID } from 'node:crypto';

import { expect, test, type BrowserContext, type Locator, type Page } from '@playwright/test';

import { runAppCommand, startAppServer, type RunningApp } from './app';
import {
    createDatabase,
    databaseUrl,
    databaseUrlFor,
    dropDatabase,
    executeSql,
    queryRows,
    scalarInt,
    scalarText,
    sqlString,
    uniqueDatabaseName,
} from './database';
import { emailCountTo } from './mailbox';
import { PASSWORD, accountMenu, newAddress, signUp, verify } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';
const TEAMS_MIGRATION = '2026_12_30_000003_create_teams_table';
const INVITATIONS_MIGRATION = '2026_12_30_000004_create_invitations_table';
const SUBSCRIPTIONS_MIGRATION = '2026_12_30_000005_create_subscriptions_table';
const API_KEYS_MIGRATION = '2026_12_31_000000_create_api_keys_table';
const WEBHOOKS_MIGRATION = '2026_12_31_000000_create_webhook_tables';
const UPDATE_SUBSCRIPTIONS_MIGRATION = '2027_01_01_000000_update_subscriptions_table';

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

async function logOutFromNotice(page: Page): Promise<void> {
    await page.getByText('Log out', { exact: true }).click();
    await expect(page).toHaveURL('/');
}

function counts(url: string) {
    return {
        users: scalarInt(url, 'SELECT COUNT(*) FROM users'),
        teams: scalarInt(url, 'SELECT COUNT(*) FROM teams'),
        teamUser: scalarInt(url, 'SELECT COUNT(*) FROM team_user'),
    };
}

interface Graph {
    userId: number;
    currentTeamId: number | null;
    links: {
        team_id: number;
        name: string;
        personal: boolean;
        role: string;
    }[];
}

function graphFor(url: string, email: string): Graph {
    const users = queryRows<{ id: number; current_team_id: number | null }>(
        url,
        `SELECT id, current_team_id FROM users WHERE email = ${sqlString(email)}`,
    );
    if (users.length !== 1) {
        throw new Error(`expected one user for ${email}, found ${users.length}`);
    }
    const user = users[0]!;
    const links = queryRows<Graph['links'][number]>(
        url,
        `SELECT t.id AS team_id, t.name, t.personal, tu.role
         FROM teams t
         JOIN team_user tu ON tu.team_id = t.id
         WHERE tu.user_id = ${user.id}
         ORDER BY t.id`,
    );

    return { userId: user.id, currentTeamId: user.current_team_id, links };
}

function verificationJobCount(url: string): number {
    return scalarInt(url, "SELECT COUNT(*) FROM jobs WHERE payload::jsonb->>'display_name' LIKE '%VerifyYourEmail%'");
}

interface Fixture {
    name: string;
    url: string;
    adaId: number;
    adaEmail: string;
    graceId: number;
    graceEmail: string;
}

function preparePreTeams(prefix: string): Fixture {
    const name = uniqueDatabaseName(prefix);
    createDatabase(name);
    const url = databaseUrlFor(name);

    const migrated = runAppCommand(url, ['migrate', '--force']);
    expect(migrated.status, migrated.stderr).toBe(0);

    executeSql(url, 'ALTER TABLE users DROP COLUMN current_team_id');
    executeSql(url, 'DROP TABLE subscriptions');
    executeSql(url, 'DROP TABLE webhook_deliveries');
    executeSql(url, 'DROP TABLE webhook_endpoints');
    executeSql(url, 'DROP TABLE invitations');
    executeSql(url, 'DROP TABLE api_keys');
    executeSql(url, 'DROP TABLE team_user');
    executeSql(url, 'DROP TABLE teams');
    executeSql(
        url,
        `DELETE FROM migrations WHERE migration IN (${sqlString(TEAMS_MIGRATION)}, ${sqlString(INVITATIONS_MIGRATION)}, ${sqlString(SUBSCRIPTIONS_MIGRATION)}, ${sqlString(API_KEYS_MIGRATION)}, ${sqlString(WEBHOOKS_MIGRATION)}, ${sqlString(UPDATE_SUBSCRIPTIONS_MIGRATION)})`,
    );

    const suffix = randomUUID().replaceAll('-', '').slice(0, 8);
    const adaEmail = `ada-${suffix}@example.test`;
    const graceEmail = `grace-${suffix}@example.test`;

    const adaId = Number(
        scalarText(
            url,
            `INSERT INTO users
             (first_name, last_name, email, email_verified_at, password, remember_token, pending_email, locale, avatar_path, created_at, updated_at)
             VALUES ('Ada', 'Lovelace', ${sqlString(adaEmail)}, now(), ${sqlString(PASSWORD_HASH)}, 'remember-ada', NULL, 'fr', 'users/ada/avatar.png', now(), now())
             RETURNING id`,
        ),
    );
    const graceId = Number(
        scalarText(
            url,
            `INSERT INTO users
             (first_name, last_name, email, email_verified_at, password, remember_token, pending_email, locale, avatar_path, created_at, updated_at)
             VALUES ('Grace', 'Hopper', ${sqlString(graceEmail)}, NULL, ${sqlString(PASSWORD_HASH)}, 'remember-grace', 'grace-new@example.test', 'de', NULL, now(), now())
             RETURNING id`,
        ),
    );

    return { name, url, adaId, adaEmail, graceId, graceEmail };
}

function prepareSeeded(prefix: string): { name: string; url: string } {
    const name = uniqueDatabaseName(prefix);
    createDatabase(name);
    const url = databaseUrlFor(name);

    const migrated = runAppCommand(url, ['migrate', '--force']);
    expect(migrated.status, migrated.stderr).toBe(0);

    const seeded = runAppCommand(url, ['db:seed', '--force']);
    expect(seeded.status, seeded.stderr).toBe(0);

    return { name, url };
}

async function signInAt(
    page: Page,
    baseUrl: string,
    email: string,
    password: string,
    firstName: string,
): Promise<void> {
    await page.goto(`${baseUrl}/login`);
    await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
    const escapedBase = baseUrl.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    await expect(page).toHaveURL(new RegExp(`^${escapedBase}/teams/\\d+/dashboard$`));
    await expect(page.getByRole('heading', { name: `Hello, ${firstName}` })).toBeVisible();
}

test('US1 a visitor signs up with a personal team', async ({ page, context, request, browser }) => {
    test.slow();
    const db = databaseUrl();
    const adaEmail = newAddress();

    await test.step('US1.1 sign up creates the personal team and owner membership', async () => {
        const before = counts(db);
        await signUp(page, adaEmail);
        const after = counts(db);

        expect(after).toEqual({
            users: before.users + 1,
            teams: before.teams + 1,
            teamUser: before.teamUser + 1,
        });

        const graph = graphFor(db, adaEmail);
        expect(graph.links).toHaveLength(1);
        expect(graph.links[0]).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });
        expect(graph.currentTeamId).toBe(graph.links[0]!.team_id);
    });

    await test.step('US1.2 sign out, register through the API, and sign out', async () => {
        await logOutFromNotice(page);

        const xsrfCookie = () =>
            page.evaluate(() => {
                const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]*)/);

                return match ? decodeURIComponent(match[1]!) : '';
            });
        let xsrf = await xsrfCookie();
        if (!xsrf) {
            await page.goto('/login');
            await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
            xsrf = await xsrfCookie();
        }
        expect(xsrf, 'the XSRF-TOKEN cookie').not.toBe('');

        const apiEmail = newAddress();
        const before = counts(db);
        const origin = new URL(page.url()).origin;
        const response = await context.request.post(`${origin}/api/auth/register`, {
            data: {
                first_name: 'Ada',
                last_name: 'Lovelace',
                email: apiEmail,
                password: PASSWORD,
                password_confirmation: PASSWORD,
            },
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': xsrf,
            },
        });

        expect(response.status()).toBe(201);
        const body = (await response.json()) as {
            success: boolean;
            message: string;
            data: Record<string, unknown>;
        };
        expect(body).toMatchObject({ success: true, message: 'M_AUTH_REGISTER' });
        expect(body.data.email).toBe(apiEmail);
        expect(body.data).not.toHaveProperty('current_team_id');
        expect(body.data).not.toHaveProperty('password');
        expect(body.data).not.toHaveProperty('remember_token');

        const after = counts(db);
        expect(after).toEqual({
            users: before.users + 1,
            teams: before.teams + 1,
            teamUser: before.teamUser + 1,
        });

        const graph = graphFor(db, apiEmail);
        expect(graph.links).toHaveLength(1);
        expect(graph.links[0]).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });
        expect(graph.currentTeamId).toBe(graph.links[0]!.team_id);

        await page.goto('/verify-email');
        await expect(page.getByRole('heading', { name: 'Check your inbox' })).toBeVisible();
        await logOutFromNotice(page);
    });

    await test.step('US1.3 an invalid form adds no team or membership', async () => {
        const before = counts(db);

        await page.goto('/register');
        await expect(page.getByRole('heading', { name: 'Create an account' })).toBeVisible();
        await page.getByLabel('First name').fill('Ada');
        await page.getByLabel('Last name').fill('Lovelace');
        await page.getByLabel('Email').fill(adaEmail);
        await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
        await page.getByLabel('Confirm password').fill('Different123');
        await page.getByRole('button', { name: 'Create account' }).click();

        await expectFieldError(
            page,
            page.getByLabel('Email'),
            'The :attribute has already been taken.'.replace(':attribute', 'email'),
        );
        await expectFieldError(
            page,
            page.getByLabel('Password', { exact: true }),
            'The :attribute field confirmation does not match.'.replace(':attribute', 'password'),
        );
        await expect(page).toHaveURL('/register');
        expect(counts(db)).toEqual(before);
    });

    await test.step('US1.4 a failed current-team update shows Server Error and rolls back', async () => {
        const name = uniqueDatabaseName('e2e_t36_us14');
        const url = databaseUrlFor(name);
        const email = newAddress();
        const suffix = randomUUID().replaceAll('-', '').slice(0, 8);
        const fn = `e2e_t36_check_${suffix}`;
        let isolatedContext: BrowserContext | null = null;
        let isolatedApp: RunningApp | null = null;
        let databaseCreated = false;
        let triggerInstalled = false;

        try {
            createDatabase(name);
            databaseCreated = true;
            const migrated = runAppCommand(url, ['migrate', '--force']);
            expect(migrated.status, migrated.stderr).toBe(0);

            executeSql(
                url,
                `CREATE OR REPLACE FUNCTION ${fn}() RETURNS trigger AS $$
                 BEGIN
                   IF OLD.email = TG_ARGV[0] AND NEW.current_team_id IS NOT NULL THEN
                     RAISE EXCEPTION 'test failure on current team update';
                   END IF;
                   RETURN NEW;
                 END
                 $$ LANGUAGE plpgsql`,
            );
            executeSql(
                url,
                `CREATE TRIGGER ${fn}_trigger BEFORE UPDATE OF current_team_id ON users
                 FOR EACH ROW EXECUTE FUNCTION ${fn}(${sqlString(email)})`,
            );
            triggerInstalled = true;

            isolatedApp = await startAppServer(url, { APP_DEBUG: 'false' });
            isolatedContext = await browser.newContext();
            const isoPage = await isolatedContext.newPage();
            await isoPage.goto(`${isolatedApp.baseUrl}/register`);
            await expect(isoPage.getByRole('heading', { name: 'Create an account' })).toBeVisible();
            await isoPage.getByLabel('First name').fill('Ada');
            await isoPage.getByLabel('Last name').fill('Lovelace');
            await isoPage.getByLabel('Email').fill(email);
            await isoPage.getByLabel('Password', { exact: true }).fill(PASSWORD);
            await isoPage.getByLabel('Confirm password').fill(PASSWORD);

            const [response] = await Promise.all([
                isoPage.waitForResponse(
                    (result) => result.request().method() === 'POST' && new URL(result.url()).pathname === '/register',
                ),
                isoPage.getByRole('button', { name: 'Create account' }).click(),
            ]);

            expect(response.status()).toBe(500);
            await expect(isoPage.getByText('Server Error', { exact: true })).toBeVisible();
            expect(counts(url)).toEqual({ users: 0, teams: 0, teamUser: 0 });
            expect(verificationJobCount(url)).toBe(0);
            await isoPage.waitForTimeout(500);
            expect(await emailCountTo(request, email, 'Verify your email address')).toBe(0);
        } finally {
            if (triggerInstalled) {
                try {
                    executeSql(url, `DROP TRIGGER IF EXISTS ${fn}_trigger ON users`);
                } catch {
                    // The database may already be gone.
                }
                try {
                    executeSql(url, `DROP FUNCTION IF EXISTS ${fn}()`);
                } catch {
                    // The database may already be gone.
                }
            }
            if (isolatedContext) {
                await isolatedContext.close();
            }
            if (isolatedApp) {
                await isolatedApp.stop();
            }
            if (databaseCreated) {
                try {
                    dropDatabase(name);
                } catch {
                    // Keep the original failure if cleanup also fails.
                }
            }
        }
    });

    await test.step('US1.9 verifying and changing the profile name keeps the team name', async () => {
        await page.goto('/login');
        await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
        await page.getByLabel('Email').fill(adaEmail);
        await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
        await page.getByRole('button', { name: 'Log in' }).click();
        await expect(page.getByRole('heading', { name: 'Check your inbox' })).toBeVisible();

        await verify(page, request, adaEmail);

        const before = graphFor(db, adaEmail);
        expect(before.links).toHaveLength(1);
        expect(before.links[0]).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });

        await page.goto('/settings/profile');
        await expect(page.getByRole('heading', { name: 'Profile', exact: true })).toBeVisible();
        await page.getByLabel('First name').fill('Ada');
        await page.getByLabel('Last name').fill('Byron');
        await page.getByRole('button', { name: 'Save' }).click();

        await expect(page).toHaveURL('/settings/profile');
        await expect(page.getByText('Your profile has been saved.', { exact: true })).toBeVisible();
        await expect(page.getByLabel('First name')).toHaveValue('Ada');
        await expect(page.getByLabel('Last name')).toHaveValue('Byron');

        const after = graphFor(db, adaEmail);
        expect(after).toEqual(before);
        expect(after.links[0]!.name).toBe('Ada Lovelace');

        await accountMenu(page).click();
        await expect(page.getByRole('menu')).toContainText('Ada Byron');
        await page.keyboard.press('Escape');
    });
});

test('US2 existing customers keep their accounts and get personal teams', async ({ browser }) => {
    test.slow();

    await test.step('US2.1 migrating existing users gives each a personal team', async () => {
        const fixture = preparePreTeams('e2e_t36_us21');
        let context: BrowserContext | null = null;
        let app: RunningApp | null = null;

        try {
            const first = runAppCommand(fixture.url, ['migrate', '--force']);
            expect(first.status, first.stderr).toBe(0);
            const second = runAppCommand(fixture.url, ['migrate', '--force']);
            expect(second.status, second.stderr).toBe(0);

            const ada = graphFor(fixture.url, fixture.adaEmail);
            expect(ada.links).toHaveLength(1);
            expect(ada.links[0]).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });
            expect(ada.currentTeamId).toBe(ada.links[0]!.team_id);

            const grace = graphFor(fixture.url, fixture.graceEmail);
            expect(grace.links).toHaveLength(1);
            expect(grace.links[0]).toMatchObject({ name: 'Grace Hopper', personal: true, role: 'owner' });
            expect(grace.currentTeamId).toBe(grace.links[0]!.team_id);
            expect(ada.links[0]!.team_id).not.toBe(grace.links[0]!.team_id);
            expect(counts(fixture.url)).toEqual({ users: 2, teams: 2, teamUser: 2 });

            app = await startAppServer(fixture.url);
            context = await browser.newContext();
            const page = await context.newPage();
            await signInAt(page, app.baseUrl, fixture.adaEmail, PASSWORD, 'Ada');
        } finally {
            if (context) {
                await context.close();
            }
            if (app) {
                await app.stop();
            }
            dropDatabase(fixture.name);
        }
    });

    await test.step('US2.2 the seeder graph lets the seeded user sign in', async () => {
        const fixture = prepareSeeded('e2e_t36_us22');
        let context: BrowserContext | null = null;
        let app: RunningApp | null = null;

        try {
            const graph = graphFor(fixture.url, 'test@example.com');
            expect(graph.links).toHaveLength(1);
            expect(graph.links[0]).toMatchObject({ name: 'Test User', personal: true, role: 'owner' });
            expect(graph.currentTeamId).toBe(graph.links[0]!.team_id);
            expect(scalarInt(fixture.url, 'SELECT COUNT(*) FROM teams')).toBe(1);
            expect(scalarInt(fixture.url, 'SELECT COUNT(*) FROM team_user')).toBe(1);

            app = await startAppServer(fixture.url);
            context = await browser.newContext();
            const page = await context.newPage();
            await signInAt(page, app.baseUrl, 'test@example.com', 'password', 'Test');
        } finally {
            if (context) {
                await context.close();
            }
            if (app) {
                await app.stop();
            }
            dropDatabase(fixture.name);
        }
    });

    await test.step('US2.3 a failed backfill rolls back and the retry succeeds', async () => {
        const fixture = preparePreTeams('e2e_t36_us23');
        const suffix = randomUUID().replaceAll('-', '').slice(0, 8);
        const fn = `e2e_t36_reject_${suffix}`;
        let context: BrowserContext | null = null;
        let app: RunningApp | null = null;

        try {
            executeSql(
                fixture.url,
                `CREATE OR REPLACE FUNCTION ${fn}() RETURNS trigger AS $$
                 BEGIN
                   IF OLD.id = TG_ARGV[0]::bigint THEN
                     RAISE EXCEPTION 'test failure on Ada update';
                   END IF;
                   RETURN NEW;
                 END
                 $$ LANGUAGE plpgsql`,
            );
            executeSql(
                fixture.url,
                `CREATE TRIGGER ${fn}_trigger BEFORE UPDATE ON users
                 FOR EACH ROW EXECUTE FUNCTION ${fn}(${sqlString(String(fixture.adaId))})`,
            );

            let failed;
            try {
                failed = runAppCommand(fixture.url, ['migrate', '--force']);
            } finally {
                executeSql(fixture.url, `DROP TRIGGER IF EXISTS ${fn}_trigger ON users`);
                executeSql(fixture.url, `DROP FUNCTION IF EXISTS ${fn}()`);
            }
            expect(failed.status, failed.stderr).not.toBe(0);

            expect(
                scalarInt(
                    fixture.url,
                    "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name IN ('teams', 'team_user', 'invitations', 'subscriptions', 'webhook_endpoints', 'webhook_deliveries')",
                ),
            ).toBe(0);
            expect(
                scalarInt(
                    fixture.url,
                    "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'users' AND column_name = 'current_team_id'",
                ),
            ).toBe(0);
            expect(
                scalarInt(
                    fixture.url,
                    `SELECT COUNT(*) FROM migrations WHERE migration IN (${sqlString(TEAMS_MIGRATION)}, ${sqlString(INVITATIONS_MIGRATION)}, ${sqlString(SUBSCRIPTIONS_MIGRATION)}, ${sqlString(WEBHOOKS_MIGRATION)}, ${sqlString(UPDATE_SUBSCRIPTIONS_MIGRATION)})`,
                ),
            ).toBe(0);
            expect(scalarInt(fixture.url, 'SELECT COUNT(*) FROM users')).toBe(2);

            const retried = runAppCommand(fixture.url, ['migrate', '--force']);
            expect(retried.status, retried.stderr).toBe(0);

            const ada = graphFor(fixture.url, fixture.adaEmail);
            expect(ada.links).toHaveLength(1);
            expect(ada.links[0]).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });
            expect(ada.currentTeamId).toBe(ada.links[0]!.team_id);

            app = await startAppServer(fixture.url);
            context = await browser.newContext();
            const page = await context.newPage();
            await signInAt(page, app.baseUrl, fixture.adaEmail, PASSWORD, 'Ada');
        } finally {
            if (context) {
                await context.close();
            }
            if (app) {
                await app.stop();
            }
            dropDatabase(fixture.name);
        }
    });
});
