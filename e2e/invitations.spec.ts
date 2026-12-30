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
import { emailTo, emailsTo } from './mailbox';
import { PASSWORD, createAccount, expectFitsEachScreen, follow, newAddress } from './support';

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

interface InvitationDbRow {
    id: number;
    email: string;
    role: string;
    token_hash: string;
    created_at: string;
    ttl: number;
    resend_ttl: number;
}

function invitationRows(db: string, teamId: number, email?: string): InvitationDbRow[] {
    return queryRows<InvitationDbRow>(
        db,
        `SELECT id, email, role::text AS role, token_hash, created_at::text AS created_at,
                EXTRACT(EPOCH FROM (expires_at - created_at))::int AS ttl,
                EXTRACT(EPOCH FROM (expires_at - updated_at))::int AS resend_ttl
         FROM invitations
         WHERE team_id = ${teamId}${email === undefined ? '' : ` AND email = ${sqlString(email.toLowerCase())}`}
         ORDER BY id`,
    );
}

function invitationCount(db: string, teamId: number): number {
    return scalarInt(db, `SELECT COUNT(*) FROM invitations WHERE team_id = ${teamId}`);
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

function invitationParts(link: string): { id: string; token: string } {
    const parts = new URL(link).pathname.split('/');
    const id = parts[2] ?? '';
    const token = parts[3] ?? '';
    if (!id || !token) {
        throw new Error(`unexpected invitation link ${link}`);
    }

    return { id, token };
}

async function freshEmail(request: APIRequestContext, address: string, previous: string[]): Promise<string> {
    const all = await emailsTo(request, address, INVITATION_SUBJECT, previous.length + 1);
    const fresh = all.find((html) => !previous.includes(html));
    if (!fresh) {
        throw new Error(`no new invitation email for ${address}`);
    }

    return fresh;
}

const emailField = (page: Page) => page.getByLabel('Email', { exact: true });
const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

function invitationRow(page: Page, email: string): Locator {
    return page.locator('li').filter({ has: page.getByText(email, { exact: true }) });
}

function teamMenuButton(page: Page, currentTeam: string): Locator {
    return page.getByRole('button', { name: `Team menu ${currentTeam}`, exact: true });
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

async function submitInvitation(page: Page, email: string, message: string): Promise<void> {
    await expect(page.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();
    await emailField(page).fill(email);
    await page.getByRole('button', { name: 'Send invitation', exact: true }).click();
    await expect(page).toHaveURL(/\/teams\/\d+\/settings$/);
    await expect(notifications(page).getByText(message, { exact: true })).toBeVisible();
}

test('US1 an owner invites, resends and cancels invitations', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t39_us1');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const applicationName = (await adaPage.title()).split(' · ')[1]!;
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');

        const settingsUrl = `/teams/${acmeId}/settings`;
        const graceEmail = newAddress();
        insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        const unknownEmail = newAddress();
        let firstLink = '';
        let graceOldLink = '';
        let graceFirstHtml = '';

        await test.step('US1.1 the owner opens the invitation section and invites a new address', async () => {
            await adaPage.goto(settingsUrl);
            await expect(adaPage.getByRole('heading', { name: 'Invitations', exact: true })).toBeVisible();
            await expect(emailField(adaPage)).toBeVisible();
            await expect(adaPage.getByRole('button', { name: 'Send invitation', exact: true })).toBeVisible();
            await expect(adaPage.getByRole('button', { name: 'Resend', exact: true })).toHaveCount(0);
            await expect(adaPage.getByRole('button', { name: 'Cancel', exact: true })).toHaveCount(0);

            await emailField(adaPage).fill(unknownEmail);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expect(
                notifications(adaPage).getByText('The invitation has been sent.', { exact: true }),
            ).toBeVisible();

            const row = invitationRow(adaPage, unknownEmail);
            await expect(row).toBeVisible();
            await expect(row.getByRole('button', { name: 'Resend', exact: true })).toBeVisible();
            await expect(row.getByRole('button', { name: 'Cancel', exact: true })).toBeVisible();

            const html = await emailTo(request, unknownEmail, INVITATION_SUBJECT);
            firstLink = invitationUrlFromEmail(html);
            const { token } = invitationParts(firstLink);
            expect(token).toHaveLength(64);
            expect(html).toContain('Join Acme');
            expect(html).toContain('You have been invited to join Acme.');
            expect(html).toContain('Accept invitation');
            expect(html).toContain('7 days');

            const rows = invitationRows(db, acmeId);
            expect(rows).toHaveLength(1);
            expect(rows[0]).toMatchObject({ email: unknownEmail.toLowerCase(), role: 'member', ttl: 604800 });
            expect(rows[0]!.token_hash).not.toBe(token);
            expect(rows[0]!.token_hash).not.toContain(token);
        });

        await test.step('US1.2 an existing account looks the same to the owner', async () => {
            await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
            const row = invitationRow(adaPage, graceEmail);
            await expect(row).toBeVisible();
            await expect(row.getByRole('button', { name: 'Resend', exact: true })).toBeVisible();
            await expect(row.getByRole('button', { name: 'Cancel', exact: true })).toBeVisible();
            await expect(adaPage.getByText('Grace Hopper', { exact: true })).toHaveCount(0);
            expect(invitationRows(db, acmeId, graceEmail)).toHaveLength(1);
            expect(invitationCount(db, acmeId)).toBe(2);

            await expectFitsEachScreen(adaPage);

            graceFirstHtml = await emailTo(request, graceEmail, INVITATION_SUBJECT);
            graceOldLink = invitationUrlFromEmail(graceFirstHtml);
        });

        await test.step('US1.3 resending keeps the row, changes the token and invalidates the old link', async () => {
            const before = invitationRows(db, acmeId, graceEmail)[0]!;
            const row = invitationRow(adaPage, graceEmail);
            await row.getByRole('button', { name: 'Resend', exact: true }).click();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expect(
                notifications(adaPage).getByText('The invitation has been sent again.', { exact: true }),
            ).toBeVisible();

            const after = invitationRows(db, acmeId, graceEmail)[0]!;
            expect(after.id).toBe(before.id);
            expect(after.token_hash).not.toBe(before.token_hash);
            expect(after.created_at).toBe(before.created_at);
            expect(after.ttl).toBeGreaterThanOrEqual(before.ttl);
            expect(after.resend_ttl).toBe(604800);

            const newHtml = await freshEmail(request, graceEmail, [graceFirstHtml]);
            const newLink = invitationUrlFromEmail(newHtml);
            expect(newLink).not.toBe(graceOldLink);

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(graceOldLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await gracePage.goto(newLink);
            await expect(gracePage).toHaveTitle(`Join Acme · ${applicationName}`);
            await expect(gracePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
        });

        await test.step('US1.5 cancelling removes the row and invalidates the link', async () => {
            const cancelEmail = newAddress();
            await submitInvitation(adaPage, cancelEmail, 'The invitation has been sent.');
            const cancelHtml = await emailTo(request, cancelEmail, INVITATION_SUBJECT);
            const cancelLink = invitationUrlFromEmail(cancelHtml);
            const row = invitationRow(adaPage, cancelEmail);

            await row.getByRole('button', { name: 'Cancel', exact: true }).click();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expect(
                notifications(adaPage).getByText('The invitation has been cancelled.', { exact: true }),
            ).toBeVisible();
            await expect(invitationRow(adaPage, cancelEmail)).toHaveCount(0);
            expect(invitationRows(db, acmeId, cancelEmail)).toHaveLength(0);

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(cancelLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await submitInvitation(adaPage, cancelEmail, 'The invitation has been sent.');
            await expect(invitationRow(adaPage, cancelEmail)).toBeVisible();
            expect(invitationRows(db, acmeId, cancelEmail)).toHaveLength(1);

            await gracePage.goto(cancelLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();
        });

        await test.step('US1.6 a malformed email address shows the field error', async () => {
            const before = invitationCount(db, acmeId);
            const malformed = 'a..b@example.com';
            await emailField(adaPage).fill(malformed);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();

            await expect(adaPage).toHaveURL(settingsUrl);
            await expectFieldError(adaPage, emailField(adaPage), 'The email field must be a valid email address.');
            await expect(emailField(adaPage)).toHaveValue(malformed);
            expect(invitationCount(db, acmeId)).toBe(before);
        });

        await test.step("US1.7 the owner's own address is refused as a current member", async () => {
            const before = invitationCount(db, acmeId);
            await emailField(adaPage).fill(adaEmail);
            await adaPage.getByRole('button', { name: 'Send invitation', exact: true }).click();

            await expect(adaPage).toHaveURL(settingsUrl);
            await expectFieldError(adaPage, emailField(adaPage), 'This person is already a member of this team.');
            expect(invitationCount(db, acmeId)).toBe(before);
        });

        expect(firstLink).not.toBe('');
    } finally {
        await close();
    }
});

test('US2 a new person signs up, verifies and accepts an invitation', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t39_us2');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const applicationName = (await adaPage.title()).split(' · ')[1]!;
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        const graceEmail = newAddress();
        const beaEmail = newAddress();
        const bea = insertVerifiedUser(db, 'Bea', 'Barker', beaEmail);

        await adaPage.goto(`/teams/${acmeId}/settings`);
        await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
        const invitationHtml = await emailTo(request, graceEmail, INVITATION_SUBJECT);
        const invitationLink = invitationUrlFromEmail(invitationHtml);
        const invitationPath = pathFromLink(invitationLink);

        const gracePage = await newPage();

        await test.step('US2.1 the guest opens the link, signs up and is sent to verify the email', async () => {
            await gracePage.goto(invitationLink);
            await expect(gracePage).toHaveURL('/login');
            await gracePage.getByRole('link', { name: 'Sign up', exact: true }).click();
            await expect(gracePage).toHaveURL('/register');
            await expect(gracePage.getByRole('heading', { name: 'Create an account', exact: true })).toBeVisible();

            await gracePage.getByLabel('First name').fill('Grace');
            await gracePage.getByLabel('Last name').fill('Hopper');
            await emailField(gracePage).fill(graceEmail);
            await gracePage.getByLabel('Password', { exact: true }).fill(PASSWORD);
            await gracePage.getByLabel('Confirm password').fill(PASSWORD);
            await gracePage.getByRole('button', { name: 'Create account', exact: true }).click();

            await expect(gracePage).toHaveURL('/verify-email');
            await expect(gracePage.getByRole('heading', { name: 'Check your inbox', exact: true })).toBeVisible();
        });

        await test.step('US2.1 and US2.5 verifying returns to the invitation page', async () => {
            const verifyHtml = await emailTo(request, graceEmail, 'Verify your email address');
            await follow(gracePage, verifyHtml, 'Verify email address');

            await expect(gracePage).toHaveURL(invitationPath);
            await expect(gracePage).toHaveTitle(`Join Acme · ${applicationName}`);
            await expect(gracePage.getByRole('status')).toContainText('Your email is verified.');
            await expect(gracePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
            await expect(gracePage.getByText('You have been invited to join Acme.', { exact: true })).toBeVisible();
            await expect(gracePage.getByRole('button', { name: 'Accept invitation', exact: true })).toBeVisible();
            await expect(gracePage.getByRole('button', { name: 'Decline', exact: true })).toBeVisible();
            await expectFitsEachScreen(gracePage);
        });

        await test.step('US2.3 a different account sees 403 and does not join', async () => {
            const beaPage = await newPage();
            await signInExisting(beaPage, beaEmail, PASSWORD, 'Bea');
            await beaPage.goto(invitationLink);
            await expect(beaPage.getByText('403', { exact: true })).toBeVisible();
            await expect(beaPage.getByText('Forbidden', { exact: true })).toBeVisible();
            expect(membershipRows(db, acmeId)).toEqual([{ user_id: ada.id, role: 'owner' }]);
            expect(bea.userId).toBeGreaterThan(0);
        });

        await test.step('US2.1 accepting joins the team once', async () => {
            const grace = userByEmail(db, graceEmail);
            await gracePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();
            await expect(gracePage).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(gracePage.getByRole('heading', { name: 'Hello, Grace', exact: true })).toBeVisible();
            await expect(notifications(gracePage).getByText('You joined Acme.', { exact: true })).toBeVisible();
            await expect(teamMenuButton(gracePage, 'Acme')).toBeVisible();

            expect(membershipRows(db, acmeId)).toEqual([
                { user_id: ada.id, role: 'owner' },
                { user_id: grace.id, role: 'member' },
            ]);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(acmeId);
            expect(invitationRows(db, acmeId)).toHaveLength(0);

            await gracePage.goto(invitationLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await adaPage.goto(`/teams/${acmeId}/settings`);
            await expect(invitationRow(adaPage, graceEmail)).toHaveCount(0);
        });
    } finally {
        await close();
    }
});

test('US3 an existing user accepts and declines an invitation', async ({ browser, request }) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t39_us3');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        const beaEmail = newAddress();
        const bea = insertVerifiedUser(db, 'Bea', 'Barker', beaEmail);

        await adaPage.goto(`/teams/${acmeId}/settings`);
        await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
        const firstHtml = await emailTo(request, graceEmail, INVITATION_SUBJECT);
        const firstLink = invitationUrlFromEmail(firstHtml);
        const firstPath = pathFromLink(firstLink);

        await test.step('US3.3 a different signed-in user gets 403', async () => {
            const beaPage = await newPage();
            await signInExisting(beaPage, beaEmail, PASSWORD, 'Bea');
            await beaPage.goto(firstLink);
            await expect(beaPage.getByText('403', { exact: true })).toBeVisible();
            await expect(beaPage.getByText('Forbidden', { exact: true })).toBeVisible();
            expect(membershipRows(db, acmeId)).toEqual([{ user_id: ada.id, role: 'owner' }]);
            expect(bea.userId).toBeGreaterThan(0);
        });

        const gracePage = await newPage();

        await test.step('US3.2 Grace signs in from the link and declines', async () => {
            await gracePage.goto(firstLink);
            await expect(gracePage).toHaveURL('/login');
            await emailField(gracePage).fill(graceEmail);
            await gracePage.getByLabel('Password', { exact: true }).fill(PASSWORD);
            await gracePage.getByRole('button', { name: 'Log in', exact: true }).click();

            await expect(gracePage).toHaveURL(firstPath);
            await expect(gracePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
            await expect(gracePage.getByRole('button', { name: 'Decline', exact: true })).toBeVisible();
            await gracePage.getByRole('button', { name: 'Decline', exact: true }).click();

            await expect(gracePage).toHaveURL(`/teams/${grace.personalTeamId}/dashboard`);
            await expect(gracePage.getByRole('heading', { name: 'Hello, Grace', exact: true })).toBeVisible();
            await expect(
                notifications(gracePage).getByText('You declined the invitation.', { exact: true }),
            ).toBeVisible();
            expect(membershipRows(db, acmeId)).toEqual([{ user_id: ada.id, role: 'owner' }]);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(grace.personalTeamId);
            expect(invitationRows(db, acmeId)).toHaveLength(0);

            await gracePage.goto(firstLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await adaPage.goto(`/teams/${acmeId}/settings`);
            await expect(invitationRow(adaPage, graceEmail)).toHaveCount(0);
        });

        await test.step('US3.1 Grace is invited again and accepts', async () => {
            await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
            const secondHtml = await freshEmail(request, graceEmail, [firstHtml]);
            const secondLink = invitationUrlFromEmail(secondHtml);
            const secondPath = pathFromLink(secondLink);

            await gracePage.goto(secondLink);
            await expect(gracePage).toHaveURL(secondPath);
            await expect(gracePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
            await expect(gracePage.getByRole('button', { name: 'Accept invitation', exact: true })).toBeVisible();
            await gracePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();

            await expect(gracePage).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(gracePage.getByRole('heading', { name: 'Hello, Grace', exact: true })).toBeVisible();
            await expect(notifications(gracePage).getByText('You joined Acme.', { exact: true })).toBeVisible();
            await expect(teamMenuButton(gracePage, 'Acme')).toBeVisible();

            expect(membershipRows(db, acmeId)).toEqual([
                { user_id: ada.id, role: 'owner' },
                { user_id: grace.userId, role: 'member' },
            ]);
            expect(userByEmail(db, graceEmail).current_team_id).toBe(acmeId);
            expect(invitationRows(db, acmeId)).toHaveLength(0);

            await gracePage.goto(secondLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();

            await adaPage.goto(`/teams/${acmeId}/settings`);
            await expect(invitationRow(adaPage, graceEmail)).toHaveCount(0);
        });
    } finally {
        await close();
    }
});

test('US4 a link works once and fails after expiry, cancel, resend or a changed token', async ({
    browser,
    request,
}) => {
    test.slow();
    const { db, newPage, close } = await openIsolatedApp(browser, 'e2e_t39_us4');

    try {
        const adaPage = await newPage();
        const adaEmail = await createAccount(adaPage, request);
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        const settingsUrl = `/teams/${acmeId}/settings`;
        await adaPage.goto(settingsUrl);

        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        const expiredEmail = newAddress();
        const eve = insertVerifiedUser(db, 'Eve', 'Adams', expiredEmail);

        await test.step('US4.4, US4.1 and US4.3 a changed token fails and a valid link accepts once', async () => {
            await submitInvitation(adaPage, graceEmail, 'The invitation has been sent.');
            const html = await emailTo(request, graceEmail, INVITATION_SUBJECT);
            const link = invitationUrlFromEmail(html);
            const { id, token } = invitationParts(link);
            const changedToken = `${token.slice(0, -1)}${token.endsWith('a') ? 'b' : 'a'}`;
            const changedLink = `/invitations/${id}/${changedToken}`;

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');

            await gracePage.goto(changedLink);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();
            expect(membershipRows(db, acmeId)).toEqual([{ user_id: ada.id, role: 'owner' }]);

            await gracePage.goto(link);
            await expect(gracePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
            await gracePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();
            await expect(gracePage).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(notifications(gracePage).getByText('You joined Acme.', { exact: true })).toBeVisible();

            expect(membershipRows(db, acmeId)).toEqual([
                { user_id: ada.id, role: 'owner' },
                { user_id: grace.userId, role: 'member' },
            ]);
            expect(invitationRows(db, acmeId)).toHaveLength(0);

            await gracePage.goto(link);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();
            expect(membershipRows(db, acmeId)).toHaveLength(2);
        });

        await test.step('US4.3 and US1.5 a cancelled link fails', async () => {
            const cancelEmail = newAddress();
            await submitInvitation(adaPage, cancelEmail, 'The invitation has been sent.');
            const html = await emailTo(request, cancelEmail, INVITATION_SUBJECT);
            const link = invitationUrlFromEmail(html);

            await invitationRow(adaPage, cancelEmail).getByRole('button', { name: 'Cancel', exact: true }).click();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expect(
                notifications(adaPage).getByText('The invitation has been cancelled.', { exact: true }),
            ).toBeVisible();
            await expect(invitationRow(adaPage, cancelEmail)).toHaveCount(0);

            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(link);
            await expect(gracePage.getByText('404', { exact: true })).toBeVisible();
            await expect(gracePage.getByText('Not Found', { exact: true })).toBeVisible();
        });

        await test.step('US4.2 an expired link fails, the row stays, and a resend works', async () => {
            await adaPage.goto(settingsUrl);
            await submitInvitation(adaPage, expiredEmail, 'The invitation has been sent.');
            const firstHtml = await emailTo(request, expiredEmail, INVITATION_SUBJECT);
            const firstLink = invitationUrlFromEmail(firstHtml);
            const row = invitationRow(adaPage, expiredEmail);
            await expect(row).toBeVisible();

            executeSql(
                db,
                `UPDATE invitations
                 SET expires_at = now() - interval '1 minute'
                 WHERE team_id = ${acmeId} AND email = ${sqlString(expiredEmail.toLowerCase())}`,
            );

            const evePage = await newPage();
            await signInExisting(evePage, expiredEmail, PASSWORD, 'Eve');
            await evePage.goto(firstLink);
            await expect(evePage.getByText('404', { exact: true })).toBeVisible();
            await expect(evePage.getByText('Not Found', { exact: true })).toBeVisible();

            await adaPage.goto(settingsUrl);
            await expect(invitationRow(adaPage, expiredEmail)).toBeVisible();
            await invitationRow(adaPage, expiredEmail).getByRole('button', { name: 'Resend', exact: true }).click();
            await expect(adaPage).toHaveURL(settingsUrl);
            await expect(
                notifications(adaPage).getByText('The invitation has been sent again.', { exact: true }),
            ).toBeVisible();

            const newHtml = await freshEmail(request, expiredEmail, [firstHtml]);
            const newLink = invitationUrlFromEmail(newHtml);

            await evePage.goto(firstLink);
            await expect(evePage.getByText('404', { exact: true })).toBeVisible();
            await expect(evePage.getByText('Not Found', { exact: true })).toBeVisible();

            await evePage.goto(newLink);
            await expect(evePage.getByRole('heading', { name: 'Join Acme', exact: true })).toBeVisible();
            await evePage.getByRole('button', { name: 'Accept invitation', exact: true }).click();
            await expect(evePage).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(notifications(evePage).getByText('You joined Acme.', { exact: true })).toBeVisible();

            expect(membershipRows(db, acmeId)).toEqual([
                { user_id: ada.id, role: 'owner' },
                { user_id: grace.userId, role: 'member' },
                { user_id: eve.userId, role: 'member' },
            ]);
            expect(invitationRows(db, acmeId)).toHaveLength(0);

            await evePage.goto(newLink);
            await expect(evePage.getByText('404', { exact: true })).toBeVisible();
            await expect(evePage.getByText('Not Found', { exact: true })).toBeVisible();
            expect(membershipRows(db, acmeId)).toHaveLength(3);
        });
    } finally {
        await close();
    }
});
