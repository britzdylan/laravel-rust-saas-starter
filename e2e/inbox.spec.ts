import { expect, test, type Page } from '@playwright/test';

import { PASSWORD, createAccount, expectDashboard, expectFitsEachScreen, signOut } from './support';

const FIRST_CHANGE = 'Changed456';
const SECOND_CHANGE = 'FinalSecret123';

const bell = (page: Page) => page.getByRole('button', { name: 'Notifications', exact: true });
const popover = (page: Page) => page.getByRole('dialog', { name: 'Notifications' });
const markAll = (page: Page) => popover(page).getByRole('button', { name: 'Mark all as read' });

/** The queue worker writes inbox rows after the page loads, so reload until the count appears. */
async function expectCount(page: Page, count: string): Promise<void> {
    await expect
        .poll(
            async () => {
                const shown = (await bell(page).innerText()).trim();
                if (shown === count) {
                    return shown;
                }
                await page.reload();
                return (await bell(page).innerText()).trim();
            },
            { timeout: 30_000, message: `the bell shows ${count}` },
        )
        .toBe(count);
}

async function changePassword(page: Page, current: string, next: string): Promise<void> {
    await page.goto('/settings/password');
    await expect(page.getByRole('heading', { name: 'Password', exact: true })).toBeVisible();
    await page.getByLabel('Current password').fill(current);
    await page.getByLabel('New password').fill(next);
    await page.getByLabel('Confirm password').fill(next);
    await page.getByRole('button', { name: 'Change password' }).click();
    await expect(page.getByRole('region', { name: 'Notifications' })).toContainText('Your password has been changed.');
}

