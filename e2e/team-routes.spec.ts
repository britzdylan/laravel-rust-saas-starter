import { expect, test, type BrowserContext, type Page } from '@playwright/test';

import { runAppCommand, startAppServer, type RunningApp } from './app';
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
import { PASSWORD, createAccount, expectDashboard, mainNavigation, newAddress, signOut } from './support';

// The bcrypt hash of `PASSWORD`, reused from the fixture tests.
const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';

interface UserRow {
    id: number;
    current_team_id: number | null;
}

interface TeamRow {
    id: number;
    name: string;
    personal: boolean;
    role: string;
}

function userByEmail(db: string, email: string): UserRow {
    const rows = queryRows<UserRow>(db, `SELECT id, current_team_id FROM users WHERE email = ${sqlString(email)}`);
    if (rows.length !== 1) {
        throw new Error(`expected one user for ${email}, found ${rows.length}`);
    }

    return rows[0]!;
}

function teamsFor(db: string, userId: number): TeamRow[] {
    return queryRows<TeamRow>(
        db,
        `SELECT t.id, t.name, t.personal, tu.role
         FROM teams t
         JOIN team_user tu ON tu.team_id = t.id
         WHERE tu.user_id = ${userId}
         ORDER BY t.id`,
    );
}

function insertId(db: string, sql: string): number {
    // `psql -At -c "INSERT ... RETURNING id"` prints `<id>\nINSERT 0 1`.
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

function insertVerifiedUser(db: string, firstName: string, lastName: string, email: string): number {
    const userId = insertId(
        db,
        `INSERT INTO users (first_name, last_name, email, email_verified_at, password, created_at, updated_at)
         VALUES (${sqlString(firstName)}, ${sqlString(lastName)}, ${sqlString(email)}, now(), ${sqlString(PASSWORD_HASH)}, now(), now())
         RETURNING id`,
    );
    const personalTeamId = insertTeam(db, `${firstName} ${lastName}`, true);
    insertMembership(db, personalTeamId, userId, 'owner');
    executeSql(db, `UPDATE users SET current_team_id = ${personalTeamId} WHERE id = ${userId}`);

    return userId;
}

async function signIn(page: Page, email: string, password: string): Promise<void> {
    await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
}

test('US1 team routes, redirects and shared team props', async ({ browser, request }) => {
    test.slow();
    const dbName = uniqueDatabaseName('e2e_t37');
    const db = databaseUrlFor(dbName);
    let context: BrowserContext | null = null;
    let app: RunningApp | null = null;
    let databaseCreated = false;

    try {
        createDatabase(dbName);
        databaseCreated = true;

        const migrated = runAppCommand(db, ['migrate', '--force']);
        expect(migrated.status, migrated.stderr).toBe(0);

        // `sync` sends the verification email to Mailpit without a separate queue worker for this DB.
        app = await startAppServer(db, { QUEUE_CONNECTION: 'sync' });
        context = await browser.newContext({ baseURL: app.baseUrl });
        const page = await context.newPage();

        const adaEmail = await createAccount(page, request);
        const ada = userByEmail(db, adaEmail);
        const adaTeams = teamsFor(db, ada.id);
        const personalTeam = adaTeams[0]!;
        const acmeId = insertTeam(db, 'Acme');
        const otherTeamId = insertTeam(db, 'Other');
        const graceEmail = newAddress();
        const graceId = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);

        insertMembership(db, acmeId, ada.id, 'member');
        insertMembership(db, acmeId, graceId, 'member');

        const otherOwnerId = insertVerifiedUser(db, 'Other', 'Owner', newAddress());
        insertMembership(db, otherTeamId, otherOwnerId, 'owner');

        await test.step('US1.1 and US2.1 owner opens the personal team dashboard', async () => {
            expect(adaTeams).toHaveLength(1);
            expect(personalTeam).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });
            expect(ada.current_team_id).toBe(personalTeam.id);

            await expect(page).toHaveURL(`/teams/${personalTeam.id}/dashboard`);
            await expectDashboard(page);
        });

        await test.step('US1.2 member opens a team dashboard', async () => {
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expectDashboard(page);
        });

        await test.step('US3.1 profile page links Dashboard to the current team', async () => {
            await page.goto('/settings/profile');
            await expect(page.getByRole('heading', { name: 'Profile', exact: true })).toBeVisible();
            await expect(mainNavigation(page).getByRole('link', { name: 'Dashboard', exact: true })).toHaveAttribute(
                'href',
                `/teams/${personalTeam.id}/dashboard`,
            );
        });

        await test.step('US1.3 /dashboard redirects to the current team and Dashboard link matches', async () => {
            await signOut(page);
            await page.goto('/login');
            await signIn(page, adaEmail, PASSWORD);
            await expectDashboard(page);

            await page.goto('/dashboard');
            await expect(page).toHaveURL(`/teams/${personalTeam.id}/dashboard`);
            await expectDashboard(page);

            await mainNavigation(page).getByRole('link', { name: 'Dashboard', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${personalTeam.id}/dashboard`);
        });

        await test.step('US1.5 guest sent to /login from a team URL returns there after sign-in', async () => {
            await signOut(page);
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page).toHaveURL('/login');

            await signIn(page, graceEmail, PASSWORD);
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();
        });

        await test.step('US1.6 non-member gets 404 on a team dashboard', async () => {
            await page.goto(`/teams/${otherTeamId}/dashboard`);
            await expect(page.getByText('404', { exact: true })).toBeVisible();
            await expect(page.getByText('Not Found', { exact: true })).toBeVisible();
        });
    } finally {
        if (context) {
            await context.close();
        }
        if (app) {
            await app.stop();
        }
        if (databaseCreated) {
            try {
                dropDatabase(dbName);
            } catch {
                // Keep the original failure if cleanup also fails.
            }
        }
    }
});
