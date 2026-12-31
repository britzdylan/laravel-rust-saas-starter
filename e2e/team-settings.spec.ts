import { expect, test, type BrowserContext, type Locator, type Page } from '@playwright/test';

import { runAppCommand, startAppServer, type RunningApp } from './app';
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
import {
    NARROW,
    WIDE,
    PASSWORD,
    createAccount,
    expectFitsEachScreen,
    mainNavigation,
    newAddress,
    signOut,
} from './support';

const PASSWORD_HASH = '$2a$04$s3xb.uFVJc9lj3MYbIatyOKXh2g/vC5tPdmGW4FUZxJFSNBrL3Uti';

interface TeamRow {
    id: number;
    name: string;
    personal: boolean;
    role?: string;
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

function teamsFor(db: string, userId: number): TeamRow[] {
    return queryRows<TeamRow>(
        db,
        `SELECT t.id, t.name, t.personal, tu.role
         FROM teams t
         JOIN team_user tu ON tu.team_id = t.id
         WHERE tu.user_id = ${userId}
         ORDER BY t.name, t.id`,
    );
}

function teamIdByName(db: string, name: string): number {
    const rows = queryRows<{ id: number }>(
        db,
        `SELECT id FROM teams WHERE name = ${sqlString(name)} AND personal = false`,
    );
    if (rows.length !== 1) {
        throw new Error(`expected one non-personal team named ${name}, found ${rows.length}`);
    }

    return rows[0]!.id;
}

function teamCount(db: string): number {
    return scalarInt(db, 'SELECT COUNT(*) FROM teams');
}

function membershipCount(db: string, teamId: number): number {
    return scalarInt(db, `SELECT COUNT(*) FROM team_user WHERE team_id = ${teamId}`);
}

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

/** Press `Tab` until the target has the focus. A target that the keyboard cannot reach fails. */
async function tabTo(page: Page, target: Locator): Promise<void> {
    for (let presses = 0; presses < 20; presses += 1) {
        await page.keyboard.press('Tab');

        if (await target.evaluate((element) => element === document.activeElement)) {
            return;
        }
    }

    await expect(target).toBeFocused();
}

/** The width that the page scrolls sideways by, or a number at most zero when it does not scroll. */
async function sidewaysScroll(page: Page): Promise<number> {
    return page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
}

async function signIn(page: Page, email: string, password: string, firstName: string): Promise<void> {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Log in' })).toBeVisible();
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
    await expect(page).toHaveURL(/\/teams\/\d+\/dashboard$/);
    await expect(page.getByRole('heading', { name: `Hello, ${firstName}` })).toBeVisible();
}

function teamMenuButton(page: Page, currentTeam: string): Locator {
    return page.getByRole('button', { name: `Team menu ${currentTeam}`, exact: true });
}

async function openTeamMenu(page: Page, currentTeam: string): Promise<Locator> {
    await teamMenuButton(page, currentTeam).click();
    const menu = page.getByRole('menu');
    await expect(menu).toBeVisible();
    await expect(menu.getByText('Teams', { exact: true })).toBeVisible();

    return menu;
}

async function expectTeamItem(menu: Locator, name: string, current: boolean): Promise<void> {
    const item = menu.getByRole('menuitem', { name, exact: true });

    await expect(item).toBeVisible();
    if (current) {
        await expect(item.locator('svg[aria-hidden="true"]')).toHaveCount(1);
    } else {
        await expect(item.locator('svg')).toHaveCount(0);
    }
}

async function expectMenuOrder(menu: Locator, names: string[]): Promise<void> {
    const items = names.map((name) => menu.getByRole('menuitem', { name, exact: true }));

    for (const item of items) {
        await expect(item).toBeVisible();
    }

    const boxes = await Promise.all(items.map(async (item) => (await item.boundingBox())!));
    for (let index = 1; index < boxes.length; index += 1) {
        expect(boxes[index]!.y, `${names[index]} below ${names[index - 1]}`).toBeGreaterThan(boxes[index - 1]!.y);
    }
}

const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

test('US1 to US4 the team switcher, team creation, settings and deletion', async ({ browser, request }) => {
    test.slow();
    const dbName = uniqueDatabaseName('e2e_t38');
    const db = databaseUrlFor(dbName);
    let context: BrowserContext | null = null;
    let app: RunningApp | null = null;
    let databaseCreated = false;

    try {
        createDatabase(dbName);
        databaseCreated = true;

        const migrated = runAppCommand(db, ['migrate', '--force']);
        expect(migrated.status, migrated.stderr).toBe(0);

        app = await startAppServer(db, { QUEUE_CONNECTION: 'sync' });
        context = await browser.newContext({ baseURL: app.baseUrl });
        const page = await context.newPage();

        const adaEmail = await createAccount(page, request);
        const applicationName = (await page.title()).split(' · ')[1]!;
        const ada = userByEmail(db, adaEmail);
        const adaTeams = teamsFor(db, ada.id);
        expect(adaTeams).toHaveLength(1);
        const adaPersonal = adaTeams[0]!;
        expect(adaPersonal).toMatchObject({ name: 'Ada Lovelace', personal: true, role: 'owner' });

        const graceEmail = newAddress();
        const grace = insertVerifiedUser(db, 'Grace', 'Hopper', graceEmail);
        const otherOwner = insertVerifiedUser(db, 'Other', 'Owner', newAddress());
        const otherTeamId = insertTeam(db, 'Other');
        insertMembership(db, otherTeamId, otherOwner.userId, 'owner');

        let acmeId = 0;

        await test.step('US2.1 the create page creates Acme and makes Ada its owner', async () => {
            const menu = await openTeamMenu(page, 'Ada Lovelace');
            await expectTeamItem(menu, 'Ada Lovelace', true);
            await expectTeamItem(menu, 'Members', false);
            await expectTeamItem(menu, 'Webhooks', false);
            await expectTeamItem(menu, 'Team settings', false);
            await expectMenuOrder(menu, ['Members', 'Webhooks', 'Team settings', 'Create team']);
            await menu.getByRole('menuitem', { name: 'Create team', exact: true }).click();

            await expect(page).toHaveURL('/teams/create');
            await expect(page).toHaveTitle(`Create team · ${applicationName}`);
            await expect(page.getByRole('heading', { name: 'Create team', exact: true })).toBeVisible();
            const field = page.getByLabel('Team name');
            await expect(field).toBeVisible();
            await expect(field).toBeFocused();
            await expect(page.getByRole('button', { name: 'Create team', exact: true })).toBeVisible();
            await expectFitsEachScreen(page);

            await field.fill('Acme');
            await page.getByRole('button', { name: 'Create team', exact: true }).click();

            await expect(page).toHaveURL(/\/teams\/\d+\/dashboard$/);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();

            acmeId = teamIdByName(db, 'Acme');
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(teamMenuButton(page, 'Acme')).toBeVisible();
            await expect(mainNavigation(page).getByRole('link', { name: 'Dashboard', exact: true })).toHaveAttribute(
                'href',
                `/teams/${acmeId}/dashboard`,
            );

            const team = queryRows<{ id: number; name: string; personal: boolean }>(
                db,
                `SELECT id, name, personal FROM teams WHERE id = ${acmeId}`,
            );
            expect(team).toEqual([{ id: acmeId, name: 'Acme', personal: false }]);
            const links = queryRows<{ team_id: number; user_id: number; role: string }>(
                db,
                `SELECT team_id, user_id, role FROM team_user WHERE team_id = ${acmeId}`,
            );
            expect(links).toEqual([{ team_id: acmeId, user_id: ada.id, role: 'owner' }]);
            expect(userByEmail(db, adaEmail).current_team_id).toBe(acmeId);

            insertMembership(db, acmeId, grace.userId, 'member');
        });

        await test.step('US2.2 a 256-character team name is refused', async () => {
            await page.goto(`/teams/${acmeId}/dashboard`);
            const menu = await openTeamMenu(page, 'Acme');
            await menu.getByRole('menuitem', { name: 'Create team', exact: true }).click();
            await expect(page.getByRole('heading', { name: 'Create team', exact: true })).toBeVisible();

            const before = teamCount(db);
            const long = 'a'.repeat(256);
            await page.getByLabel('Team name').fill(long);
            await page.getByRole('button', { name: 'Create team', exact: true }).click();

            await expect(page).toHaveURL('/teams/create');
            await expectFieldError(
                page,
                page.getByLabel('Team name'),
                'The name field must not be greater than 255 characters.',
            );
            expect(teamCount(db)).toBe(before);
        });

        await test.step('US1.1 and US1.2 the team menu switches the current team', async () => {
            await page.goto(`/teams/${acmeId}/dashboard`);
            let menu = await openTeamMenu(page, 'Acme');
            await expectTeamItem(menu, 'Acme', true);
            await expectTeamItem(menu, 'Ada Lovelace', false);
            await expectTeamItem(menu, 'Members', false);
            await expectTeamItem(menu, 'Webhooks', false);
            await expectTeamItem(menu, 'Team settings', false);
            await expectTeamItem(menu, 'Create team', false);
            await expectMenuOrder(menu, ['Members', 'Webhooks', 'Team settings', 'Create team']);

            await menu.getByRole('menuitem', { name: 'Ada Lovelace', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${adaPersonal.id}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();
            await expect(teamMenuButton(page, 'Ada Lovelace')).toBeVisible();
            await expect(mainNavigation(page).getByRole('link', { name: 'Dashboard', exact: true })).toHaveAttribute(
                'href',
                `/teams/${adaPersonal.id}/dashboard`,
            );

            menu = await openTeamMenu(page, 'Ada Lovelace');
            await expectTeamItem(menu, 'Acme', false);
            await expectTeamItem(menu, 'Ada Lovelace', true);
            await menu.getByRole('menuitem', { name: 'Acme', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();
            await expect(teamMenuButton(page, 'Acme')).toBeVisible();
            await expect(mainNavigation(page).getByRole('link', { name: 'Dashboard', exact: true })).toHaveAttribute(
                'href',
                `/teams/${acmeId}/dashboard`,
            );
        });

        await test.step('the team menu opens with Enter and moves with arrows', async () => {
            await page.setViewportSize(WIDE);
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();

            await tabTo(page, teamMenuButton(page, 'Acme'));
            await expect(teamMenuButton(page, 'Acme')).toBeFocused();
            await page.keyboard.press('Enter');

            const menu = page.getByRole('menu');
            await expect(menu).toBeVisible();
            await expect(menu.getByRole('menuitem', { name: 'Acme', exact: true })).toBeFocused();
            await page.keyboard.press('ArrowDown');
            await expect(menu.getByRole('menuitem', { name: 'Ada Lovelace', exact: true })).toBeFocused();
            await page.keyboard.press('ArrowDown');
            await expect(menu.getByRole('menuitem', { name: 'Members', exact: true })).toBeFocused();
            await page.keyboard.press('ArrowDown');
            await expect(menu.getByRole('menuitem', { name: 'Webhooks', exact: true })).toBeFocused();
            await page.keyboard.press('ArrowDown');
            await expect(menu.getByRole('menuitem', { name: 'Team settings', exact: true })).toBeFocused();
            await page.keyboard.press('ArrowDown');
            await expect(menu.getByRole('menuitem', { name: 'Create team', exact: true })).toBeFocused();
            await page.keyboard.press('Escape');
            await expect(menu).toBeHidden();
            await expect(teamMenuButton(page, 'Acme')).toBeFocused();
        });

        await test.step('the team switcher fits each screen with a long team name', async () => {
            const longName = 'A very long team name that should not scroll sideways '.repeat(4).trim();
            const longTeamId = insertTeam(db, longName);
            insertMembership(db, longTeamId, ada.id, 'owner');

            await page.setViewportSize(WIDE);
            await page.goto(`/teams/${acmeId}/dashboard`);
            await openTeamMenu(page, 'Acme');
            await page.getByRole('menuitem', { name: longName, exact: true }).click();
            await expect(page).toHaveURL(`/teams/${longTeamId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();
            await expect(teamMenuButton(page, longName)).toBeVisible();

            await expectFitsEachScreen(page);

            for (const size of [NARROW, WIDE]) {
                await page.setViewportSize(size);
                await page.goto(`/teams/${longTeamId}/dashboard`);
                await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();

                for (const colorScheme of ['light', 'dark'] as const) {
                    const where = `${longName} at ${size.width}px, ${colorScheme}`;
                    await page.emulateMedia({ colorScheme });
                    if (colorScheme === 'dark') {
                        await expect(page.locator('html')).toContainClass('dark');
                    } else {
                        await expect(page.locator('html')).not.toContainClass('dark');
                    }

                    if (size.width === NARROW.width) {
                        await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
                        await expect(page.getByRole('dialog', { name: 'Sidebar' })).toBeVisible();
                    }

                    await expect(teamMenuButton(page, longName), `${where}: trigger`).toBeVisible();
                    await expect
                        .poll(() => sidewaysScroll(page), { message: `${where}: sidebar sideways scroll` })
                        .toBeLessThanOrEqual(0);

                    await teamMenuButton(page, longName).click();
                    const menu = page.getByRole('menu');
                    await expect(menu).toBeVisible();
                    await expect(menu.getByRole('menuitem', { name: longName, exact: true })).toBeVisible();
                    await expect
                        .poll(() => sidewaysScroll(page), { message: `${where}: menu sideways scroll` })
                        .toBeLessThanOrEqual(0);
                    await page.keyboard.press('Escape');
                    await expect(menu).toBeHidden();

                    if (size.width === NARROW.width) {
                        const sidebar = page.getByRole('dialog', { name: 'Sidebar' });
                        await sidebar.getByRole('button', { name: 'Close menu' }).click();
                        await expect(sidebar).toBeHidden();
                    }
                }
            }

            await page.emulateMedia({ colorScheme: 'light' });
            await page.setViewportSize(WIDE);

            await page.goto(`/teams/${longTeamId}/dashboard`);
            const menu = await openTeamMenu(page, longName);
            await menu.getByRole('menuitem', { name: 'Acme', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            expect(userByEmail(db, adaEmail).current_team_id).toBe(acmeId);

            executeSql(db, `DELETE FROM teams WHERE id = ${longTeamId}`);
        });

        await test.step('US1.4 a team of another account shows 404', async () => {
            await page.goto(`/teams/${otherTeamId}/dashboard`);
            await expect(page.getByText('404', { exact: true })).toBeVisible();
            await expect(page.getByText('Not Found', { exact: true })).toBeVisible();
        });

        await test.step('US1.3 and US3.4 Grace switches to Acme and cannot open its settings', async () => {
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();
            await signOut(page);
            await signIn(page, graceEmail, PASSWORD, 'Grace');
            await expect(page).toHaveURL(`/teams/${grace.personalTeamId}/dashboard`);
            await expect(teamMenuButton(page, 'Grace Hopper')).toBeVisible();

            let menu = await openTeamMenu(page, 'Grace Hopper');
            await expectTeamItem(menu, 'Acme', false);
            await expectTeamItem(menu, 'Grace Hopper', true);
            await expectTeamItem(menu, 'Members', false);
            await expectTeamItem(menu, 'Webhooks', false);
            await expectTeamItem(menu, 'Team settings', false);
            await expectTeamItem(menu, 'Create team', false);
            await expectMenuOrder(menu, ['Members', 'Webhooks', 'Team settings', 'Create team']);

            await menu.getByRole('menuitem', { name: 'Acme', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();

            menu = await openTeamMenu(page, 'Acme');
            await expectTeamItem(menu, 'Acme', true);
            await expectTeamItem(menu, 'Grace Hopper', false);
            await expectTeamItem(menu, 'Members', false);
            await expect(menu.getByRole('menuitem', { name: 'Webhooks', exact: true })).toBeVisible();
            await expect(menu.getByRole('menuitem', { name: 'Team settings', exact: true })).toHaveCount(0);
            await expect(menu.getByRole('menuitem', { name: 'Create team', exact: true })).toBeVisible();
            await expectMenuOrder(menu, ['Members', 'Webhooks', 'Create team']);

            await page.goto(`/teams/${acmeId}/settings`);
            await expect(page.getByText('403', { exact: true })).toBeVisible();
            await expect(page.getByText('Forbidden', { exact: true })).toBeVisible();
            await page.goto(`/teams/${acmeId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();
            await signOut(page);
        });

        await test.step('US3.1 an owner opens team settings from the team menu', async () => {
            await signIn(page, adaEmail, PASSWORD, 'Ada');
            await page.goto(`/teams/${acmeId}/dashboard`);
            const menu = await openTeamMenu(page, 'Acme');
            await menu.getByRole('menuitem', { name: 'Team settings', exact: true }).click();

            await expect(page).toHaveURL(`/teams/${acmeId}/settings`);
            await expect(page).toHaveTitle(`Team settings · ${applicationName}`);
            await expect(page.getByRole('heading', { name: 'Team settings', exact: true })).toBeVisible();
            await expect(page.getByLabel('Team name')).toHaveValue('Acme');
            await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeVisible();
            await expect(page.getByRole('heading', { name: 'Delete team', exact: true })).toBeVisible();
            await expect(
                page.getByText('This action cannot be undone. All members will lose access to this team.', {
                    exact: true,
                }),
            ).toBeVisible();
            await expect(page.getByRole('button', { name: 'Delete team', exact: true })).toBeVisible();
            await expect(page.getByRole('navigation', { name: 'Settings', exact: true })).toHaveCount(0);
            for (const name of ['Appearance', 'Profile', 'Password', 'Email', 'Notifications', 'Delete account']) {
                await expect(page.getByRole('link', { name, exact: true })).toHaveCount(0);
            }
            await expectFitsEachScreen(page);
        });

        await test.step('US3.2 the owner renames the team', async () => {
            await page.getByLabel('Team name').fill('Acme Inc');
            await page.getByRole('button', { name: 'Save', exact: true }).click();

            await expect(page).toHaveURL(`/teams/${acmeId}/settings`);
            await expect(notifications(page).getByText('Your team has been saved.', { exact: true })).toBeVisible();
            await expect(page.getByLabel('Team name')).toHaveValue('Acme Inc');
            await expect(teamMenuButton(page, 'Acme Inc')).toBeVisible();

            const rows = queryRows<{ name: string }>(db, `SELECT name FROM teams WHERE id = ${acmeId}`);
            expect(rows).toEqual([{ name: 'Acme Inc' }]);
        });

        await test.step('US3.6 a 256-character team name is refused on rename', async () => {
            const long = 'a'.repeat(256);
            await page.getByLabel('Team name').fill(long);
            await page.getByRole('button', { name: 'Save', exact: true }).click();

            await expect(page).toHaveURL(`/teams/${acmeId}/settings`);
            await expectFieldError(
                page,
                page.getByLabel('Team name'),
                'The name field must not be greater than 255 characters.',
            );
            const rows = queryRows<{ name: string }>(db, `SELECT name FROM teams WHERE id = ${acmeId}`);
            expect(rows).toEqual([{ name: 'Acme Inc' }]);
        });

        await test.step('US3.3 a personal team shows the note and can be renamed', async () => {
            let menu = await openTeamMenu(page, 'Acme Inc');
            await menu.getByRole('menuitem', { name: 'Ada Lovelace', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${adaPersonal.id}/dashboard`);

            menu = await openTeamMenu(page, 'Ada Lovelace');
            await menu.getByRole('menuitem', { name: 'Team settings', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${adaPersonal.id}/settings`);
            await expect(page.getByLabel('Team name')).toHaveValue('Ada Lovelace');
            await expect(
                page.getByText('This is your personal team. It cannot be deleted.', { exact: true }),
            ).toBeVisible();
            await expect(page.getByRole('button', { name: 'Delete team', exact: true })).toHaveCount(0);

            await page.getByLabel('Team name').fill("Ada's Team");
            await page.getByRole('button', { name: 'Save', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${adaPersonal.id}/settings`);
            await expect(notifications(page).getByText('Your team has been saved.', { exact: true })).toBeVisible();
            await expect(teamMenuButton(page, "Ada's Team")).toBeVisible();
            const rows = queryRows<{ name: string }>(db, `SELECT name FROM teams WHERE id = ${adaPersonal.id}`);
            expect(rows).toEqual([{ name: "Ada's Team" }]);
        });

        await test.step('US4.1 the owner deletes the team with the confirmation dialog', async () => {
            let menu = await openTeamMenu(page, "Ada's Team");
            await menu.getByRole('menuitem', { name: 'Acme Inc', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/dashboard`);

            menu = await openTeamMenu(page, 'Acme Inc');
            await menu.getByRole('menuitem', { name: 'Team settings', exact: true }).click();
            await expect(page).toHaveURL(`/teams/${acmeId}/settings`);

            const dialog = page.getByRole('alertdialog', { name: 'Delete team', exact: true });
            const deleteButton = page.getByRole('button', { name: 'Delete team', exact: true });
            const description = 'This action cannot be undone. All members will lose access to this team.';

            await deleteButton.click();
            await expect(dialog).toBeVisible();
            await expect(dialog).toHaveAccessibleDescription(description);
            await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();

            await page.keyboard.press('Escape');
            await expect(dialog).toBeHidden();
            expect(scalarInt(db, `SELECT COUNT(*) FROM teams WHERE id = ${acmeId}`)).toBe(1);

            await deleteButton.click();
            await expect(dialog).toBeVisible();
            await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
            await expect(dialog).toBeHidden();
            expect(scalarInt(db, `SELECT COUNT(*) FROM teams WHERE id = ${acmeId}`)).toBe(1);

            await deleteButton.click();
            await expect(dialog).toBeVisible();
            await dialog.getByRole('button', { name: 'Delete team', exact: true }).click();
            await expect(dialog).toBeHidden();

            await expect(page).toHaveURL(`/teams/${adaPersonal.id}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toBeVisible();
            await expect(notifications(page).getByText('The team has been deleted.', { exact: true })).toBeVisible();

            expect(scalarInt(db, `SELECT COUNT(*) FROM teams WHERE id = ${acmeId}`)).toBe(0);
            expect(membershipCount(db, acmeId)).toBe(0);
            expect(userByEmail(db, adaEmail).current_team_id).toBeNull();
            expect(
                queryRows<{ current_team_id: number | null }>(
                    db,
                    `SELECT current_team_id FROM users WHERE id = ${grace.userId}`,
                )[0]!.current_team_id,
            ).toBeNull();
        });

        await test.step('US2.3 the ten-team limit refuses an eleventh team', async () => {
            const seeded: number[] = [];
            for (let index = 0; index < 9; index += 1) {
                const teamId = insertTeam(db, `Ada Owned ${index}`);
                insertMembership(db, teamId, ada.id, 'owner');
                seeded.push(teamId);
            }
            const before = teamCount(db);
            const menu = await openTeamMenu(page, "Ada's Team");
            await menu.getByRole('menuitem', { name: 'Create team', exact: true }).click();
            await expect(page).toHaveURL('/teams/create');

            await page.getByLabel('Team name').fill('Eleventh');
            await page.getByRole('button', { name: 'Create team', exact: true }).click();

            await expect(page).toHaveURL('/teams/create');
            await expectFieldError(page, page.getByLabel('Team name'), 'You can own at most 10 teams.');
            expect(teamCount(db)).toBe(before);

            executeSql(db, `DELETE FROM teams WHERE id IN (${seeded.join(', ')})`);
        });

        await test.step('US4.2 Grace falls back to her personal team after the delete', async () => {
            await signOut(page);
            await signIn(page, graceEmail, PASSWORD, 'Grace');
            await expect(page).toHaveURL(`/teams/${grace.personalTeamId}/dashboard`);
            await expect(page.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();
            await expect(teamMenuButton(page, 'Grace Hopper')).toBeVisible();

            await page.goto(`/teams/${acmeId}/dashboard`);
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
