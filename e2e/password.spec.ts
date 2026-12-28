import { expect, test, type Locator, type Page } from '@playwright/test';

import { emailCountTo, emailTo } from './mailbox';
import { PASSWORD, createAccount, expectDashboard, expectFitsEachScreen, signOut } from './support';

const NEW_PASSWORD = 'Changed456';
const SUCCESS = 'Your password has been changed.';

const currentField = (page: Page) => page.getByLabel('Current password');
const newField = (page: Page) => page.getByLabel('New password');
const confirmField = (page: Page) => page.getByLabel('Confirm password');
const submitButton = (page: Page) => page.getByRole('button', { name: 'Change password' });
const settingsNavigation = (page: Page) => page.getByRole('navigation', { name: 'Settings', exact: true });
const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

async function signIn(page: Page, email: string, password: string): Promise<void> {
    await page.goto('/login');
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
    await expectDashboard(page);
}

async function expectFieldError(page: Page, control: Locator, message: string): Promise<void> {
    const error = page.getByText(message, { exact: true });

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

async function fillPasswordForm(page: Page, current: string, next: string, confirmation: string): Promise<void> {
    await currentField(page).fill(current);
    await newField(page).fill(next);
    await confirmField(page).fill(confirmation);
    await submitButton(page).click();
}

async function expectPasswordFieldsEmpty(page: Page): Promise<void> {
    await expect(currentField(page)).toHaveValue('');
    await expect(newField(page)).toHaveValue('');
    await expect(confirmField(page)).toHaveValue('');
}

test('US1 and US2 a signed-in user changes the password', async ({ page, request, browser }) => {
    test.slow();
    const email = await createAccount(page, request);
    const applicationName = (await page.title()).split(' · ')[1];

    await test.step('US1.1 a signed-in user opens the password page from settings', async () => {
        await page.setViewportSize({ width: 1280, height: 800 });
        await page.goto('/settings/appearance');
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();

        await settingsNavigation(page).getByRole('link', { name: 'Password', exact: true }).click();
        await expect(page).toHaveURL('/settings/password');
        await expect(page).toHaveTitle(`Password · ${applicationName}`);
        await expect(page.getByRole('heading', { name: 'Password', exact: true })).toBeVisible();
        await expect(page.getByText('Your other sessions will be signed out.', { exact: true })).toBeVisible();

        await expect(currentField(page)).toBeVisible();
        await expect(newField(page)).toBeVisible();
        await expect(confirmField(page)).toBeVisible();
        await expect(submitButton(page)).toBeVisible();

        const passwordLink = settingsNavigation(page).getByRole('link', { name: 'Password', exact: true });
        const appearanceLink = settingsNavigation(page).getByRole('link', { name: 'Appearance', exact: true });
        await expect(passwordLink).toHaveAttribute('aria-current', 'page');
        await expect(appearanceLink).not.toHaveAttribute('aria-current', 'page');

        await expect(currentField(page)).toBeFocused();
    });

    await test.step('US1.2 the password page fits each screen and the keyboard moves in order', async () => {
        await expectFitsEachScreen(page);

        await expect(currentField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(newField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(confirmField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(submitButton(page)).toBeFocused();
    });

    const secondContext = await browser.newContext({ baseURL: new URL(page.url()).origin });
    const secondPage = await secondContext.newPage();

    await test.step('US2.2 a second session is signed in before the change', () => signIn(secondPage, email, PASSWORD));

    await test.step('US2.5 a wrong current password is refused', async () => {
        await fillPasswordForm(page, 'Wrong12345', NEW_PASSWORD, NEW_PASSWORD);
        await expect(page).toHaveURL('/settings/password');
        await expectFieldError(page, currentField(page), 'The password is incorrect.');
        await expectPasswordFieldsEmpty(page);
        await expect(page.getByText(SUCCESS)).toHaveCount(0);

        // The second session stays signed in.
        await secondPage.goto('/dashboard');
        await expectDashboard(secondPage);
    });

    await test.step('US2.6 a mismatched confirmation is refused', async () => {
        await fillPasswordForm(page, PASSWORD, NEW_PASSWORD, 'Changed457');
        await expect(page).toHaveURL('/settings/password');
        await expectFieldError(page, newField(page), 'The password field confirmation does not match.');
        await expectPasswordFieldsEmpty(page);
        await expect(page.getByText(SUCCESS)).toHaveCount(0);
    });

    await test.step('US2.7 a weak new password is refused', async () => {
        await fillPasswordForm(page, PASSWORD, 'Secretabc', 'Secretabc');
        await expect(page).toHaveURL('/settings/password');
        await expectFieldError(page, newField(page), 'The password field must contain at least one number.');
        await expectPasswordFieldsEmpty(page);
        await expect(page.getByText(SUCCESS)).toHaveCount(0);
    });

    await test.step('US2.1 the user changes the password', async () => {
        await fillPasswordForm(page, PASSWORD, NEW_PASSWORD, NEW_PASSWORD);
        await expect(page).toHaveURL('/settings/password');
        await expect(notifications(page)).toContainText(SUCCESS);
        await expectPasswordFieldsEmpty(page);
    });

    await test.step('US2.3 the address gets one email about the change', async () => {
        const html = await emailTo(request, email, 'Your password was changed');
        expect(html).toContain('Your password was changed');
        expect(html).toContain('Hi Ada,');
        await expect.poll(() => emailCountTo(request, email, 'Your password was changed')).toBe(1);
    });

    await test.step('US2.1 and US2.2 the user stays signed in and the second session is signed out', async () => {
        await page.goto('/dashboard');
        await expectDashboard(page);

        await secondPage.goto('/dashboard');
        await expect(secondPage).toHaveURL('/login');
        await secondContext.close();
    });

    await test.step('US2.1 the new password signs in and the old password does not', async () => {
        await page.goto('/dashboard');
        await signOut(page);
        await signIn(page, email, NEW_PASSWORD);
        await signOut(page);

        await page.goto('/login');
        await page.getByLabel('Email').fill(email);
        await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
        await page.getByRole('button', { name: 'Log in' }).click();
        await expect(page).toHaveURL('/login');
        await expect(page.getByText('These credentials do not match our records.', { exact: true })).toBeVisible();
    });
});
