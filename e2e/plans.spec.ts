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
import { emailCountTo, emailTo } from './mailbox';
import { PASSWORD, createAccount, newAddress } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';
const INVITATION_SUBJECT = "You're invited to join a team";
const MEMBER_LIMIT_MESSAGE = 'This team has reached its member limit.';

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

function insertTeam(db: string, name: string): number {
    return insertId(
        db,
        `INSERT INTO teams (name, personal, created_at, updated_at)
         VALUES (${sqlString(name)}, false, now(), now())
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
    const personalTeamId = insertId(
        db,
        `INSERT INTO teams (name, personal, created_at, updated_at)
         VALUES (${sqlString(`${firstName} ${lastName}`)}, true, now(), now())
         RETURNING id`,
    );
    insertMembership(db, personalTeamId, userId, 'owner');
    executeSql(db, `UPDATE users SET current_team_id = ${personalTeamId} WHERE id = ${userId}`);

    return { userId, personalTeamId };
}

function insertMember(db: string, teamId: number, firstName: string, lastName: string, email: string): number {
    const member = insertVerifiedUser(db, firstName, lastName, email);
    insertMembership(db, teamId, member.userId, 'member');

    return member.userId;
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

interface InvitationRow {
    id: number;
    email: string;
}

function invitationRows(db: string, teamId: number, email?: string): InvitationRow[] {
    return queryRows<InvitationRow>(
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

async function submitInvitation(page: Page, email: string, message: string): Promise<void> {
    await expect(page.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();
    await emailField(page).fill(email);
    await page.getByRole('button', { name: 'Send invitation', exact: true }).click();
    await expect(page).toHaveURL(/\/teams\/\d+\/settings$/);
    await expect(notifications(page).getByText(message, { exact: true })).toBeVisible();
}

test('US3 a Free team obeys its member limit for invitations', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_plan_us3');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);

        await test.step('US3.4 a Free team at its member limit refuses a new invitation', async () => {
            const fullId = insertTeam(db, 'Full');
            insertMembership(db, fullId, ada.id, 'owner');
            insertMember(db, fullId, 'Member', 'One', newAddress());
            insertMember(db, fullId, 'Member', 'Two', newAddress());
            expect(membershipRows(db, fullId)).toHaveLength(3);

            const settings = `/teams/${fullId}/settings`;
            await adaPage.goto(settings);
            await expect(adaPage.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();

            const refusedEmail = newAddress();
            await emailField(adaPage).fill(refusedEmail);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();

            await expect(adaPage).toHaveURL(settings);
            await expectFieldError(adaPage, emailField(adaPage), MEMBER_LIMIT_MESSAGE);
            await expect(emailField(adaPage)).toHaveValue(refusedEmail);
            expect(invitationRows(db, fullId)).toHaveLength(0);
            expect(await emailCountTo(request, refusedEmail, INVITATION_SUBJECT)).toBe(0);
        });

        await test.step('US3.5 a pending invitation cannot be accepted after the team becomes full', async () => {
            const betaId = insertTeam(db, 'Beta');
            insertMembership(db, betaId, ada.id, 'owner');
            insertMember(db, betaId, 'Member', 'Three', newAddress());
            expect(membershipRows(db, betaId)).toHaveLength(2);

            const graceEmail = newAddress();
            const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);

            await adaPage.goto(`/teams/${betaId}/settings`);
            await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
            await expect(invitationRow(adaPage, graceEmail)).toBeVisible();
            expect(invitationRows(db, betaId)).toHaveLength(1);

            const html = await emailTo(request, graceEmail, INVITATION_SUBJECT);
            const link = invitationUrlFromEmail(html);
            const invitationPath = pathFromLink(link);

            insertMember(db, betaId, 'Third', 'Member', newAddress());
            expect(membershipRows(db, betaId)).toHaveLength(3);

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(link);
            await expect(gracePage.getByRole('heading', { name: 'Join Beta', exact: true })).toBeVisible();
            await gracePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();

            await expect(gracePage).toHaveURL(invitationPath);
            await expect(gracePage.getByRole('status')).toContainText(MEMBER_LIMIT_MESSAGE);
            await expect(gracePage.getByRole('heading', { name: 'Join Beta', exact: true })).toBeVisible();

            const members = membershipRows(db, betaId);
            expect(members).toHaveLength(3);
            expect(members.map((member) => member.user_id)).not.toContain(grace.userId);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(grace.personalTeamId);
            expect(invitationRows(db, betaId, graceEmail)).toHaveLength(1);
        });
    } finally {
        await close();
    }
});
