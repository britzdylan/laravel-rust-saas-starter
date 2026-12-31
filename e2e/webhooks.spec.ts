import { createHmac, timingSafeEqual } from 'node:crypto';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';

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
import { PASSWORD, createAccount, expectFitsEachScreen, newAddress } from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';
const DISABLED_SUBJECT = 'A webhook endpoint was turned off';

interface ReceivedRequest {
    method: string;
    url: string;
    headers: IncomingMessage['headers'];
    body: Buffer;
}

interface Receiver {
    url: string;
    requests: ReceivedRequest[];
    setStatus: (status: number) => void;
    close: () => Promise<void>;
}

async function startReceiver(): Promise<Receiver> {
    let status = 200;
    const requests: ReceivedRequest[] = [];
    const server = createServer((req: IncomingMessage, res: ServerResponse) => {
        const chunks: Buffer[] = [];
        req.on('data', (chunk: Buffer) => chunks.push(chunk));
        req.on('end', () => {
            const body = Buffer.concat(chunks);
            requests.push({
                method: req.method ?? '',
                url: req.url ?? '',
                headers: req.headers,
                body,
            });
            res.writeHead(status, { 'content-type': 'application/json' });
            res.end('{}');
        });
    });

    await new Promise<void>((resolve, reject) => {
        server.once('error', reject);
        server.listen(0, '127.0.0.1', () => resolve());
    });
    const address = server.address();
    if (!address || typeof address === 'string') {
        throw new Error('the receiver did not get a port');
    }

    return {
        url: `http://127.0.0.1:${address.port}/hook`,
        requests,
        setStatus: (next: number) => {
            status = next;
        },
        close: async () => {
            server.closeAllConnections?.();
            await new Promise<void>((resolve, reject) => {
                server.close((error) => (error ? reject(error) : resolve()));
            });
        },
    };
}

function headerText(request: ReceivedRequest, name: string): string {
    const value = request.headers[name];

    return Array.isArray(value) ? value.join(', ') : (value ?? '');
}

function expectedSignature(secret: string, timestamp: string, body: Buffer): string {
    const signature = createHmac('sha256', Buffer.from(secret, 'utf8'))
        .update(Buffer.concat([Buffer.from(`${timestamp}.`, 'utf8'), body]))
        .digest('hex');

    return `sha256=${signature}`;
}

/** The documented verification steps, with a constant-time compare. */
function verifySignature(secret: string, timestamp: string, body: Buffer, signature: string): boolean {
    if (!/^\d+$/.test(timestamp)) {
        return false;
    }
    const now = Math.floor(Date.now() / 1000);
    if (Math.abs(now - Number(timestamp)) > 300) {
        return false;
    }
    const expected = Buffer.from(expectedSignature(secret, timestamp, body), 'utf8');
    const actual = Buffer.from(signature, 'utf8');

    return expected.length === actual.length && timingSafeEqual(expected, actual);
}

interface EndpointRow {
    id: number;
    team_id: number;
    url: string;
    events: string[];
    secret: string;
    enabled: boolean;
    failure_count: number;
}

interface DeliveryRow {
    id: number;
    endpoint_id: number;
    event: string;
    payload: { id: number; event: string; created_at: string; data: Record<string, number> };
    status: string;
    attempts: number;
    response_status: number | null;
    error: string | null;
    last_attempt_at: string | null;
}

interface IsolatedApp {
    db: string;
    baseUrl: string;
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
        const app = await startAppServer(db, {
            QUEUE_CONNECTION: 'sync',
            SAFE_HTTP_ALLOW_PRIVATE: 'true',
        });
        const contexts: BrowserContext[] = [];

