import { expect, test, type Locator } from '@playwright/test';

import { WIDE, accountMenu, createAccount, expectFitsEachScreen } from './support';

/** A valid 1×1 JPEG image (starts with FF D8 FF E0 and ends with FF D9). */
const JPEG = Buffer.concat([
    Buffer.from(
        '/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=',
        'base64',
    ),
    Buffer.from([0xff, 0xd9]),
]);

/** A valid 1×1 PNG image. */
const PNG = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
    'base64',
);

function paddedPng(totalBytes: number): Buffer {
    const out = Buffer.alloc(totalBytes);
    PNG.copy(out);
    return out;
}

async function expectLoadedImage(image: Locator): Promise<string> {
    await expect(image).toBeVisible();
    await expect
        .poll(async () =>
            image.evaluate((el) => {
                const img = el as HTMLImageElement;
                return img.complete && img.naturalWidth > 0;
            }),
        )
        .toBe(true);
    const src = await image.getAttribute('src');
    expect(src).toMatch(/^\/users\/\d+\/avatar\?v=/);
    return src!;
}

test('US1–US7 a signed-in user manages the avatar', async ({ page, request }) => {
    test.slow();
    await createAccount(page, request);
    await page.setViewportSize(WIDE);

    const fileInput = () => page.getByLabel('Profile picture');
    const save = () => page.getByRole('button', { name: 'Save' });
    const upload = () => page.getByRole('button', { name: 'Upload avatar' });
    const remove = () => page.getByRole('button', { name: 'Remove avatar' });
    const notifications = () => page.getByRole('region', { name: 'Notifications' });
    const previewImg = () => page.getByRole('img', { name: 'Profile picture' });
    const menuImg = () => accountMenu(page).locator('img');
    const main = () => page.locator('main');

    let jpegSrc = '';

    await test.step('US4.2 a user without an avatar sees initials AL on dashboard and profile', async () => {
        await expect(accountMenu(page)).toHaveAccessibleName('Account menu Ada');
        await expect(accountMenu(page)).toContainText('AL');
        await expect(menuImg()).toHaveCount(0);

        await page.goto('/settings/profile');
        await expect(page).toHaveURL('/settings/profile');
        await expect(page.getByRole('heading', { name: 'Profile', exact: true })).toBeVisible();
        await expect(page.getByRole('heading', { name: 'Avatar', exact: true })).toBeVisible();
        await expect(page.getByText('JPEG or PNG, up to 1 MB.', { exact: true })).toBeVisible();

        await expect(previewImg()).toHaveCount(0);
        await expect(main()).toContainText('AL');
        await expect(accountMenu(page)).toContainText('AL');
        await expect(menuImg()).toHaveCount(0);
        await expect(remove()).toHaveCount(0);
    });

    await test.step('US6.2 a text file named fake.jpg is rejected with a field error', async () => {
        const message = 'The avatar field must be a file of type: jpg, png.';
        await fileInput().setInputFiles({
            name: 'fake.jpg',
            mimeType: 'image/jpeg',
            buffer: Buffer.from('not an image'),
        });
        await upload().click();

        await expect(page).toHaveURL('/settings/profile');
        const error = page.getByText(message, { exact: true });
        await expect(fileInput()).toHaveAttribute('aria-invalid', 'true');
        await expect(fileInput()).toHaveAccessibleDescription(message);
        await expect(error).toBeVisible();

        const above = (await fileInput().boundingBox())!;
        expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
        await expect(page.getByText('Your avatar has been updated.')).toHaveCount(0);
    });

    await test.step('US5.2 and US5.3 a 1,025 KB file is rejected with a field error', async () => {
        const message = 'The avatar field must not be greater than 1024 kilobytes.';
        await fileInput().setInputFiles({
            name: 'big.png',
            mimeType: 'image/png',
            buffer: paddedPng(1_049_600),
        });
        await upload().click();

        await expect(page).toHaveURL('/settings/profile');
        const error = page.getByText(message, { exact: true });
        await expect(fileInput()).toHaveAttribute('aria-invalid', 'true');
        await expect(fileInput()).toHaveAccessibleDescription(message);
        await expect(error).toBeVisible();

        const above = (await fileInput().boundingBox())!;
        expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
        await expect(page.getByText('Your avatar has been updated.')).toHaveCount(0);
    });

    await test.step('US1.1 uploading a valid JPEG shows the image in preview and header and persists on reload', async () => {
        await fileInput().setInputFiles({
            name: 'photo.jpg',
            mimeType: 'image/jpeg',
            buffer: JPEG,
        });
        await fileInput().focus();
        await page.keyboard.press('Tab');
        await expect(upload()).toBeFocused();
        await page.keyboard.press('Enter');

        await expect(page).toHaveURL('/settings/profile');
        await expect(notifications()).toContainText('Your avatar has been updated.');

        jpegSrc = await expectLoadedImage(previewImg());
        await expect(accountMenu(page)).toHaveAccessibleName('Account menu Ada');
        const menuSrc = await expectLoadedImage(menuImg());
        expect(menuSrc).toBe(jpegSrc);
        await expect(remove()).toBeVisible();

        await page.reload();
        await expect(page.getByRole('heading', { name: 'Avatar', exact: true })).toBeVisible();
        expect(await expectLoadedImage(previewImg())).toBe(jpegSrc);
        expect(await expectLoadedImage(menuImg())).toBe(jpegSrc);
    });

    await test.step('US1.2 the avatar section fits each screen and keyboard moves in order', async () => {
        await expectFitsEachScreen(page);

        await save().focus();
        await page.keyboard.press('Tab');
        await expect(fileInput()).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(upload()).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(remove()).toBeFocused();
    });

    await test.step('US2.1 and US3.1 uploading a valid PNG replaces the JPEG with a new image URL', async () => {
        await fileInput().setInputFiles({
            name: 'photo.png',
            mimeType: 'image/png',
            buffer: PNG,
        });
        await upload().click();

        await expect(page).toHaveURL('/settings/profile');
        await expect(notifications()).toContainText('Your avatar has been updated.');

        await expect.poll(async () => previewImg().getAttribute('src')).not.toBe(jpegSrc);
        const pngSrc = await expectLoadedImage(previewImg());
        expect(pngSrc).not.toBe(jpegSrc);
        const menuSrc = await expectLoadedImage(menuImg());
        expect(menuSrc).toBe(pngSrc);
    });

    await test.step('US4.1 removing the avatar deletes it and shows initials AL again', async () => {
        await upload().focus();
        await page.keyboard.press('Tab');
        await expect(remove()).toBeFocused();
        await page.keyboard.press('Space');

        await expect(page).toHaveURL('/settings/profile');
        await expect(notifications()).toContainText('Your avatar has been removed.');
        await expect(remove()).toHaveCount(0);
        await expect(previewImg()).toHaveCount(0);
        await expect(menuImg()).toHaveCount(0);
        await expect(main()).toContainText('AL');
        await expect(accountMenu(page)).toContainText('AL');
    });
});
