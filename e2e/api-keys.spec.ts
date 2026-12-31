import { createHash } from 'node:crypto';

import { expect, test, type Browser, type BrowserContext, type Locator, type Page } from '@playwright/test';

import { runAppCommand, startAppServer } from './app';
import {
    createDatabase,
    databaseUrlFor,
    dropDatabase,
    executeSql,
    queryRows,
    scalarInt,
    scalarText,
    sqlString,
    uniqueDatabaseName,
} from './database';
import { PASSWORD, createAccount, newAddress, signOut } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';

interface IsolatedApp {
    db: string;
    newPage: () => Promise<Page>;
    close: () => Promise<void>;
}

async function openIsolatedApp(browser: Browser, prefix: string): Promise<IsolatedApp> {
    const dbName = uniqueDatabaseName(prefix);
    createDatabase(dbName);
    const db = databaseUrlFor(dbName);

    try {
        const migrated = runAppCommand(db, ['migrate', '--force']);
        expect(migrated.status, migrated.stderr).toBe(0);
        const app = await startAppServer(db, { QUEUE_CONNECTION: 'sync' });
        const contexts: BrowserContext[] = [];

        return {
            db,
            newPage: async () => {
                const context = await browser.newContext({ baseURL: app.baseUrl });
                contexts.push(context);
                return context.newPage();
            },
            close: async () => {
                for (const context of contexts) {
                    await context.close();
                }
                await app.stop();
                try {
                    dropDatabase(dbName);
                } catch {
                    // Keep the original failure if cleanup also fails.
                }
            },
        };
    } catch (error) {
        try {
            dropDatabase(dbName);
        } catch {
            // Keep the original failure if cleanup also fails.
        }
        throw error;
    }
}

function insertId(db: string, sql: string): number {
    const firstLine = scalarText(db, sql).split('\n')[0]?.trim() ?? '';
    const id = Number(firstLine);
    if (!Number.isInteger(id) || id <= 0) {
        throw new Error(`expected an inserted id from SQL, got ${JSON.stringify(firstLine)}`);
    }

    return id;
}

function insertTeam(db: string, name: string, personal = false): number {
    return insertId(
        db,
        `INSERT INTO teams (name, personal, created_at, updated_at)
         VALUES (${sqlString(name)}, ${personal}, now(), now())
         RETURNING id`,
    );
}

function insertMembership(db: string, teamId: number, userId: number, role: 'owner' | 'member'): void {
    executeSql(
        db,
        `INSERT INTO team_user (team_id, user_id, role)
         VALUES (${teamId}, ${userId}, ${sqlString(role)})`,
    );
}

function insertVerifiedUser(
    db: string,
    firstName: string,
    lastName: string,
    email: string,
): { userId: number; personalTeamId: number } {
    const userId = insertId(
        db,
        `INSERT INTO users (first_name, last_name, email, email_verified_at, password, created_at, updated_at)
         VALUES (${sqlString(firstName)}, ${sqlString(lastName)}, ${sqlString(email)}, now(), ${sqlString(PASSWORD_HASH)}, now(), now())
         RETURNING id`,
    );
    const personalTeamId = insertTeam(db, `${firstName} ${lastName}`, true);
    insertMembership(db, personalTeamId, userId, 'owner');
    executeSql(db, `UPDATE users SET current_team_id = ${personalTeamId} WHERE id = ${userId}`);

    return { userId, personalTeamId };
}

function userByEmail(db: string, email: string): { id: number; current_team_id: number | null } {
    const rows = queryRows<{ id: number; current_team_id: number | null }>(
        db,
        `SELECT id, current_team_id FROM users WHERE email = ${sqlString(email)}`,
    );
    if (rows.length !== 1) {
        throw new Error(`expected one user for ${email}, found ${rows.length}`);
    }

    return rows[0]!;
}

function setCurrentTeam(db: string, userId: number, teamId: number): void {
    executeSql(db, `UPDATE users SET current_team_id = ${teamId} WHERE id = ${userId}`);
}

function insertApiKey(
    db: string,
    teamId: number,
    createdBy: number,
    name: string,
    scopes: string[],
    options: { createdAt?: string; lastUsedAt?: string | null } = {},
): { id: number; keyHash: string } {
    const createdAt = options.createdAt ?? '2026-01-01 10:00:00';
    const lastUsedAt = options.lastUsedAt ? `${sqlString(options.lastUsedAt)}::timestamp` : 'NULL';
    const keyHash = createHash('sha256').update(`seed:${teamId}:${name}:${createdAt}`).digest('hex');
    const id = insertId(
        db,
        `INSERT INTO api_keys (team_id, created_by, name, key_hash, scopes, last_used_at, created_at, updated_at)
         VALUES (${teamId}, ${createdBy}, ${sqlString(name)}, ${sqlString(keyHash)},
                 ${sqlString(JSON.stringify(scopes))}::jsonb, ${lastUsedAt},
                 ${sqlString(createdAt)}::timestamp, ${sqlString(createdAt)}::timestamp)
         RETURNING id`,
    );

    return { id, keyHash };
}

