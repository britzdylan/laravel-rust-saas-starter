import { expect, test, type Locator, type Page } from '@playwright/test';

import { emailTo, emailsTo } from './mailbox';
import {
    PASSWORD,
    WIDE,
    createAccount,
    expectDashboard,
    expectFitsEachScreen,
    follow,
    newAddress,
    signOut,
} from './support';

const REQUESTED = 'We sent a confirmation link to your new email address.';
const RESENT = 'We sent a new confirmation link to your new email address.';
const CANCELLED = 'Your email change request has been cancelled.';
const CHANGED = 'Your email address has been changed.';
const INVALID_LINK = 'That email change link has expired or is invalid. Please request a new one.';

const settingsNavigation = (page: Page) => page.getByRole('navigation', { name: 'Settings', exact: true });
const newEmailField = (page: Page) => page.getByLabel('New email');
const currentPasswordField = (page: Page) => page.getByLabel('Current password');
const submitButton = (page: Page) => page.getByRole('button', { name: 'Request email change' });
const resendButton = (page: Page) => page.getByRole('button', { name: 'Resend confirmation' });
const cancelButton = (page: Page) => page.getByRole('button', { name: 'Cancel request' });
const notifications = (page: Page) => page.getByRole('region', { name: 'Notifications' });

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

async function submitRequest(page: Page, email: string, password: string): Promise<void> {
    await newEmailField(page).fill(email);
    await currentPasswordField(page).fill(password);
    await submitButton(page).click();
}

test('US1, US2, and US3 a signed-in user changes the email address', async ({ page, request }) => {
    test.slow();
    const email = await createAccount(page, request);
    const applicationName = (await page.title()).split(' · ')[1];
    const pendingEmail = newAddress();
    const confirmedEmail = newAddress();
    let firstEmailHtml = '';
    let resentEmailHtml = '';

    await test.step('US1.1 a signed-in user opens the email settings page from settings', async () => {
        await page.setViewportSize(WIDE);
        await page.goto('/settings/appearance');
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();

        await settingsNavigation(page).getByRole('link', { name: 'Email', exact: true }).click();
        await expect(page).toHaveURL('/settings/email');
        await expect(page).toHaveTitle(`Email · ${applicationName}`);
        await expect(page.getByRole('heading', { name: 'Email', exact: true })).toBeVisible();
        await expect(
            page.getByText(
                'Change your email address. Your current address stays active until you confirm the new one.',
                {
                    exact: true,
                },
            ),
        ).toBeVisible();

        await expect(page.getByText(`Current email: ${email}`, { exact: true })).toBeVisible();
        await expect(newEmailField(page)).toBeVisible();
        await expect(currentPasswordField(page)).toBeVisible();
        await expect(submitButton(page)).toBeVisible();

        await expect(page.getByText(/Pending email:/)).toHaveCount(0);
        await expect(resendButton(page)).toHaveCount(0);
        await expect(cancelButton(page)).toHaveCount(0);

        const navigation = settingsNavigation(page);
        await expect(navigation.getByRole('link', { name: 'Email', exact: true })).toHaveAttribute(
            'aria-current',
            'page',
        );
        await expect(navigation.getByRole('link', { name: 'Appearance', exact: true })).not.toHaveAttribute(
            'aria-current',
            'page',
        );

        await expect(newEmailField(page)).toBeFocused();
    });

    await test.step('US1.2 the email page fits each screen and the keyboard moves in order', async () => {
        await expectFitsEachScreen(page);

        await expect(newEmailField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(currentPasswordField(page)).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(submitButton(page)).toBeFocused();
    });

    await test.step('US2.4 requesting the current email is refused', async () => {
        await submitRequest(page, email, PASSWORD);
        await expect(page).toHaveURL('/settings/email');
        await expectFieldError(
            page,
            newEmailField(page),
            'The new email address must be different from your current email address.',
        );
        await expect(page.getByText(/Pending email:/)).toHaveCount(0);
    });

    await test.step('US2.6 a wrong current password is refused', async () => {
        await submitRequest(page, pendingEmail, 'Wrong12345');
        await expect(page).toHaveURL('/settings/email');
        await expectFieldError(page, currentPasswordField(page), 'The password is incorrect.');
        await expect(currentPasswordField(page)).toHaveValue('');
        await expect(page.getByText(/Pending email:/)).toHaveCount(0);
    });

    await test.step('US2.1 requesting an email change shows the toast and pending notice', async () => {
        await submitRequest(page, pendingEmail.toUpperCase(), PASSWORD);
        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(REQUESTED);
        await expect(page.getByText(`Current email: ${email}`, { exact: true })).toBeVisible();
        await expect(page.getByText(`Pending email: ${pendingEmail}`, { exact: true })).toBeVisible();
        await expect(resendButton(page)).toBeVisible();
        await expect(cancelButton(page)).toBeVisible();
    });

    await test.step('US2.2 both confirmation and notice emails arrive in Mailpit', async () => {
        firstEmailHtml = await emailTo(request, pendingEmail, 'Confirm your new email address');
        expect(firstEmailHtml).toContain('120');

        const notice = await emailTo(request, email, 'Email change requested');
        expect(notice).toContain(pendingEmail);
    });

    await test.step('US3.2 resending queues a new confirmation email', async () => {
        await resendButton(page).click();
        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(RESENT);
        const allEmails = await emailsTo(request, pendingEmail, 'Confirm your new email address', 2);
        expect(allEmails).toHaveLength(2);
        const second = allEmails.find((html) => html !== firstEmailHtml);
        expect(second).toBeTruthy();
        resentEmailHtml = second!;
    });

    await test.step('US3.3 cancelling removes the pending notice and invalidates the link', async () => {
        await cancelButton(page).click();
        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(CANCELLED);
        await expect(page.getByText(/Pending email:/)).toHaveCount(0);
        await expect(resendButton(page)).toHaveCount(0);
        await expect(cancelButton(page)).toHaveCount(0);

        await follow(page, resentEmailHtml, 'Confirm email address');
        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(INVALID_LINK);
        await expect(page.getByText(`Current email: ${email}`, { exact: true })).toBeVisible();
    });

    await test.step('US3.1 confirming changes the email and updates sign-in', async () => {
        await submitRequest(page, confirmedEmail, PASSWORD);
        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(REQUESTED);
        await expect(page.getByText(`Pending email: ${confirmedEmail}`, { exact: true })).toBeVisible();

        const confirmationHtml = await emailTo(request, confirmedEmail, 'Confirm your new email address');
        await follow(page, confirmationHtml, 'Confirm email address');

        await expect(page).toHaveURL('/settings/email');
        await expect(notifications(page)).toContainText(CHANGED);
        await expect(page.getByText(`Current email: ${confirmedEmail}`, { exact: true })).toBeVisible();
        await expect(page.getByText(/Pending email:/)).toHaveCount(0);

        await signOut(page);
        await signIn(page, confirmedEmail, PASSWORD);
        await signOut(page);

        await page.goto('/login');
        await page.getByLabel('Email').fill(email);
        await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
        await page.getByRole('button', { name: 'Log in' }).click();
        await expect(page).toHaveURL('/login');
        await expect(page.getByText('These credentials do not match our records.', { exact: true })).toBeVisible();
    });
});
