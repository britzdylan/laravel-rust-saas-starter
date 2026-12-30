import { expect, test, type Browser, type BrowserContext, type Locator, type Page } from '@playwright/test';

import { runAppCommand, startAppServer } from './app';
import {
    createDatabase,
    databaseUrlFor,
    dropDatabase,
    executeSql,
    queryRows,
    scalarText,
    sqlString,
    uniqueDatabaseName,
} from './database';
import { PASSWORD, createAccount, expectDashboard, newAddress } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';
const SUCCESS = 'Your account has been deleted.';
const ONLY_OWNER =
    'You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.';
const ROLE_CHANGED = "The member's role has been changed.";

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

const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

async function expectToast(page: Page, message: string): Promise<void> {
    await expect(notifications(page).getByText(message, { exact: true }).last()).toBeVisible();
}

function memberRow(page: Page, email: string): Locator {
    return page.locator('li').filter({ has: page.getByText(email, { exact: true }) });
}

async function confirmDeletion(page: Page): Promise<void> {
    await page.getByLabel('Current password').fill(PASSWORD);
    await page.getByRole('button', { name: 'Delete account' }).click();

    const dialog = page.getByRole('alertdialog', { name: 'Delete account' });
    await expect(dialog).toBeVisible();
    await dialog.getByRole('button', { name: 'Delete account' }).click();
    await expect(dialog).toBeHidden();
}

test('US1 and US2 account deletion applies the team rules', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t41');

    try {
        const page = await newPage();
        const adaEmail = await createAccount(page, request);
        const ada = userByEmail(db, adaEmail);
        const adaPersonalTeamId = ada.current_team_id!;
        expect(adaPersonalTeamId).toBeGreaterThan(0);

        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        insertMembership(db, acmeId, grace.userId, 'member');
        const betaId = insertTeam(db, 'Beta');
        insertMembership(db, betaId, grace.userId, 'owner');
        insertMembership(db, betaId, ada.id, 'member');
        const soloId = insertTeam(db, 'Solo');
        insertMembership(db, soloId, ada.id, 'owner');
        setCurrentTeam(db, grace.userId, acmeId);

        const teamIds = [adaPersonalTeamId, acmeId, betaId, soloId];
        const snapshot = () => ({
            user: queryRows(
                db,
                `SELECT id, first_name, last_name, email, current_team_id, password FROM users WHERE id = ${ada.id}`,
            ),
            teams: queryRows(db, `SELECT id, name, personal FROM teams WHERE id IN (${teamIds.join(',')}) ORDER BY id`),
            memberships: queryRows(
                db,
                `SELECT team_id, user_id, role::text AS role FROM team_user
                 WHERE team_id IN (${teamIds.join(',')}) ORDER BY team_id, user_id`,
            ),
            graceCurrentTeam: userByEmail(db, graceEmail).current_team_id,
        });
        const before = snapshot();

        await test.step('US1.3 the only owner of a team with other members cannot delete the account', async () => {
            await page.goto('/settings/delete-account');
            await expect(page.getByRole('heading', { name: 'Delete account', exact: true })).toBeVisible();

            await confirmDeletion(page);

            await expect(page).toHaveURL('/settings/delete-account');
            await expectToast(page, ONLY_OWNER);
            expect(snapshot()).toEqual(before);

            await page.goto('/dashboard');
            await expectDashboard(page);
        });

        await test.step('US1.1 adding another owner unblocks the account delete', async () => {
            await page.goto(`/teams/${acmeId}/members`);
            await expect(page.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();

            const graceRow = memberRow(page, graceEmail);
            await expect(graceRow).toBeVisible();
            await graceRow.getByRole('button', { name: 'Make owner', exact: true }).click();

            await expect(page).toHaveURL(`/teams/${acmeId}/members`);
            await expectToast(page, ROLE_CHANGED);
            await expect(graceRow.getByText('Owner', { exact: true })).toBeVisible();
            expect(memberRole(db, acmeId, grace.userId)).toBe('owner');

            await page.goto('/settings/delete-account');
            await expect(page.getByRole('heading', { name: 'Delete account', exact: true })).toBeVisible();

            await confirmDeletion(page);

            await expect(page).toHaveURL('/login');
            await expect(page.getByRole('status').filter({ hasText: SUCCESS })).toHaveCount(1);

            expect(queryRows(db, `SELECT id FROM users WHERE id = ${ada.id}`)).toEqual([]);
            expect(queryRows(db, `SELECT id FROM teams WHERE id = ${adaPersonalTeamId}`)).toEqual([]);
            expect(queryRows(db, `SELECT id FROM teams WHERE id = ${acmeId}`)).toHaveLength(1);
            expect(membershipRows(db, acmeId)).toEqual([{ user_id: grace.userId, role: 'owner' }]);
            expect(queryRows(db, `SELECT team_id FROM team_user WHERE user_id = ${ada.id}`)).toEqual([]);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(acmeId);
        });

        await test.step('US2 the personal and sole-member teams are deleted and the other teams stay', async () => {
            expect(queryRows(db, `SELECT id FROM teams WHERE id = ${soloId}`)).toEqual([]);
            expect(queryRows(db, `SELECT id FROM teams WHERE id = ${acmeId}`)).toHaveLength(1);
            expect(queryRows(db, `SELECT id FROM teams WHERE id = ${betaId}`)).toHaveLength(1);
            expect(queryRows(db, `SELECT team_id FROM team_user WHERE user_id = ${ada.id}`)).toEqual([]);
            expect(memberRole(db, betaId, grace.userId)).toBe('owner');
            expect(memberRole(db, betaId, ada.id)).toBeNull();
            expect(userByEmail(db, graceEmail).current_team_id).toBe(acmeId);
        });
    } finally {
        await close();
    }
});
