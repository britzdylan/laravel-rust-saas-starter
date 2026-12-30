import {
    expect,
    test,
    type APIRequestContext,
    type Browser,
    type BrowserContext,
    type Locator,
    type Page,
} from '@playwright/test';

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
import { PASSWORD, createAccount, expectFitsEachScreen, newAddress } from './support';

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

function membershipRows(db: string, teamId: number): { user_id: number; role: string }[] {
    return queryRows<{ user_id: number; role: string }>(
        db,
        `SELECT user_id, role::text AS role FROM team_user WHERE team_id = ${teamId} ORDER BY user_id`,
    );
}

function memberRole(db: string, teamId: number, userId: number): string | null {
    const rows = queryRows<{ role: string }>(
        db,
        `SELECT role::text AS role FROM team_user WHERE team_id = ${teamId} AND user_id = ${userId}`,
    );

    return rows[0]?.role ?? null;
}

function ownerCount(db: string, teamId: number): number {
    return scalarInt(db, `SELECT COUNT(*) FROM team_user WHERE team_id = ${teamId} AND role = 'owner'`);
}

const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

async function expectToast(page: Page, message: string): Promise<void> {
    await expect(notifications(page).getByText(message, { exact: true }).last()).toBeVisible();
}

function memberRow(page: Page, email: string): Locator {
    return page.locator('li').filter({ has: page.getByText(email, { exact: true }) });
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

async function openTeamMenu(page: Page, currentTeam: string): Promise<Locator> {
    await page.getByRole('button', { name: `Team menu ${currentTeam}`, exact: true }).click();
    const menu = page.getByRole('menu');
    await expect(menu).toBeVisible();
    await expect(menu.getByText('Teams', { exact: true })).toBeVisible();

    return menu;
}

async function expectMembersMenuItem(menu: Locator, teamId: number): Promise<Locator> {
    const item = menu.getByRole('menuitem', { name: 'Members', exact: true });
    await expect(item).toBeVisible();
    await expect(item).toHaveAttribute('href', `/teams/${teamId}/members`);

    return item;
}

async function expectAbove(above: Locator, below: Locator): Promise<void> {
    const upper = (await above.boundingBox())!;
    const lower = (await below.boundingBox())!;
    expect(upper.y).toBeLessThan(lower.y);
}

async function prepareTeamWithOwner(
    page: Page,
    request: APIRequestContext,
    db: string,
): Promise<{ adaEmail: string; adaId: number; acmeId: number }> {
    const adaEmail = await createAccount(page, request);
    const ada = userByEmail(db, adaEmail);
    const acmeId = insertTeam(db, 'Acme');
    insertMembership(db, acmeId, ada.id, 'owner');
    setCurrentTeam(db, ada.id, acmeId);

    return { adaEmail, adaId: ada.id, acmeId };
}

test('US1 a member opens the members page from the team menu', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t40_us1');

    try {
        const adaPage = await newPage();
        const { adaEmail, acmeId } = await prepareTeamWithOwner(adaPage, request, db);
        const applicationName = (await adaPage.title()).split(' · ')[1]!;
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');
        const otherOwner = insertVerifiedUser(db, 'Other', 'Owner', newAddress());
        const otherTeamId = insertTeam(db, 'Other');
        insertMembership(db, otherTeamId, otherOwner.userId, 'owner');

        await test.step('US1.1 and US1.3 the owner sees the menu item and the members page', async () => {
            await adaPage.goto(`/teams/${acmeId}/dashboard`);
            await expect(adaPage.getByRole('heading', { name: 'Hello, Ada', exact: true })).toBeVisible();

            const menu = await openTeamMenu(adaPage, 'Acme');
            const membersItem = await expectMembersMenuItem(menu, acmeId);
            const settingsItem = menu.getByRole('menuitem', { name: 'Team settings', exact: true });
            const createItem = menu.getByRole('menuitem', { name: 'Create team', exact: true });
            await expect(settingsItem).toBeVisible();
            await expect(createItem).toBeVisible();
            await expectAbove(membersItem, settingsItem);
            await expectAbove(settingsItem, createItem);

            await membersItem.click();
            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expect(adaPage).toHaveTitle(`Members · ${applicationName}`);
            await expect(adaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

            const adaRow = memberRow(adaPage, adaEmail);
            await expect(adaRow).toBeVisible();
            await expect(adaRow.getByText('Ada Lovelace', { exact: true })).toBeVisible();
            await expect(adaRow.getByText(adaEmail, { exact: true })).toBeVisible();
            await expect(adaRow.getByText('Owner', { exact: true })).toBeVisible();
            await expect(adaRow.getByRole('button', { name: 'Make member', exact: true })).toBeVisible();
            await expect(adaRow.getByRole('button', { name: 'Remove', exact: true })).toHaveCount(0);

            const graceRow = memberRow(adaPage, graceEmail);
            await expect(graceRow).toBeVisible();
            await expect(graceRow.getByText('Grace Hopper', { exact: true })).toBeVisible();
            await expect(graceRow.getByText(graceEmail, { exact: true })).toBeVisible();
            await expect(graceRow.getByText('Member', { exact: true })).toBeVisible();
            await expect(graceRow.getByRole('button', { name: 'Make owner', exact: true })).toBeVisible();
            await expect(graceRow.getByRole('button', { name: 'Remove', exact: true })).toBeVisible();

            await expect(adaPage.getByRole('button', { name: 'Leave team', exact: true })).toBeVisible();
            await expectFitsEachScreen(adaPage);
        });

        await test.step('US1.2 and US1.3 a member sees the menu item and no owner controls', async () => {
            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(`/teams/${acmeId}/dashboard`);
            await expect(gracePage.getByRole('heading', { name: 'Hello, Grace', exact: true })).toBeVisible();

            const menu = await openTeamMenu(gracePage, 'Acme');
            const membersItem = await expectMembersMenuItem(menu, acmeId);
            await expect(menu.getByRole('menuitem', { name: 'Team settings', exact: true })).toHaveCount(0);
            const createItem = menu.getByRole('menuitem', { name: 'Create team', exact: true });
            await expect(createItem).toBeVisible();
            await expectAbove(membersItem, createItem);

            await membersItem.click();
            await expect(gracePage).toHaveURL(`/teams/${acmeId}/members`);
            await expect(gracePage).toHaveTitle(`Members · ${applicationName}`);
            await expect(gracePage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

            const adaRow = memberRow(gracePage, adaEmail);
            await expect(adaRow.getByText('Ada Lovelace', { exact: true })).toBeVisible();
            await expect(adaRow.getByText('Owner', { exact: true })).toBeVisible();
            const graceRow = memberRow(gracePage, graceEmail);
            await expect(graceRow.getByText('Grace Hopper', { exact: true })).toBeVisible();
            await expect(graceRow.getByText('Member', { exact: true })).toBeVisible();

            await expect(gracePage.getByRole('button', { name: 'Leave team', exact: true })).toBeVisible();
            for (const name of ['Make owner', 'Make member', 'Remove']) {
                await expect(gracePage.getByRole('button', { name, exact: true })).toHaveCount(0);
            }
            await expectFitsEachScreen(gracePage);
        });

        await test.step('US1.4 the members page of another account shows 404', async () => {
            await adaPage.goto(`/teams/${otherTeamId}/members`);
            await expect(adaPage.getByText('404', { exact: true })).toBeVisible();
            await expect(adaPage.getByText('Not Found', { exact: true })).toBeVisible();
        });
    } finally {
        await close();
    }
});

test('US2 an owner changes and removes a member role', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t40_us2');

    try {
        const adaPage = await newPage();
        const { acmeId } = await prepareTeamWithOwner(adaPage, request, db);
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');

        await adaPage.goto(`/teams/${acmeId}/members`);
        await expect(adaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

        await test.step('US2.1 the owner makes a member an owner', async () => {
            const graceRow = memberRow(adaPage, graceEmail);
            await graceRow.getByRole('button', { name: 'Make owner', exact: true }).click();

            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(adaPage, "The member's role has been changed.");
            await expect(graceRow.getByText('Owner', { exact: true })).toBeVisible();
            await expect(graceRow.getByRole('button', { name: 'Make member', exact: true })).toBeVisible();
            expect(memberRole(db, acmeId, grace.userId)).toBe('owner');
        });

        await test.step('US2.2 the owner makes an owner a member', async () => {
            const graceRow = memberRow(adaPage, graceEmail);
            await graceRow.getByRole('button', { name: 'Make member', exact: true }).click();

            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(adaPage, "The member's role has been changed.");
            await expect(graceRow.getByText('Member', { exact: true })).toBeVisible();
            await expect(graceRow.getByRole('button', { name: 'Make owner', exact: true })).toBeVisible();
            expect(memberRole(db, acmeId, grace.userId)).toBe('member');
        });
    } finally {
        await close();
    }
});

test('US3 an owner removes a member and the member loses access', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t40_us3');

    try {
        const adaPage = await newPage();
        const { acmeId } = await prepareTeamWithOwner(adaPage, request, db);
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');
        setCurrentTeam(db, grace.userId, acmeId);

        await adaPage.goto(`/teams/${acmeId}/members`);
        await expect(adaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

        const gracePage = await newPage();
        await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');

        await test.step('US3.4 a member sees no Remove button on the members page', async () => {
            await gracePage.goto(`/teams/${acmeId}/members`);
            await expect(gracePage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();
            await expect(gracePage.getByRole('button', { name: 'Remove', exact: true })).toHaveCount(0);
        });

        await test.step('US3.1 the owner removes Grace from the members page', async () => {
            const graceRow = memberRow(adaPage, graceEmail);
            await graceRow.getByRole('button', { name: 'Remove', exact: true }).click();

            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(adaPage, 'The member has been removed.');
            await expect(memberRow(adaPage, graceEmail)).toHaveCount(0);
            expect(membershipRows(db, acmeId).map((row) => row.user_id)).not.toContain(grace.userId);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(grace.personalTeamId);
        });

        await test.step('US3.1 Grace loses access and falls back to her personal team', async () => {
            await gracePage.goto(`/teams/${acmeId}/members`);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await gracePage.goto('/dashboard');
            await expect(gracePage).toHaveURL(`/teams/${grace.personalTeamId}/dashboard`);
            await expect(gracePage.getByRole('heading', { name: 'Hello, Grace', exact: true })).toBeVisible();
        });
    } finally {
        await close();
    }
});

test('US4 a member leaves a team', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t40_us4');

    try {
        const adaPage = await newPage();
        const { acmeId } = await prepareTeamWithOwner(adaPage, request, db);
        const beaEmail = newAddress();
        const bea = insertVerifiedUser(db, 'Bea', 'Barker', beaEmail);
        insertMembership(db, acmeId, bea.userId, 'member');
        setCurrentTeam(db, bea.userId, acmeId);

        await test.step('US4.1 Bea leaves from the members page', async () => {
            const beaPage = await newPage();
            await signInExisting(beaPage, beaEmail, PASSWORD, 'Bea');

            const menu = await openTeamMenu(beaPage, 'Acme');
            await (await expectMembersMenuItem(menu, acmeId)).click();
            await expect(beaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

            await beaPage.getByRole('button', { name: 'Leave team', exact: true }).click();

            await expect(beaPage).toHaveURL(`/teams/${bea.personalTeamId}/dashboard`);
            await expect(beaPage.getByRole('heading', { name: 'Hello, Bea', exact: true })).toBeVisible();
            await expectToast(beaPage, 'You left the team.');
            expect(membershipRows(db, acmeId).map((row) => row.user_id)).not.toContain(bea.userId);
            expect(userByEmail(db, beaEmail).current_team_id).toBe(bea.personalTeamId);

            await beaPage.goto(`/teams/${acmeId}/members`);
            await expect(beaPage.getByText('404', { exact: true })).toBeVisible();
            await expect(beaPage.getByText('Not Found', { exact: true })).toBeVisible();
        });
    } finally {
        await close();
    }
});

test('US5 the last owner keeps the team', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t40_us5');

    try {
        const adaPage = await newPage();
        const { adaEmail, acmeId } = await prepareTeamWithOwner(adaPage, request, db);
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');

        await adaPage.goto(`/teams/${acmeId}/members`);
        await expect(adaPage.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

        const adaRow = memberRow(adaPage, adaEmail);

        await test.step('US5.1 the last owner cannot become a member in the browser', async () => {
            await adaRow.getByRole('button', { name: 'Make member', exact: true }).click();

            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(adaPage, 'The last owner cannot become a member.');
            await expect(adaRow.getByText('Owner', { exact: true })).toBeVisible();
            expect(memberRole(db, acmeId, userByEmail(db, adaEmail).id)).toBe('owner');
        });

        await test.step('US5.3 the last owner cannot leave in the browser', async () => {
            await adaPage.getByRole('button', { name: 'Leave team', exact: true }).click();

            await expect(adaPage).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(adaPage, 'The last owner cannot leave the team.');
            await expect(adaRow.getByText('Owner', { exact: true })).toBeVisible();
            expect(memberRole(db, acmeId, userByEmail(db, adaEmail).id)).toBe('owner');
            expect(userByEmail(db, adaEmail).current_team_id).toBe(acmeId);
        });

        await test.step('US5.4 the owner demotes and removes Grace and stays the owner', async () => {
            const graceRow = memberRow(adaPage, graceEmail);
            await graceRow.getByRole('button', { name: 'Make owner', exact: true }).click();
            await expectToast(adaPage, "The member's role has been changed.");
            await expect(graceRow.getByRole('button', { name: 'Make member', exact: true })).toBeVisible();

            await graceRow.getByRole('button', { name: 'Make member', exact: true }).click();
            await expectToast(adaPage, "The member's role has been changed.");
            await expect(graceRow.getByRole('button', { name: 'Make owner', exact: true })).toBeVisible();

            await graceRow.getByRole('button', { name: 'Remove', exact: true }).click();
            await expectToast(adaPage, 'The member has been removed.');
            await expect(memberRow(adaPage, graceEmail)).toHaveCount(0);
            await expect(adaRow.getByText('Owner', { exact: true })).toBeVisible();
            expect(ownerCount(db, acmeId)).toBe(1);
            expect(membershipRows(db, acmeId)).toHaveLength(1);
        });
    } finally {
        await close();
    }
});
