import { expect, test, type Locator, type Page } from '@playwright/test';

import { emailCountTo, emailTo } from './mailbox';
import { PASSWORD, WIDE, createAccount, expectDashboard, expectFitsEachScreen } from './support';

const SUCCESS = 'Your account has been deleted.';
const FAILURE = "We couldn't delete your account. Please try again.";
const CONFIRM_DESCRIPTION =
    'This action cannot be undone. Your account and all of its data will be permanently deleted.';

const settingsNavigation = (page: Page) => page.getByRole('navigation', { name: 'Settings', exact: true });
const currentField = (page: Page) => page.getByLabel('Current password');
const pageButton = (page: Page) => page.getByRole('button', { name: 'Delete account' });
const dialog = (page: Page) => page.getByRole('alertdialog', { name: 'Delete account' });
const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

/** The control is marked and described by the error, and the error stands under it. */
async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

async function signIn(page: Page, email: string, password: string): Promise<void> {
    await page.goto('/login');
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
    await expectDashboard(page);
}

async function confirmDeletion(page: Page, password: string): Promise<void> {
    await currentField(page).fill(password);
    await pageButton(page).click();

    await expect(dialog(page)).toBeVisible();
    await dialog(page).getByRole('button', { name: 'Delete account' }).click();
    await expect(dialog(page)).toBeHidden();
}

test('US1 and US2 a signed-in user deletes the account', async ({ page, request, browser }) => {
    test.slow();
    const email = await createAccount(page, request);
    const applicationName = (await page.title()).split(' · ')[1];

    await test.step('US1.1 a signed-in user opens the delete account page from settings', async () => {
        await page.setViewportSize(WIDE);
        await page.goto('/settings/appearance');
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();

        await settingsNavigation(page).getByRole('link', { name: 'Delete account', exact: true }).click();
        await expect(page).toHaveURL('/settings/delete-account');
        await expect(page).toHaveTitle(`Delete account · ${applicationName}`);
        await expect(page.getByRole('heading', { name: 'Delete account', exact: true })).toBeVisible();
        await expect(
            page.getByText('Permanently delete your account and all of its data.', { exact: true }),
        ).toBeVisible();
        await expect(currentField(page)).toBeVisible();
        await expect(pageButton(page)).toBeVisible();

        const navigation = settingsNavigation(page);
        await expect(navigation.getByRole('link', { name: 'Delete account', exact: true })).toHaveAttribute(
            'aria-current',
            'page',
        );
        for (const name of ['Appearance', 'Profile', 'Password']) {
            await expect(navigation.getByRole('link', { name, exact: true })).not.toHaveAttribute(
                'aria-current',
                'page',
            );
        }

        await expect(currentField(page)).toBeFocused();
    });

    await test.step('US1.2 the page fits each screen and the keyboard confirms the dialog', async () => {
        await expectFitsEachScreen(page);

        await expect(currentField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(pageButton(page)).toBeFocused();
        await page.keyboard.press('Enter');

        await expect(dialog(page)).toHaveAccessibleDescription(CONFIRM_DESCRIPTION);
        const cancel = dialog(page).getByRole('button', { name: 'Cancel' });
        await expect(cancel).toBeFocused();
        await page.keyboard.press('Escape');
        await expect(dialog(page)).toBeHidden();
        await expect(pageButton(page)).toBeFocused();
    });

    const secondContext = await browser.newContext({ baseURL: new URL(page.url()).origin });
    const secondPage = await secondContext.newPage();
    await test.step('US2.1 a second session is signed in before the delete', () => signIn(secondPage, email, PASSWORD));

    await test.step('US2.5 a wrong current password is refused', async () => {
        await confirmDeletion(page, 'Wrong12345');
        await expect(page).toHaveURL('/settings/delete-account');
        await expectFieldError(page, currentField(page), 'The password is incorrect.');
        await expect(currentField(page)).toHaveValue('');
        await expect(page.getByRole('status').filter({ hasText: SUCCESS })).toHaveCount(0);
        await expect(notifications(page).filter({ hasText: FAILURE })).toHaveCount(0);

        // The second session stays signed in.
        await secondPage.goto('/dashboard');
        await expectDashboard(secondPage);
    });

    await test.step('US2.1 the user deletes the account', async () => {
        await confirmDeletion(page, PASSWORD);
        await expect(page).toHaveURL('/login');
        await expect(page.getByRole('status').filter({ hasText: SUCCESS })).toHaveCount(1);

        await secondPage.goto('/dashboard');
        await expect(secondPage).toHaveURL('/login');
        await secondContext.close();

        await page.getByLabel('Email').fill(email);
        await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
        await page.getByRole('button', { name: 'Log in' }).click();
        await expect(page).toHaveURL('/login');
        await expect(page.getByText('These credentials do not match our records.', { exact: true })).toBeVisible();
    });

    await test.step('US2.2 the address gets one confirmation email', async () => {
        const html = await emailTo(request, email, 'Your account has been deleted');
        expect(html).toContain('Hi Ada,');
        expect(html).toContain('All of your data and active sessions have been removed.');
        await expect.poll(() => emailCountTo(request, email, 'Your account has been deleted')).toBe(1);
    });
});
