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
import { emailTo } from './mailbox';
import { PASSWORD, createAccount, newAddress } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';
const INVITATION_SUBJECT = "You're invited to join a team";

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

function invitationRows(db: string, teamId: number, email?: string): { id: number; email: string }[] {
    return queryRows<{ id: number; email: string }>(
        db,
        `SELECT id, email FROM invitations
         WHERE team_id = ${teamId}${email === undefined ? '' : ` AND email = ${sqlString(email.toLowerCase())}`}
         ORDER BY id`,
    );
}

function membershipRows(db: string, teamId: number): { user_id: number; role: string }[] {
    return queryRows<{ user_id: number; role: string }>(
        db,
        `SELECT user_id, role::text AS role FROM team_user WHERE team_id = ${teamId} ORDER BY user_id`,
    );
}

function invitationUrlFromEmail(html: string): string {
    const match = html.match(/href="(https?:\/\/[^"]*\/invitations\/\d+\/[^"/]+)"/);
    if (!match?.[1]) {
        throw new Error('no invitation link in the email');
    }

    return match[1].replaceAll('&amp;', '&');
}

function pathFromLink(link: string): string {
    const url = new URL(link);

    return `${url.pathname}${url.search}`;
}

const emailField = (page: Page) => page.getByLabel('Email', { exact: true });
const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

function invitationRow(page: Page, email: string): Locator {
    return page.locator('li').filter({ has: page.getByText(email, { exact: true }) });
}

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

async function signInExisting(page: Page, email: string, password: string, firstName: string): Promise<void> {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
    await emailField(page).fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in', exact: true }).click();
    await expect(page).toHaveURL(/\/teams\/\d+\/dashboard$/);
    await expect(page.getByRole('heading', { name: `Hello, ${firstName}` })).toBeVisible();
}

test('US3 invitations obey the Free member limit', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t19_plans');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);

        const fullTeamId = insertTeam(db, 'Acme');
        insertMembership(db, fullTeamId, ada.id, 'owner');
        const fullBea = insertVerifiedUser(db, 'Bea', 'Barker', newAddress());
        insertMembership(db, fullTeamId, fullBea.userId, 'member');
        const fullCy = insertVerifiedUser(db, 'Cy', 'Carter', newAddress());
        insertMembership(db, fullTeamId, fullCy.userId, 'member');
        const fullSettings = `/teams/${fullTeamId}/settings`;

        await test.step('US3.4 a Free team at its member limit shows the field error', async () => {
            const blockedEmail = newAddress();
            await adaPage.goto(fullSettings);
            await expect(adaPage.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();

            await emailField(adaPage).fill(blockedEmail);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();

            await expect(adaPage).toHaveURL(fullSettings);
            await expectFieldError(adaPage, emailField(adaPage), 'This team has reached its member limit.');
            await expect(emailField(adaPage)).toHaveValue(blockedEmail);
            await expect(invitationRow(adaPage, blockedEmail)).toHaveCount(0);
            expect(invitationRows(db, fullTeamId)).toHaveLength(0);
        });

        const roomTeamId = insertTeam(db, 'Beta');
        insertMembership(db, roomTeamId, ada.id, 'owner');
        const roomBea = insertVerifiedUser(db, 'Bea', 'Barker', newAddress());
        insertMembership(db, roomTeamId, roomBea.userId, 'member');
        const roomSettings = `/teams/${roomTeamId}/settings`;
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);

        await test.step('US3.1, US3.5 a person becomes refused after the Free team fills up', async () => {
            await adaPage.goto(roomSettings);
            await expect(adaPage.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();

            await emailField(adaPage).fill(graceEmail);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();

            await expect(adaPage).toHaveURL(roomSettings);
            await expect(
                notifications(adaPage).getByText('The invitation has been sent.', { exact: true }),
            ).toBeVisible();
            await expect(invitationRow(adaPage, graceEmail)).toBeVisible();
            expect(invitationRows(db, roomTeamId)).toHaveLength(1);

            const html = await emailTo(request, graceEmail, INVITATION_SUBJECT);
            const link = invitationUrlFromEmail(html);
            const path = pathFromLink(link);

            const third = insertVerifiedUser(db, 'Third', 'Member', newAddress());
            insertMembership(db, roomTeamId, third.userId, 'member');
            expect(membershipRows(db, roomTeamId)).toHaveLength(3);

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(link);
            await expect(gracePage.getByRole('heading', { name: 'Join Beta', exact: true })).toBeVisible();
            await gracePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();

            await expect(gracePage).toHaveURL(path);
            await expect(gracePage.getByRole('status')).toContainText('This team has reached its member limit.');
            expect(membershipRows(db, roomTeamId)).toHaveLength(3);
            expect(invitationRows(db, roomTeamId)).toHaveLength(1);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(grace.personalTeamId);
        });
    } finally {
        await close();
    }
});
