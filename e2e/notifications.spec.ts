import { expect, test, type Locator, type Page } from '@playwright/test';

import { emailTo } from './mailbox';
import { PASSWORD, WIDE, createAccount, expectFitsEachScreen, newAddress, signOut, signUp } from './support';

const SUCCESS = 'Your notification preferences have been saved.';

const settingsNavigation = (page: Page) => page.getByRole('navigation', { name: 'Settings', exact: true });
const toast = (page: Page) => page.getByRole('region', { name: 'Notifications' });
const checkbox = (page: Page, name: string) => page.getByRole('checkbox', { name, exact: true });
const save = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });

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

test('US1 and US2 a signed-in user manages notification preferences', async ({ page, request }) => {
    test.slow();
    const email = await createAccount(page, request);
    const applicationName = (await page.title()).split(' · ')[1];
    const appUrl = new URL(page.url()).origin;

    await test.step('US1.1 a signed-in user opens the notifications page from settings', async () => {
        await page.setViewportSize(WIDE);
        await page.goto('/settings/appearance');
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();

        const nav = settingsNavigation(page);
        await expect(nav.getByRole('link')).toHaveText([
            'Appearance',
            'Profile',
            'Email',
            'Password',
            'Notifications',
            'Delete account',
        ]);
        await nav.getByRole('link', { name: 'Notifications', exact: true }).click();

        await expect(page).toHaveURL('/settings/notifications');
        await expect(page).toHaveTitle(`Notifications · ${applicationName}`);
        await expect(page.getByRole('heading', { name: 'Notifications', exact: true })).toBeVisible();
        await expect(page.getByText('Choose which optional emails you receive.', { exact: true })).toBeVisible();
        await expect(page.getByText('Security and account emails are always sent.', { exact: true })).toBeVisible();
        await expect(save(page)).toBeVisible();

        await expect(nav.getByRole('link', { name: 'Notifications', exact: true })).toHaveAttribute(
            'aria-current',
            'page',
        );
        await expect(nav.getByRole('link', { name: 'Appearance', exact: true })).not.toHaveAttribute(
            'aria-current',
            'page',
        );

        const boxes = page.getByRole('checkbox');
        await expect(boxes).toHaveCount(3);
        await expect(boxes.nth(0)).toHaveAccessibleName('Marketing');
        await expect(boxes.nth(1)).toHaveAccessibleName('Product updates');
        await expect(boxes.nth(2)).toHaveAccessibleName('Onboarding');

        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
        await expect(checkbox(page, 'Marketing')).toHaveAccessibleDescription('News, offers and announcements.');
        await expect(page.getByText('News, offers and announcements.', { exact: true })).toBeVisible();

        await expect(checkbox(page, 'Product updates')).toBeChecked();
        await expect(checkbox(page, 'Product updates')).toHaveAccessibleDescription('New features and improvements.');
        await expect(page.getByText('New features and improvements.', { exact: true })).toBeVisible();

        await expect(checkbox(page, 'Onboarding')).toBeChecked();
        await expect(checkbox(page, 'Onboarding')).toHaveAccessibleDescription('Guides to help you get started.');
        await expect(page.getByText('Guides to help you get started.', { exact: true })).toBeVisible();

        await expectFitsEachScreen(page);

        await tabTo(page, checkbox(page, 'Marketing'));
        await page.keyboard.press('Tab');
        await expect(checkbox(page, 'Product updates')).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(checkbox(page, 'Onboarding')).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(save(page)).toBeFocused();

        await page.keyboard.press('Shift+Tab');
        await page.keyboard.press('Shift+Tab');
        await page.keyboard.press('Shift+Tab');
        await expect(checkbox(page, 'Marketing')).toBeFocused();
        await page.keyboard.press('Space');
        await expect(checkbox(page, 'Marketing')).toBeChecked();
        await page.keyboard.press('Space');
        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
    });

    await test.step('US1.2 the user turns marketing on and the other two off', async () => {
        await checkbox(page, 'Marketing').check();
        await checkbox(page, 'Product updates').uncheck();
        await checkbox(page, 'Onboarding').uncheck();
        await save(page).click();

        await expect(page).toHaveURL('/settings/notifications');
        await expect(toast(page)).toContainText(SUCCESS);
        await expect(checkbox(page, 'Marketing')).toBeChecked();
        await expect(checkbox(page, 'Product updates')).not.toBeChecked();
        await expect(checkbox(page, 'Onboarding')).not.toBeChecked();

        await page.reload();
        await expect(checkbox(page, 'Marketing')).toBeChecked();
        await expect(checkbox(page, 'Product updates')).not.toBeChecked();
        await expect(checkbox(page, 'Onboarding')).not.toBeChecked();
    });

    await test.step('US1.3 the user changes the preferences back', async () => {
        await checkbox(page, 'Marketing').uncheck();
        await checkbox(page, 'Product updates').check();
        await checkbox(page, 'Onboarding').check();
        await save(page).click();

        await expect(page).toHaveURL('/settings/notifications');
        await expect(toast(page)).toContainText(SUCCESS);
        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
        await expect(checkbox(page, 'Product updates')).toBeChecked();
        await expect(checkbox(page, 'Onboarding')).toBeChecked();

        await page.reload();
        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
        await expect(checkbox(page, 'Product updates')).toBeChecked();
        await expect(checkbox(page, 'Onboarding')).toBeChecked();

        await settingsNavigation(page).getByRole('link', { name: 'Appearance', exact: true }).click();
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();
        await settingsNavigation(page).getByRole('link', { name: 'Notifications', exact: true }).click();
        await expect(page.getByRole('heading', { name: 'Notifications', exact: true })).toBeVisible();
        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
        await expect(checkbox(page, 'Product updates')).toBeChecked();
        await expect(checkbox(page, 'Onboarding')).toBeChecked();
    });

    await test.step('US4.3 a security email arrives with all optional preferences off', async () => {
        await checkbox(page, 'Marketing').uncheck();
        await checkbox(page, 'Product updates').uncheck();
        await checkbox(page, 'Onboarding').uncheck();
        await save(page).click();
        await expect(toast(page)).toContainText(SUCCESS);

        await settingsNavigation(page).getByRole('link', { name: 'Password', exact: true }).click();
        await expect(page.getByRole('heading', { name: 'Password', exact: true })).toBeVisible();
        await page.getByLabel('Current password').fill(PASSWORD);
        await page.getByLabel('New password', { exact: true }).fill('Changed456');
        await page.getByLabel('Confirm password').fill('Changed456');
        await page.getByRole('button', { name: 'Change password' }).click();
        await expect(toast(page)).toContainText('Your password has been changed.');

        const html = await emailTo(request, email, 'Your password was changed');
        expect(html).toContain('Your password was changed');
        expect(html).toContain('Hi Ada,');
    });

    await test.step('US5.1 and US5.2 the email links to the notification settings page', async () => {
        const html = await emailTo(request, email, 'Your password was changed');
        const copyright = `&copy; ${applicationName}. All rights reserved.`;
        const link = `${appUrl}/settings/notifications`;

        expect(html).toContain(copyright);
        expect(html.indexOf('Manage email preferences')).toBeGreaterThan(html.indexOf(copyright));
        expect(html).toContain(`href="${link}"`);

        await page.setContent(html);
        await expect(page.getByRole('link', { name: 'Manage email preferences' })).toHaveAttribute('href', link);
        await page.getByRole('link', { name: 'Manage email preferences' }).click();

        await expect(page).toHaveURL('/settings/notifications');
        await expect(page.getByRole('heading', { name: 'Notifications', exact: true })).toBeVisible();
        await expect(checkbox(page, 'Marketing')).not.toBeChecked();
        await expect(checkbox(page, 'Product updates')).not.toBeChecked();
        await expect(checkbox(page, 'Onboarding')).not.toBeChecked();
    });

    await test.step('US1.5 guests and unverified users cannot open the page', async () => {
        await signOut(page);
        await page.goto('/settings/notifications');
        await expect(page).toHaveURL('/login');

        await signUp(page, newAddress());
        await page.goto('/settings/notifications');
        await expect(page).toHaveURL('/verify-email');
    });
});