        return {
            db,
            baseUrl: app.baseUrl,
            newPage: async () => {
                const context = await browser.newContext({ baseURL: app.baseUrl });
                contexts.push(context);
                return context.newPage();
            },
            close: async () => {
                for (const context of contexts) {
                    await context.close().catch(() => undefined);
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

function endpointRows(db: string, teamId: number): EndpointRow[] {
    return queryRows<EndpointRow>(
        db,
        `SELECT id, team_id, url, events, secret, enabled, failure_count
         FROM webhook_endpoints WHERE team_id = ${teamId} ORDER BY id`,
    );
}

function endpointByUrl(db: string, teamId: number, url: string): EndpointRow {
    const rows = queryRows<EndpointRow>(
        db,
        `SELECT id, team_id, url, events, secret, enabled, failure_count
         FROM webhook_endpoints WHERE team_id = ${teamId} AND url = ${sqlString(url)}`,
    );
    if (rows.length !== 1) {
        throw new Error(`expected one endpoint for ${url}, found ${rows.length}`);
    }

    return rows[0]!;
}

function deliveryRows(db: string, endpointId: number): DeliveryRow[] {
    return queryRows<DeliveryRow>(
        db,
        `SELECT id, endpoint_id, event, payload, status, attempts, response_status, error, last_attempt_at
         FROM webhook_deliveries WHERE endpoint_id = ${endpointId} ORDER BY id`,
    );
}

const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

function endpointRow(page: Page, url: string): Locator {
    return page.locator('li').filter({ has: page.getByText(url, { exact: true }) });
}

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

async function tabTo(page: Page, target: Locator): Promise<void> {
    for (let presses = 0; presses < 20; presses += 1) {
        await page.keyboard.press('Tab');

        if (await target.evaluate((element) => element === document.activeElement)) {
            return;
        }
    }

    await expect(target).toBeFocused();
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

async function addEndpoint(
    page: Page,
    listUrl: string,
    url: string,
    options: { enabled: boolean; events?: string[] },
): Promise<void> {
    await page.getByLabel('URL', { exact: true }).fill(url);
    const events = page.getByRole('group', { name: 'Events', exact: true });
    const event = events.getByRole('checkbox', { name: 'member.removed', exact: true });
    if (options.events?.includes('member.removed') ?? true) {
        if (!(await event.isChecked())) {
            await event.check();
        }
    } else if (await event.isChecked()) {
        await event.uncheck();
    }
    const enabled = page.getByRole('checkbox', { name: 'Enabled', exact: true });
    if (options.enabled) {
        if (!(await enabled.isChecked())) {
            await enabled.check();
        }
    } else if (await enabled.isChecked()) {
        await enabled.uncheck();
    }
    await page.getByRole('button', { name: 'Add webhook', exact: true }).click();
    await expect(page).toHaveURL(listUrl);
    await expect(
        notifications(page).getByText('The webhook endpoint has been created.', { exact: true }),
    ).toBeVisible();
}

async function sendTest(
    page: Page,
    listUrl: string,
    url: string,
    db: string,
    endpointId: number,
): Promise<DeliveryRow> {
    const before = deliveryRows(db, endpointId).length;
    const response = page.waitForResponse(
        (res) => res.url().endsWith(`/webhooks/${endpointId}/test`) && res.request().method() === 'POST',
    );
    await endpointRow(page, url).getByRole('button', { name: 'Send test', exact: true }).click();
    await response;
    await expect(page).toHaveURL(listUrl);
    await expect(notifications(page).getByText('A test webhook has been queued.', { exact: true })).toBeVisible();
    await expect.poll(() => deliveryRows(db, endpointId).length).toBe(before + 1);
    await expect.poll(() => deliveryRows(db, endpointId).at(-1)?.status).not.toBe('queued');

    return deliveryRows(db, endpointId).at(-1)!;
}

test('US1 to US4 signed webhooks', async ({ browser, request }) => {
    test.slow();
    const receiver = await startReceiver();
    const isolated = await openIsolatedApp(browser, 'e2e_t30');

    try {
        const { db, newPage } = isolated;
        const page = await newPage();
        const adaEmail = await createAccount(page, request);
        const applicationName = (await page.title()).split(' · ')[1]!;
        const ada = userByEmail(db, adaEmail);
        const acmeId = insertTeam(db, 'Acme');
        insertMembership(db, acmeId, ada.id, 'owner');
        executeSql(db, `UPDATE users SET current_team_id = ${acmeId} WHERE id = ${ada.id}`);

        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        insertMembership(db, acmeId, grace.userId, 'member');

        const otherTeamId = insertTeam(db, 'Other');
        const otherOwner = insertVerifiedUser(db, 'Other', 'Owner', newAddress());
        insertMembership(db, otherTeamId, otherOwner.userId, 'owner');

        const listUrl = `/teams/${acmeId}/webhooks`;
        let endpointUrl = receiver.url;
        let endpointId = 0;
        let endpointSecret = '';
        let endpointSecretCiphertext = '';
        const editedUrl = receiver.url.replace('/hook', '/hook-edited');
        const disabledUrl = receiver.url.replace('/hook', '/disabled');
        const deleteUrl = receiver.url.replace('/hook', '/delete');
        let disabledEndpointId = 0;
        let otherEndpointId = 0;
        const otherEndpointUrl = 'https://example.com/other';

        await test.step('US1.1 the webhooks page opens from the team menu', async () => {
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada', exact: true })).toBeVisible();
            const menu = await openTeamMenu(page, 'Acme');
            const item = menu.getByRole('menuitem', { name: 'Webhooks', exact: true });
            await expect(item).toBeVisible();
            await expect(item).toHaveAttribute('href', listUrl);
            await item.click();

            await expect(page).toHaveURL(listUrl);
            await expect(page).toHaveTitle(`Webhooks · ${applicationName}`);
            await expect(page.getByRole('heading', { name: 'Webhooks', exact: true })).toBeVisible();
            await expect(page.getByLabel('URL', { exact: true })).toBeVisible();
            await expect(page.getByRole('group', { name: 'Events', exact: true })).toBeVisible();
            await expect(page.getByRole('checkbox', { name: 'member.removed', exact: true })).toBeChecked();
            await expect(page.getByRole('checkbox', { name: 'Enabled', exact: true })).toBeChecked();
            await expect(page.getByRole('button', { name: 'Add webhook', exact: true })).toBeVisible();
            await expectFitsEachScreen(page);
        });

        await test.step('US1.2 the owner adds an endpoint with an encrypted secret', async () => {
            const addEvent = page.getByRole('group', { name: 'Events', exact: true }).getByRole('checkbox', {
                name: 'member.removed',
                exact: true,
            });
            const addEnabled = page.getByRole('checkbox', { name: 'Enabled', exact: true });
            await addEndpoint(page, listUrl, endpointUrl, { enabled: true });

            const row = endpointRow(page, endpointUrl);
            await expect(row).toBeVisible();
            await expect(row.getByText('Enabled', { exact: true })).toBeVisible();
            await expect(row.getByText('member.removed', { exact: true })).toBeVisible();
            await expect(row.getByText('Signing secret', { exact: true })).toBeVisible();
            const code = row.locator('code');
            await expect(code).toContainText('whsec_');
            endpointSecret = (await code.textContent())!.trim();
            expect(endpointSecret.startsWith('whsec_')).toBe(true);
            await expect(addEvent).toBeChecked();
            await expect(addEnabled).toBeChecked();

            const rows = endpointRows(db, acmeId);
            expect(rows).toHaveLength(1);
            endpointId = rows[0]!.id;
            expect(rows[0]).toMatchObject({
                team_id: acmeId,
                url: endpointUrl,
                events: ['member.removed'],
                enabled: true,
                failure_count: 0,
            });
            endpointSecretCiphertext = rows[0]!.secret;
            expect(endpointSecretCiphertext).not.toBe(endpointSecret);
            expect(endpointSecretCiphertext.startsWith('whsec_')).toBe(false);
            await expectFitsEachScreen(page);
        });

        await test.step('US1.3 a member sees the webhooks page and the endpoint', async () => {
            const gracePage = await newPage();
            await signInExisting(gracePage, graceEmail, PASSWORD, 'Grace');
            await gracePage.goto(listUrl);
            await expect(gracePage.getByRole('heading', { name: 'Webhooks', exact: true })).toBeVisible();
            const row = endpointRow(gracePage, endpointUrl);
            await expect(row).toBeVisible();
            await expect(row.locator('code')).toHaveText(endpointSecret);
        });

        await test.step('US1.6 and US3.1 a test delivery is signed and logged as succeeded', async () => {
            const before = receiver.requests.length;
            const delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
            await expect.poll(() => receiver.requests.length).toBe(before + 1);
            const received = receiver.requests.at(-1)!;
            expect(received.method).toBe('POST');
            expect(received.url).toBe('/hook');
            expect(headerText(received, 'content-type')).toContain('application/json');
            expect(headerText(received, 'x-webhook-id')).toBe(String(delivery.id));
            expect(headerText(received, 'x-webhook-event')).toBe('webhook.test');
            expect(headerText(received, 'x-webhook-signature')).toBe(
                expectedSignature(endpointSecret, headerText(received, 'x-webhook-timestamp'), received.body),
            );
            const body = JSON.parse(received.body.toString('utf8'));
            expect(body).toMatchObject({
                id: delivery.id,
                event: 'webhook.test',
                data: { team_id: acmeId, endpoint_id: endpointId },
            });
            expect(body.created_at).toBe(delivery.payload.created_at);
            expect(delivery).toMatchObject({
                event: 'webhook.test',
                status: 'succeeded',
                attempts: 1,
                response_status: 200,
                error: null,
            });
            expect(delivery.last_attempt_at).not.toBeNull();
            expect(endpointByUrl(db, acmeId, endpointUrl).failure_count).toBe(0);
        });

        await test.step('US1.4, US1.5, US2.5 and US4.4 an endpoint is edited, disabled, tested disabled and re-enabled', async () => {
            await endpointRow(page, endpointUrl).getByRole('link', { name: 'Edit', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/webhooks/${endpointId}/edit`);
            await expect(page).toHaveTitle(`Edit webhook · ${applicationName}`);
            await expect(page.getByRole('heading', { name: 'Edit webhook', exact: true })).toBeVisible();
            const urlField = page.getByLabel('URL', { exact: true });
            const event = page
                .getByRole('group', { name: 'Events', exact: true })
                .getByRole('checkbox', { name: 'member.removed', exact: true });
            const enabled = page.getByRole('checkbox', { name: 'Enabled', exact: true });
            const save = page.getByRole('button', { name: 'Save', exact: true });
            await expect(urlField).toHaveValue(endpointUrl);
            await expect(urlField).toBeFocused();
            await expect(event).toBeChecked();
            await expect(enabled).toBeChecked();
            await expect(save).toBeVisible();

            await tabTo(page, event);
            await expect(event).toBeFocused();
            await tabTo(page, enabled);
            await expect(enabled).toBeFocused();
            await tabTo(page, save);
            await expect(save).toBeFocused();

            await urlField.fill(editedUrl);
            await enabled.uncheck();
            await save.click();
            await expect(page).toHaveURL(listUrl);
            await expect(
                notifications(page).getByText('The webhook endpoint has been saved.', { exact: true }),
            ).toBeVisible();
            const row = endpointRow(page, editedUrl);
            await expect(row).toBeVisible();
            await expect(row.getByText('Disabled', { exact: true })).toBeVisible();
            let current = endpointByUrl(db, acmeId, editedUrl);
            expect(current).toMatchObject({ enabled: false, failure_count: 0, secret: endpointSecretCiphertext });
            expect(await emailCountTo(request, adaEmail, DISABLED_SUBJECT)).toBe(0);

            // US2.5: a test delivery to a disabled endpoint sends no request and records the error.
            const requestsBefore = receiver.requests.length;
            const disabledDelivery = await sendTest(page, listUrl, editedUrl, db, endpointId);
            expect(receiver.requests.length).toBe(requestsBefore);
            expect(disabledDelivery).toMatchObject({
                event: 'webhook.test',
                status: 'failed',
                attempts: 0,
                response_status: null,
                error: 'The webhook endpoint is disabled.',
            });
            expect(disabledDelivery.last_attempt_at).not.toBeNull();

            await endpointRow(page, editedUrl).getByRole('link', { name: 'Edit', exact: true }).click();
            await expect(page.getByLabel('URL', { exact: true })).toHaveValue(editedUrl);
            await expect(page.getByRole('checkbox', { name: 'Enabled', exact: true })).not.toBeChecked();
            endpointUrl = editedUrl;

            // US4.4: re-enabling resets failure_count and sends no email.
            await page.getByRole('checkbox', { name: 'Enabled', exact: true }).check();
            await page.getByRole('button', { name: 'Save', exact: true }).click();
            await expect(page).toHaveURL(listUrl);
            await expect(
                notifications(page).getByText('The webhook endpoint has been saved.', { exact: true }),
            ).toBeVisible();
            current = endpointByUrl(db, acmeId, endpointUrl);
            expect(current).toMatchObject({ enabled: true, failure_count: 0, secret: endpointSecretCiphertext });
            await expect(endpointRow(page, endpointUrl).getByText('Enabled', { exact: true })).toBeVisible();
            expect(await emailCountTo(request, adaEmail, DISABLED_SUBJECT)).toBe(0);
        });

        await test.step('US1.7 a second endpoint is added and deleted', async () => {
            await page.goto(listUrl);
            await expect(page.getByRole('heading', { name: 'Webhooks', exact: true })).toBeVisible();
            await addEndpoint(page, listUrl, deleteUrl, { enabled: true });
            await expect(endpointRow(page, deleteUrl)).toBeVisible();
            await endpointRow(page, deleteUrl).getByRole('button', { name: 'Delete', exact: true }).click();
            await expect(
                notifications(page).getByText('The webhook endpoint has been deleted.', { exact: true }),
            ).toBeVisible();
            await expect(endpointRow(page, deleteUrl)).toHaveCount(0);
            expect(endpointRows(db, acmeId)).toHaveLength(1);
        });

        await test.step('US1.8 an invalid URL shows the field error and adds no endpoint', async () => {
            const before = endpointRows(db, acmeId).length;
            await page.getByLabel('URL', { exact: true }).fill('ftp://example.com/hook');
            const event = page
                .getByRole('group', { name: 'Events', exact: true })
                .getByRole('checkbox', { name: 'member.removed', exact: true });
            if (!(await event.isChecked())) {
                await event.check();
            }
            await page.getByRole('button', { name: 'Add webhook', exact: true }).click();
            await expect(page).toHaveURL(listUrl);
            await expectFieldError(page, page.getByLabel('URL', { exact: true }), 'The url field must be a valid URL.');
            expect(endpointRows(db, acmeId)).toHaveLength(before);
        });

        await test.step('US1.9 no event shows the group error and adds no endpoint', async () => {
            const before = endpointRows(db, acmeId).length;
            await page.getByLabel('URL', { exact: true }).fill('https://example.com/valid');
            const group = page.getByRole('group', { name: 'Events', exact: true });
            const event = group.getByRole('checkbox', { name: 'member.removed', exact: true });
            if (await event.isChecked()) {
                await event.uncheck();
            }
            await page.getByRole('button', { name: 'Add webhook', exact: true }).click();
            await expect(page).toHaveURL(listUrl);
            await expectFieldError(page, group, 'Choose at least one event.');
            expect(endpointRows(db, acmeId)).toHaveLength(before);
        });

        await test.step('US1.7 and US2.3 a disabled endpoint stays silent', async () => {
            await addEndpoint(page, listUrl, disabledUrl, { enabled: false, events: ['member.removed'] });
            const row = endpointRow(page, disabledUrl);
            await expect(row).toBeVisible();
            await expect(row.getByText('Disabled', { exact: true })).toBeVisible();
            disabledEndpointId = endpointByUrl(db, acmeId, disabledUrl).id;
            expect(endpointByUrl(db, acmeId, disabledUrl)).toMatchObject({ enabled: false });

            const copiedSecret = endpointByUrl(db, acmeId, endpointUrl).secret;
            otherEndpointId = insertId(
                db,
                `INSERT INTO webhook_endpoints (team_id, url, events, secret, enabled, failure_count, created_at, updated_at)
                 VALUES (${otherTeamId}, ${sqlString(otherEndpointUrl)}, ${sqlString(JSON.stringify(['member.removed']))}::jsonb, ${sqlString(copiedSecret)}, true, 0, now(), now())
                 RETURNING id`,
            );
        });

        await test.step('US2.1 and US2.2 removing a member sends a signed member.removed delivery', async () => {
            receiver.setStatus(200);
            const before = receiver.requests.length;
            await page.goto(`/teams/${acmeId}/members`);
            await expect(page.getByRole('heading', { name: 'Members', exact: true })).toBeVisible();
            const graceRow = page.locator('li').filter({ has: page.getByText(graceEmail, { exact: true }) });
            await expect(graceRow).toBeVisible();
            await graceRow.getByRole('button', { name: 'Remove', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/members`);
            await expect(notifications(page).getByText('The member has been removed.', { exact: true })).toBeVisible();

            await expect.poll(() => receiver.requests.length).toBe(before + 1);
            const received = receiver.requests.at(-1)!;
            expect(received.url).toBe('/hook-edited');
            expect(received.method).toBe('POST');
            const deliveries = deliveryRows(db, endpointId);
            const delivery = deliveries.at(-1)!;
            expect(delivery).toMatchObject({
                event: 'member.removed',
                status: 'succeeded',
                attempts: 1,
                response_status: 200,
                error: null,
            });
            expect(delivery.last_attempt_at).not.toBeNull();
            expect(endpointByUrl(db, acmeId, endpointUrl).failure_count).toBe(0);
            expect(delivery.payload).toMatchObject({
                id: delivery.id,
                event: 'member.removed',
                data: { team_id: acmeId, user_id: grace.userId },
            });
            expect(JSON.parse(received.body.toString('utf8'))).toEqual(delivery.payload);
            expect(received.body.toString('utf8')).not.toContain('\n');

            expect(headerText(received, 'content-type')).toBe('application/json');
            expect(headerText(received, 'x-webhook-id')).toBe(String(delivery.id));
            expect(headerText(received, 'x-webhook-event')).toBe('member.removed');
            const timestamp = headerText(received, 'x-webhook-timestamp');
            const signature = headerText(received, 'x-webhook-signature');
            expect(signature).toBe(expectedSignature(endpointSecret, timestamp, received.body));
            expect(verifySignature(endpointSecret, timestamp, received.body, signature)).toBe(true);

            const tampered = Buffer.from(received.body);
            tampered[0] = (tampered[0] ?? 0) ^ 0xff;
            expect(verifySignature(endpointSecret, timestamp, tampered, signature)).toBe(false);
            expect(verifySignature(endpointSecret, String(Number(timestamp) + 1), received.body, signature)).toBe(
                false,
            );

            // The disabled endpoint and the other team's endpoint got nothing.
            expect(receiver.requests.filter((entry) => entry.url === '/disabled')).toHaveLength(0);
            expect(deliveryRows(db, disabledEndpointId)).toHaveLength(0);
            expect(deliveryRows(db, otherEndpointId)).toHaveLength(0);
        });

        await test.step('US1.10 another team and another team endpoint show 404', async () => {
            await page.goto(`/teams/${otherTeamId}/webhooks`);
            await expect(page.getByText('404', { exact: true })).toBeVisible();
            await expect(page.getByText('Not Found', { exact: true })).toBeVisible();

            await page.goto(`/teams/${acmeId}/webhooks/${otherEndpointId}/edit`);
            await expect(page.getByText('404', { exact: true })).toBeVisible();
            await expect(page.getByText('Not Found', { exact: true })).toBeVisible();

            await page.goto(`/teams/${acmeId}/webhooks/999999999/edit`);
            await expect(page.getByText('404', { exact: true })).toBeVisible();
            await expect(page.getByText('Not Found', { exact: true })).toBeVisible();

            expect(endpointRows(db, otherTeamId)).toHaveLength(1);
            expect(deliveryRows(db, otherEndpointId)).toHaveLength(0);
        });

        await test.step('US3 failed deliveries record the status and delay, and a success resets the count', async () => {
            await page.goto(listUrl);
            await expect(page.getByRole('heading', { name: 'Webhooks', exact: true })).toBeVisible();

            receiver.setStatus(500);
            let delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
            expect(delivery).toMatchObject({
                event: 'webhook.test',
                status: 'failed',
                attempts: 1,
                response_status: 500,
                error: null,
            });
            expect(endpointByUrl(db, acmeId, endpointUrl)).toMatchObject({
                enabled: true,
                failure_count: 1,
            });

            delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
            expect(delivery).toMatchObject({ status: 'failed', response_status: 500, attempts: 1 });
            expect(endpointByUrl(db, acmeId, endpointUrl)).toMatchObject({
                enabled: true,
                failure_count: 2,
            });

            receiver.setStatus(200);
            delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
            expect(delivery).toMatchObject({
                status: 'succeeded',
                attempts: 1,
                response_status: 200,
                error: null,
            });
            expect(endpointByUrl(db, acmeId, endpointUrl)).toMatchObject({
                enabled: true,
                failure_count: 0,
            });
        });

        await test.step('US4.1 and US3.6 three failures turn the endpoint off and email the owner once', async () => {
            receiver.setStatus(500);
            for (let index = 1; index <= 3; index += 1) {
                const delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
                expect(delivery).toMatchObject({
                    event: 'webhook.test',
                    status: 'failed',
                    response_status: 500,
                });
                const endpoint = endpointByUrl(db, acmeId, endpointUrl);
                expect(endpoint.failure_count).toBe(index);
                expect(endpoint.enabled).toBe(index < 3);
            }

            const row = endpointRow(page, endpointUrl);
            await expect(row.getByText('Disabled', { exact: true })).toBeVisible();

            const html = await emailTo(request, adaEmail, DISABLED_SUBJECT);
            expect(html).toContain('Webhook endpoint turned off');
            expect(html).toContain(
                'A webhook endpoint for Acme stopped working after repeated failures and was turned off.',
            );
            expect(html).toContain('Open webhooks');
            expect(html).toContain(`href="${isolated.baseUrl}/teams/${acmeId}/webhooks"`);
            expect(await emailCountTo(request, adaEmail, DISABLED_SUBJECT)).toBe(1);
            expect(await emailCountTo(request, graceEmail, DISABLED_SUBJECT)).toBe(0);
        });

        await test.step('US4.5 and US2.5 a disabled endpoint ignores a later test delivery', async () => {
            const before = receiver.requests.length;
            const delivery = await sendTest(page, listUrl, endpointUrl, db, endpointId);
            expect(receiver.requests.length).toBe(before);
            expect(delivery).toMatchObject({
                event: 'webhook.test',
                status: 'failed',
                attempts: 0,
                response_status: null,
                error: 'The webhook endpoint is disabled.',
            });
            expect(delivery.last_attempt_at).not.toBeNull();
        });
    } finally {
        await isolated.close().catch(() => undefined);
        await receiver.close().catch(() => undefined);
    }
});
