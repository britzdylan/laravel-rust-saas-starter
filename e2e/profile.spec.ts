import { expect, test } from '@playwright/test';

import { WIDE, accountMenu, createAccount, expectFitsEachScreen } from './support';

test('US1 and US2 a signed-in user changes the name', async ({ page, request }) => {
    test.slow();
    const email = await createAccount(page, request);
    const applicationName = (await page.title()).split(' · ')[1];

    const first = () => page.getByLabel('First name');
    const last = () => page.getByLabel('Last name');
    const save = () => page.getByRole('button', { name: 'Save' });
    const settings = () => page.getByRole('navigation', { name: 'Settings', exact: true });
    const notifications = () => page.getByRole('region', { name: 'Notifications' });
    const success = 'Your profile has been saved.';

    await test.step('US1.1 a signed-in user opens the profile page from settings', async () => {
        await page.setViewportSize(WIDE);
        await page.goto('/settings/appearance');
        await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();

        await settings().getByRole('link', { name: 'Profile', exact: true }).click();
        await expect(page).toHaveURL('/settings/profile');
        await expect(page).toHaveTitle(`Profile · ${applicationName}`);
        await expect(page.getByRole('heading', { name: 'Profile', exact: true })).toBeVisible();
        await expect(page.getByText('Update your name and language.', { exact: true })).toBeVisible();

        await expect(first()).toHaveValue('Ada');
        await expect(last()).toHaveValue('Lovelace');
        await expect(page.getByLabel('Language')).toHaveCount(0);
        await expect(save()).toBeVisible();

        const profileLink = settings().getByRole('link', { name: 'Profile', exact: true });
        const appearanceLink = settings().getByRole('link', { name: 'Appearance', exact: true });
        const passwordLink = settings().getByRole('link', { name: 'Password', exact: true });
        await expect(profileLink).toHaveAttribute('aria-current', 'page');
        await expect(appearanceLink).not.toHaveAttribute('aria-current', 'page');
        await expect(passwordLink).not.toHaveAttribute('aria-current', 'page');

        await expect(first()).toBeFocused();
    });

    await test.step('US1.2 the profile page fits each screen and the keyboard moves in order', async () => {
        await expectFitsEachScreen(page);

        await expect(first()).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(last()).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(save()).toBeFocused();
    });

    await test.step('US3.1 a one-language application shows no language field', async () => {
        await expect(page.getByLabel('Language')).toHaveCount(0);
        await expect(page.getByText('Language', { exact: true })).toHaveCount(0);
    });

    await test.step('US2.6 a name longer than 30 characters is refused', async () => {
        await first().fill('a'.repeat(31));
        await save().click();

        await expect(page).toHaveURL('/settings/profile');
        const message = 'The first name field must not be greater than 30 characters.';
        const error = page.getByText(message, { exact: true });

        await expect(first()).toHaveAttribute('aria-invalid', 'true');
        await expect(first()).toHaveAccessibleDescription(message);
        await expect(error).toBeVisible();

        const above = (await first().boundingBox())!;
        expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);

        await expect(accountMenu(page)).toHaveAccessibleName('Account menu Ada');
        await expect(page.getByText(success)).toHaveCount(0);
    });

    await test.step('US2.1 the user saves the new name', async () => {
        await first().fill('Grace');
        await last().fill('Hopper');
        await save().click();

        await expect(page).toHaveURL('/settings/profile');
        await expect(notifications()).toContainText(success);
        await expect(first()).toHaveValue('Grace');
        await expect(last()).toHaveValue('Hopper');

        await expect(accountMenu(page)).toHaveAccessibleName('Account menu Grace');
        await accountMenu(page).click();
        const menu = page.getByRole('menu');
        await expect(menu).toContainText('Grace Hopper');
        await expect(menu).toContainText(email);
        await page.keyboard.press('Escape');

        await page.goto('/dashboard');
        await expect(page.getByRole('heading', { name: 'Hello, Grace' })).toBeVisible();
    });
});