test('US1 a signed-in user sees the bell and the unread list', async ({ page, request }) => {
    test.slow();
    await createAccount(page, request);

    await test.step('US1.2 the welcome and password change entries appear in newest-first order', async () => {
        await expectCount(page, '1');

        await changePassword(page, PASSWORD, FIRST_CHANGE);
        await expectCount(page, '2');

        const responsePromise = page.waitForResponse(
            (response) =>
                response.request().method() === 'GET' && new URL(response.url()).pathname === '/api/notifications',
        );
        await bell(page).click();
        await expect(popover(page)).toBeVisible();

        const response = await responsePromise;
        expect(response.status()).toBe(200);
        const body = await response.json();
        expect(body).toMatchObject({
            success: true,
            message: 'M_NOTIFICATIONS',
            data: { unread_count: 2 },
        });
        expect(body.data.notifications.map((item: { title: string; url: string }) => [item.title, item.url])).toEqual([
            ['Your password was changed', '/settings/password'],
            ['Welcome aboard', '/dashboard'],
        ]);

        const items = popover(page).getByRole('listitem');
        await expect(items).toHaveCount(2);
        await expect(items.nth(0).getByRole('link', { name: 'Your password was changed' })).toHaveAttribute(
            'href',
            '/settings/password',
        );
        await expect(
            items
                .nth(0)
                .getByText("If you didn't make this change, reset your password again right away and contact support."),
        ).toBeVisible();
        await expect(items.nth(0).getByText(/\w+ \d{1,2}, \d{4}/)).toBeVisible();
        await expect(items.nth(1).getByRole('link', { name: 'Welcome aboard' })).toHaveAttribute('href', '/dashboard');
        await expect(
            items.nth(1).getByText('Your email address is verified and your account is ready to use.'),
        ).toBeVisible();
        await expect(items.nth(1).getByText(/\w+ \d{1,2}, \d{4}/)).toBeVisible();

        await expectFitsEachScreen(page);
    });

    await test.step('US1.5 the keyboard reaches the bell and the popover controls in order', async () => {
        await page.keyboard.press('Tab');
        await expect(markAll(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(popover(page).getByRole('link', { name: 'Your password was changed' })).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(popover(page).getByRole('button', { name: 'Mark as read' }).nth(0)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(popover(page).getByRole('link', { name: 'Welcome aboard' })).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(popover(page).getByRole('button', { name: 'Mark as read' }).nth(1)).toBeFocused();

        await page.keyboard.press('Escape');
        await expect(popover(page)).toBeHidden();
        await expect(bell(page)).toBeFocused();
        await page.keyboard.press('Enter');
        await expect(popover(page)).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(popover(page)).toBeHidden();
        await expect(bell(page)).toBeFocused();
        await page.keyboard.press('Space');
        await expect(popover(page)).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(popover(page)).toBeHidden();

        await page.goto('/dashboard');
        await expectDashboard(page);
        for (let i = 0; i < 12; i++) {
            if (await bell(page).evaluate((element) => element === document.activeElement)) {
                break;
            }
            await page.keyboard.press('Tab');
        }
        await expect(bell(page)).toBeFocused();
    });

    await test.step('US2.1 marking one entry as read leaves the other one', async () => {
        await bell(page).click();
        await expect(popover(page)).toBeVisible();

        const read = page.waitForResponse(
            (response) =>
                response.request().method() === 'POST' &&
                /\/api\/notifications\/\d+\/read$/.test(new URL(response.url()).pathname),
        );
        await popover(page)
            .getByRole('listitem')
            .filter({ hasText: 'Your password was changed' })
            .getByRole('button', { name: 'Mark as read' })
            .click();

        const response = await read;
        expect(response.status()).toBe(200);
        expect(await response.json()).toMatchObject({
            success: true,
            message: 'M_NOTIFICATION_READ',
            data: { unread_count: 1 },
        });
        await expect(bell(page)).toHaveText('1');
        await expect(popover(page).getByRole('link', { name: 'Your password was changed' })).toHaveCount(0);
        await expect(popover(page).getByRole('link', { name: 'Welcome aboard' })).toBeVisible();

        await expectCount(page, '1');
    });

    await test.step('US3.1 marking all entries as read empties the inbox', async () => {
        await expect(markAll(page)).toBeEnabled();

        const readAll = page.waitForResponse(
            (response) =>
                response.request().method() === 'POST' &&
                new URL(response.url()).pathname === '/api/notifications/read-all',
        );
        await markAll(page).click();

        const response = await readAll;
        expect(response.status()).toBe(200);
        expect(await response.json()).toMatchObject({
            success: true,
            message: 'M_NOTIFICATIONS_READ_ALL',
            data: { unread_count: 0 },
        });
        await expect(popover(page).getByText('You have no unread notifications.')).toBeVisible();
        await expect(markAll(page)).toBeDisabled();
        await expect(bell(page)).toHaveText('0');
    });

    await test.step('US1.1 the empty bell sits between the page title and the account menu', async () => {
        await page.goto('/dashboard');
        await expectDashboard(page);

        const order = await page.evaluate(() => {
            const header = document.querySelector('header')!;
            const title = header.querySelector('h1')!;
            const notificationButton = header.querySelector('button[aria-label="Notifications"]')!;
            const accountButton = Array.from(header.querySelectorAll('button')).find(
                (button) => button.querySelector('.sr-only')?.textContent === 'Account menu',
            )!;

            return Boolean(
                title.compareDocumentPosition(notificationButton) & Node.DOCUMENT_POSITION_FOLLOWING &&
                notificationButton.compareDocumentPosition(accountButton) & Node.DOCUMENT_POSITION_FOLLOWING,
            );
        });
        expect(order).toBe(true);

        await expect(bell(page)).toHaveText('0');
        await bell(page).click();
        await expect(popover(page)).toBeVisible();
        await expect(popover(page).getByRole('heading', { name: 'Notifications' })).toBeVisible();
        await expect(popover(page).getByText('You have no unread notifications.')).toBeVisible();
        await expect(markAll(page)).toBeDisabled();
    });

    await test.step('US2.2 a title link marks its entry as read and opens its target', async () => {
        await page.keyboard.press('Escape');
        await changePassword(page, FIRST_CHANGE, SECOND_CHANGE);
        await expectCount(page, '1');

        await bell(page).click();
        const link = popover(page).getByRole('link', { name: 'Your password was changed' });
        await expect(link).toHaveAttribute('href', '/settings/password');

        const read = page.waitForResponse(
            (response) =>
                response.request().method() === 'POST' &&
                /\/api\/notifications\/\d+\/read$/.test(new URL(response.url()).pathname),
        );
        await link.click();
        expect((await read).status()).toBe(200);

        await expect(page).toHaveURL('/settings/password');
        await expect(page.getByRole('heading', { name: 'Password', exact: true })).toBeVisible();
        await expect(bell(page)).toHaveText('0');
    });

    await test.step('US1.6 guests have no bell and cannot read notifications', async () => {
        await signOut(page);
        await expect(bell(page)).toHaveCount(0);

        const response = await request.get('/api/notifications');
        expect(response.status()).toBe(401);
        expect(await response.json()).toEqual({
            success: false,
            message: 'E_UNAUTHENTICATED',
            status: 401,
        });
    });
});