const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

async function expectToast(page: Page, message: string): Promise<void> {
    await expect(notifications(page).getByText(message, { exact: true }).last()).toBeVisible();
}

function keyRow(page: Page, name: string): Locator {
    return page.locator('li').filter({ has: page.getByText(name, { exact: true }) });
}

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();
}

async function signInExisting(page: Page, email: string, password: string, firstName: string): Promise<void> {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
    await page.getByLabel('Email', { exact: true }).fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in', exact: true }).click();
    await expect(page).toHaveURL(/\/teams\/\d+\/dashboard$/);
    await expect(page.getByRole('heading', { name: `Hello, ${firstName}` })).toBeVisible();
}

function keyCount(db: string, teamId: number): number {
    return scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${teamId}`);
}

test('US1 an owner creates API keys and sees the plain key one time', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t26_us1');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        setCurrentTeam(db, ada.id, acmeId);
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');
        const outsiderEmail = newAddress();
        insertVerifiedUser(db, 'Out', 'Sider', outsiderEmail);
        const settingsUrl = `/teams/${acmeId}/settings`;

        await adaPage.goto(settingsUrl);

        await test.step('US1.1 the API keys section starts empty', async () => {
            await expect(adaPage.getByRole('heading', { name: 'API keys', exact: true })).toBeVisible();
            await expect(adaPage.getByLabel('Name', { exact: true })).toBeVisible();
            await expect(adaPage.getByRole('checkbox', { name: 'Read', exact: true })).toBeChecked();
            await expect(adaPage.getByRole('checkbox', { name: 'Write', exact: true })).not.toBeChecked();
            await expect(adaPage.getByRole('button', { name: 'Create API key', exact: true })).toBeVisible();
            await expect(adaPage.getByRole('button', { name: 'Revoke', exact: true })).toHaveCount(0);
        });

        let plainKey = '';

        await test.step('US1.2 the owner creates a key and sees it one time', async () => {
            await adaPage.getByLabel('Name', { exact: true }).fill('CI');
            await adaPage.getByRole('checkbox', { name: 'Write', exact: true }).check();
            await adaPage.getByRole('button', { name: 'Create API key', exact: true }).click();

            await expect(adaPage).toHaveURL(settingsUrl);
            await expectToast(adaPage, 'The API key has been created.');

            const alert = adaPage.getByRole('alert').filter({ hasText: 'New API key' });
            await expect(alert).toBeVisible();
            await expect(alert.getByText('New API key', { exact: true })).toBeVisible();
            await expect(
                alert.getByText('Copy this key now. It will not be shown again.', { exact: true }),
            ).toBeVisible();
            const code = alert.locator('code');
            await expect(code).toBeVisible();
            plainKey = (await code.innerText()).trim();
            expect(plainKey).toMatch(/^sk_[A-Za-z0-9]{64}$/);

            const row = keyRow(adaPage, 'CI');
            await expect(row).toBeVisible();
            await expect(row.getByText('Read', { exact: true })).toBeVisible();
            await expect(row.getByText('Write', { exact: true })).toBeVisible();
            await expect(row.getByText(/^Created /)).toBeVisible();
            await expect(row.getByText('Never used', { exact: true })).toBeVisible();
            await expect(row.getByRole('button', { name: 'Revoke', exact: true })).toBeVisible();

            const rows = queryRows<Record<string, unknown>>(
                db,
                `SELECT * FROM api_keys WHERE team_id = ${acmeId} ORDER BY id`,
            );
            expect(rows).toHaveLength(1);
            expect(rows[0]!.name).toBe('CI');
            expect(rows[0]!.key_hash).toBe(createHash('sha256').update(plainKey).digest('hex'));
            expect(JSON.stringify(rows[0])).not.toContain(plainKey);
        });

        await test.step('US1.2 a reload hides the plain key and keeps the key row', async () => {
            await adaPage.reload();
            await expect(adaPage.getByRole('heading', { name: 'API keys', exact: true })).toBeVisible();
            await expect(adaPage.getByRole('alert').filter({ hasText: 'New API key' })).toHaveCount(0);
            expect(await adaPage.locator('body').innerText()).not.toContain(plainKey);
            await expect(keyRow(adaPage, 'CI')).toBeVisible();
        });

        await test.step('US1.3 the owner creates a read-only key', async () => {
            await expect(adaPage.getByRole('checkbox', { name: 'Read', exact: true })).toBeChecked();
            await expect(adaPage.getByRole('checkbox', { name: 'Write', exact: true })).not.toBeChecked();
            await adaPage.getByLabel('Name', { exact: true }).fill('Read only');
            await adaPage.getByRole('button', { name: 'Create API key', exact: true }).click();

            await expect(adaPage).toHaveURL(settingsUrl);
            await expectToast(adaPage, 'The API key has been created.');
            const row = keyRow(adaPage, 'Read only');
            await expect(row).toBeVisible();
            await expect(row.getByText('Read', { exact: true })).toBeVisible();
            await expect(row.getByText('Write', { exact: true })).toHaveCount(0);
            expect(keyCount(db, acmeId)).toBe(2);
        });

        await test.step('US1.6 an empty name shows the required error and adds no row', async () => {
            const before = keyCount(db, acmeId);
            await adaPage.getByLabel('Name', { exact: true }).fill('');
            // Native validation would stop the form before the server error can show.
            await adaPage
                .locator('form')
                .filter({ has: adaPage.getByRole('button', { name: 'Create API key', exact: true }) })
                .evaluate((element: HTMLFormElement) => {
                    element.noValidate = true;
                });
            await adaPage.getByRole('button', { name: 'Create API key', exact: true }).click();

            await expectFieldError(adaPage, adaPage.getByLabel('Name', { exact: true }), 'The name field is required.');
            expect(keyCount(db, acmeId)).toBe(before);
        });

        await test.step('US1.7 a create with no scopes shows the scope error and adds no row', async () => {
            const before = keyCount(db, acmeId);
            const read = adaPage.getByRole('checkbox', { name: 'Read', exact: true });
            const write = adaPage.getByRole('checkbox', { name: 'Write', exact: true });
            if (await read.isChecked()) {
                await read.click();
            }
            if (await write.isChecked()) {
                await write.click();
            }
            await adaPage.getByLabel('Name', { exact: true }).fill('No scopes');
            await adaPage.getByRole('button', { name: 'Create API key', exact: true }).click();

            await expect(adaPage.getByText('Choose at least one scope.', { exact: true })).toBeVisible();
            expect(keyCount(db, acmeId)).toBe(before);
        });

        await test.step('US1.8 a team with ten keys refuses an eleventh', async () => {
            const fullId = insertTeam(db, 'Full');
            insertMembership(db, fullId, ada.id, 'owner');
            for (let index = 0; index < 10; index += 1) {
                insertApiKey(db, fullId, ada.id, `Full key ${index}`, ['read']);
            }
            await adaPage.goto(`/teams/${fullId}/settings`);
            await expect(adaPage.getByRole('heading', { name: 'API keys', exact: true })).toBeVisible();
            await expect(adaPage.getByRole('checkbox', { name: 'Read', exact: true })).toBeChecked();
            await adaPage.getByLabel('Name', { exact: true }).fill('Eleventh');
            await adaPage.getByRole('button', { name: 'Create API key', exact: true }).click();

            await expectFieldError(
                adaPage,
                adaPage.getByLabel('Name', { exact: true }),
                'You can have at most 10 API keys per team.',
            );
            expect(keyCount(db, fullId)).toBe(10);
        });

        await test.step('US1.9 a member gets 403 and an outsider gets 404', async () => {
            await signOut(adaPage);
            await signInExisting(adaPage, graceEmail, PASSWORD, 'Grace');
            await adaPage.goto(settingsUrl);
            await expect(adaPage.getByText('403', { exact: true })).toBeVisible();
            await expect(adaPage.getByText('Forbidden', { exact: true })).toBeVisible();
            await adaPage.goto('/dashboard');
            await expect(adaPage.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();

            await signOut(adaPage);
            await signInExisting(adaPage, outsiderEmail, PASSWORD, 'Out');
            await adaPage.goto(settingsUrl);
            await expect(adaPage.getByText('404', { exact: true })).toBeVisible();
            await expect(adaPage.getByText('Not Found', { exact: true })).toBeVisible();
        });
    } finally {
        await close();
    }
});

test('US2 an owner lists and revokes API keys', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t26_us2');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        setCurrentTeam(db, ada.id, acmeId);
        insertApiKey(db, acmeId, ada.id, 'First', ['read'], {
            createdAt: '2026-01-01 10:00:00',
            lastUsedAt: null,
        });
        insertApiKey(db, acmeId, ada.id, 'Used', ['read', 'write'], {
            createdAt: '2026-01-02 10:00:00',
            lastUsedAt: '2026-01-15 12:00:00',
        });
        const outsiderEmail = newAddress();
        insertVerifiedUser(db, 'Out', 'Sider', outsiderEmail);
        const settingsUrl = `/teams/${acmeId}/settings`;

        await adaPage.goto(settingsUrl);

        await test.step('US2.1 the owner sees the key rows and their dates', async () => {
            await expect(adaPage.getByRole('heading', { name: 'API keys', exact: true })).toBeVisible();
            const first = keyRow(adaPage, 'First');
            await expect(first).toBeVisible();
            await expect(first.getByText('Read', { exact: true })).toBeVisible();
            await expect(first.getByText('Write', { exact: true })).toHaveCount(0);
            await expect(first.getByText(/^Created /)).toBeVisible();
            await expect(first.getByText('Never used', { exact: true })).toBeVisible();
            await expect(first.getByRole('button', { name: 'Revoke', exact: true })).toBeVisible();

            const used = keyRow(adaPage, 'Used');
            await expect(used).toBeVisible();
            await expect(used.getByText('Read', { exact: true })).toBeVisible();
            await expect(used.getByText('Write', { exact: true })).toBeVisible();
            await expect(used.getByText(/^Created /)).toBeVisible();
            await expect(used.getByText(/^Last used /)).toBeVisible();
            await expect(used.getByText('Never used', { exact: true })).toHaveCount(0);
            await expect(used.getByRole('button', { name: 'Revoke', exact: true })).toBeVisible();
        });

        await test.step('US2.2 the owner confirms the revoke dialog and revokes the key', async () => {
            const first = keyRow(adaPage, 'First');
            await first.getByRole('button', { name: 'Revoke', exact: true }).click();
            const dialog = adaPage.getByRole('alertdialog', { name: 'Revoke API key', exact: true });
            await expect(dialog).toBeVisible();
            await expect(dialog).toHaveAccessibleDescription('This key will stop working immediately.');
            await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
            const confirm = dialog.getByRole('button', { name: 'Revoke', exact: true });
            await expect(confirm).toBeVisible();
            await expect(confirm).toHaveClass(/destructive/);

            await adaPage.keyboard.press('Escape');
            await expect(dialog).toBeHidden();
            await expect(first).toBeVisible();
            expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'First'`)).toBe(1);

            await first.getByRole('button', { name: 'Revoke', exact: true }).click();
            await expect(dialog).toBeVisible();
            await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
            await expect(dialog).toBeHidden();
            await expect(first).toBeVisible();
            expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'First'`)).toBe(1);

            await first.getByRole('button', { name: 'Revoke', exact: true }).click();
            await expect(dialog).toBeVisible();
            await dialog.getByRole('button', { name: 'Revoke', exact: true }).click();
            await expect(dialog).toBeHidden();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expectToast(adaPage, 'The API key has been revoked.');
            await expect(keyRow(adaPage, 'First')).toHaveCount(0);
            await expect(keyRow(adaPage, 'Used')).toBeVisible();
            expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'First'`)).toBe(0);
            expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'Used'`)).toBe(1);
        });

        await test.step('US2.5 an outsider gets 404 on the settings page', async () => {
            await signOut(adaPage);
            await signInExisting(adaPage, outsiderEmail, PASSWORD, 'Out');
            await adaPage.goto(settingsUrl);
            await expect(adaPage.getByText('404', { exact: true })).toBeVisible();
            await expect(adaPage.getByText('Not Found', { exact: true })).toBeVisible();
        });
    } finally {
        await close();
    }
});

test('US3 removing a member revokes the keys they made', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t26_us3');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        setCurrentTeam(db, ada.id, acmeId);
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');
        insertApiKey(db, acmeId, ada.id, 'Ada CI', ['read']);
        insertApiKey(db, acmeId, grace.userId, 'Grace CI', ['read']);

        await adaPage.goto(`/teams/${acmeId}/members`);
        await expect(adaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();
        const graceRow = adaPage.locator('li').filter({ has: adaPage.getByText(graceEmail, { exact: true }) });
        await expect(graceRow).toBeVisible();
        await graceRow.getByRole('button', { name: 'Remove', exact: true }).click();

        await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
        await expectToast(adaPage, 'The member has been removed.');

        await adaPage.goto(`/teams/${acmeId}/settings`);
        await expect(adaPage.getByRole('heading', { name: 'API keys', exact: true })).toBeVisible();
        await expect(keyRow(adaPage, 'Ada CI')).toBeVisible();
        await expect(keyRow(adaPage, 'Grace CI')).toHaveCount(0);
        expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'Grace CI'`)).toBe(0);
        expect(scalarInt(db, `SELECT COUNT(*) FROM api_keys WHERE team_id = ${acmeId} AND name = 'Ada CI'`)).toBe(1);
    } finally {
        await close();
    }
});
