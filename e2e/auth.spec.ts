import { expect, test, type Locator, type Page } from '@playwright/test';

import { emailCountTo, emailTo } from './mailbox';
import { PASSWORD, expectDashboard, expectFitsEachScreen, newAddress, signOut, signUp, verify } from './support';

const NEW_PASSWORD = 'Changed456';
const WRONG_PASSWORD = 'Wrong12345';
const RESET_SENT = "If that email has an account, we've sent it a password reset link.";
const INVALID_VERIFICATION = 'That verification link has expired or is invalid. Please request a new one.';
const THROTTLED = /^Too many login attempts\. Please try again in \d+ seconds?\.$/;

const emailField = (page: Page) => page.getByLabel('Email');
const passwordField = (page: Page) => page.getByLabel('Password', { exact: true });

async function signIn(page: Page, email: string, password: string): Promise<void> {
    await page.goto('/login');
    await emailField(page).fill(email);
    await passwordField(page).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
    await expectDashboard(page);
}

async function attemptSignIn(page: Page, email: string, password: string): Promise<void> {
    await page.goto('/login');
    await emailField(page).fill(email);
    await passwordField(page).fill(password);
    await page.getByRole('button', { name: 'Log in' }).click();
}

/** Press `Enter`, and give the fields that the sign-in form sends. */
async function sendSignIn(page: Page): Promise<Record<string, unknown>> {
    const sent = page.waitForRequest(
        (request) => request.method() === 'POST' && new URL(request.url()).pathname === '/login',
    );
    await page.keyboard.press('Enter');

    return (await sent).postDataJSON() as Record<string, unknown>;
}

/** The control is marked and described by the error, and the error stands under it. */
async function expectFieldError(page: Page, control: Locator, message: string | RegExp): Promise<void> {
    const error = typeof message === 'string' ? page.getByText(message, { exact: true }) : page.getByText(message);

    await expect(control).toHaveAttribute('aria-invalid', 'true');
    await expect(control).toHaveAccessibleDescription(message);
    await expect(error).toBeVisible();

    const above = (await control.boundingBox())!;
    expect((await error.boundingBox())!.y).toBeGreaterThanOrEqual(above.y + above.height);
}

/** The link behind the button of an email, without opening it. */
async function linkHref(page: Page, email: string, button: string): Promise<string> {
    await page.setContent(email);
    const href = await page.getByRole('link', { name: button }).getAttribute('href');
    expect(href).toBeTruthy();

    return new URL(href!, page.url()).toString();
}

/** Change one character of the link so its signature no longer matches. */
function tamper(url: string): string {
    const parsed = new URL(url);
    const change = (value: string) => value.slice(0, -1) + (value.endsWith('a') ? 'b' : 'a');
    const signature = parsed.searchParams.get('signature');

    if (signature) {
        parsed.searchParams.set('signature', change(signature));
    } else {
        const parts = parsed.pathname.split('/');
        parts[parts.length - 1] = change(parts[parts.length - 1]);
        parsed.pathname = parts.join('/');
    }

    return parsed.toString();
}

test('US1 a visitor can sign up, verify, sign in and reset the password', async ({ page, request }) => {
    test.slow();
    const email = newAddress();
    let resetLink = '';

    await test.step('US1.1 sign up', () => signUp(page, email));

    await test.step('US1.3 the verification notice fits each screen', () => expectFitsEachScreen(page));

    await test.step('US1.1 verify the email address', () => verify(page, request, email));

    await test.step('US1.1 sign out', () => signOut(page));

    await test.step('US1.1 sign in', async () => {
        await signIn(page, email, PASSWORD);
        await signOut(page);
    });

    await test.step('US1.2 the keyboard goes through the sign-in form in order', async () => {
        await page.goto('/login');
        await expect(emailField(page)).toBeFocused();

        const remember = page.getByRole('checkbox', { name: 'Remember me' });
        const order = [
            passwordField(page),
            remember,
            page.getByRole('link', { name: 'Forgot password?' }),
            page.getByRole('button', { name: 'Log in' }),
        ];

        for (const next of order) {
            await page.keyboard.press('Tab');
            await expect(next).toBeFocused();
        }

        await expect(remember).not.toBeChecked();
        await page.getByText('Remember me', { exact: true }).click();
        await expect(remember).toBeChecked();
    });

    for (const remembered of [false, true]) {
        await test.step(`US1.2 sign in with the keyboard, "Remember me" ${remembered ? 'on' : 'off'}`, async () => {
            await page.goto('/login');
            await expect(emailField(page)).toBeFocused();
            await page.keyboard.type(email);
            await page.keyboard.press('Tab');
            await page.keyboard.type(PASSWORD);

            if (remembered) {
                const remember = page.getByRole('checkbox', { name: 'Remember me' });
                await page.keyboard.press('Tab');
                await page.keyboard.press('Space');
                await expect(remember).toBeChecked();
                await page.keyboard.press('Shift+Tab');
                await expect(passwordField(page)).toBeFocused();
            }

            const body = await sendSignIn(page);
            expect(body).toMatchObject({ email });

            if (remembered) {
                expect(body.remember).toBe('true');
            } else {
                expect(body).not.toHaveProperty('remember');
            }

            await expectDashboard(page);
            await signOut(page);
        });
    }

    await test.step('US1.5 a wrong password', async () => {
        await page.goto('/login');
        await emailField(page).fill(email);
        await passwordField(page).fill(WRONG_PASSWORD);
        await page.getByRole('button', { name: 'Log in' }).click();

        await expectFieldError(page, emailField(page), 'These credentials do not match our records.');
        await expect(page).toHaveURL('/login');
        await expect(passwordField(page)).toHaveValue('');

        await page.goto('/dashboard');
        await expect(page).toHaveURL('/login');
    });

    await test.step('US1.10 too many sign-ins with a wrong password', async () => {
        const throttled = newAddress();

        for (let attempt = 1; attempt <= 5; attempt++) {
            await attemptSignIn(page, throttled, WRONG_PASSWORD);
            await expect(page).toHaveURL('/login');
            await expectFieldError(page, emailField(page), 'These credentials do not match our records.');
            await expect(passwordField(page)).toHaveValue('');
        }

        await attemptSignIn(page, throttled, WRONG_PASSWORD);
        await expect(page).toHaveURL('/login');
        await expectFieldError(page, emailField(page), THROTTLED);
        await expect(passwordField(page)).toHaveValue('');

        const error = page.getByText(THROTTLED);
        const seconds = Number(/in (\d+)/.exec((await error.textContent())!)?.[1]);
        expect(seconds).toBeGreaterThanOrEqual(1);
        expect(seconds).toBeLessThanOrEqual(60);

        await page.goto('/dashboard');
        await expect(page).toHaveURL('/login');
    });

    await test.step('US1.6 sign up with a taken email', async () => {
        const confirmation = page.getByLabel('Confirm password');
        await page.goto('/register');
        await page.getByLabel('First name').fill('Ada');
        await page.getByLabel('Last name').fill('Lovelace');
        await emailField(page).fill(email);
        await passwordField(page).fill(PASSWORD);
        await confirmation.fill(PASSWORD);
        await page.getByRole('button', { name: 'Create account' }).click();

        await expect(page).toHaveURL('/register');
        await expectFieldError(page, emailField(page), 'The email has already been taken.');
        await expect(passwordField(page)).not.toHaveAttribute('aria-invalid');
        await expect(confirmation).not.toHaveAttribute('aria-invalid');
        await expect(passwordField(page)).toHaveValue('');
        await expect(confirmation).toHaveValue('');

        // A new account is signed in at once, so the visitor has none.
        await page.goto('/verify-email');
        await expect(page).toHaveURL('/login');

        await page.waitForTimeout(1_000);
        expect(await emailCountTo(request, email, 'Verify your email address')).toBe(1);
    });

    await test.step('US1.9 sign up with two different passwords', async () => {
        const address = newAddress();
        const confirmation = page.getByLabel('Confirm password');
        await page.goto('/register');
        await page.getByLabel('First name').fill('Ada');
        await page.getByLabel('Last name').fill('Lovelace');
        await emailField(page).fill(address);
        await passwordField(page).fill(PASSWORD);
        await confirmation.fill('Different123');
        await page.getByRole('button', { name: 'Create account' }).click();

        await expect(page).toHaveURL('/register');
        await expectFieldError(page, passwordField(page), 'The password field confirmation does not match.');
        await expect(emailField(page)).not.toHaveAttribute('aria-invalid');
        await expect(passwordField(page)).toHaveValue('');
        await expect(confirmation).toHaveValue('');

        await page.goto('/verify-email');
        await expect(page).toHaveURL('/login');

        await page.waitForTimeout(1_000);
        expect(await emailCountTo(request, address, 'Verify your email address')).toBe(0);
    });

    await test.step('US1.13 ask for a reset link for an address that has no account', async () => {
        const address = newAddress();
        await page.goto('/forgot-password');
        await emailField(page).fill(address);
        await page.getByRole('button', { name: 'Send reset link' }).click();

        await expect(page).toHaveURL('/forgot-password');
        await expect(page.getByRole('status').filter({ hasText: RESET_SENT })).toHaveCount(1);
        await expect(emailField(page)).not.toHaveAttribute('aria-invalid');

        await page.waitForTimeout(1_000);
        expect(await emailCountTo(request, address, 'Reset your password')).toBe(0);
    });

    await test.step('US1.1 ask for a reset link', async () => {
        await page.goto('/login');
        await page.getByRole('link', { name: 'Forgot password?' }).click();
        // The sign-in page has an email field too, so wait until this page is here.
        await expect(page.getByRole('heading', { name: 'Forgot your password?' })).toBeVisible();
        await emailField(page).fill(email);
        await page.getByRole('button', { name: 'Send reset link' }).click();
        await expect(page.getByText(RESET_SENT)).toBeVisible();

        const message = await emailTo(request, email, 'Reset your password');
        resetLink = await linkHref(page, message, 'Reset password');
        await page.goto(resetLink);
        await expect(page.getByRole('heading', { name: 'Choose a new password' })).toBeVisible();
    });

    await test.step('US1.3 the form of a working reset link fits each screen', () => expectFitsEachScreen(page));

    await test.step('US1.1 set a new password', async () => {
        await page.getByLabel('New password').fill(NEW_PASSWORD);
        await page.getByLabel('Confirm password').fill(NEW_PASSWORD);
        await page.getByRole('button', { name: 'Reset password' }).click();
        await expect(page).toHaveURL('/login');
        await expect(page.getByRole('status').filter({ hasText: 'Your password has been reset.' })).toHaveCount(1);
    });

    await test.step('US1.14 use a reset link a second time', async () => {
        await page.goto(resetLink);
        await expect(page).toHaveURL(resetLink);
        await expect(page.getByRole('heading', { name: 'This link has expired' })).toBeVisible();
        await expect(
            page.getByText('Reset links work once and expire after an hour. Request a new one to continue.', {
                exact: true,
            }),
        ).toBeVisible();
        await expect(page.getByRole('link', { name: 'Request a new link' })).toHaveAttribute(
            'href',
            /\/forgot-password$/,
        );
        await expect(page.getByRole('heading', { name: 'Choose a new password' })).toHaveCount(0);
        await expect(page.locator('input[type="password"]')).toHaveCount(0);
    });

    await test.step('US1.1 sign in with the new password', () => signIn(page, email, NEW_PASSWORD));

    const unverifiedEmail = newAddress();

    await test.step('US1.11 open the dashboard before the email address is verified', async () => {
        await signOut(page);

        await signUp(page, unverifiedEmail);
        await expect(page).toHaveURL('/verify-email');

        await page.goto('/dashboard');
        await expect(page).toHaveURL('/verify-email');
        await expect(page.getByRole('heading', { name: 'Check your inbox' })).toBeVisible();
        await expect(
            page.getByText(
                `We sent a verification link to ${unverifiedEmail}. Open it to finish setting up your account.`,
                {
                    exact: true,
                },
            ),
        ).toBeVisible();
        await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toHaveCount(0);
        await expect(page.getByRole('status')).toHaveCount(0);
    });

    await test.step('US1.12 open a changed verification link', async () => {
        const message = await emailTo(request, unverifiedEmail, 'Verify your email address');
        const changed = tamper(await linkHref(page, message, 'Verify email address'));
        await page.goto(changed);

        await expect(page).toHaveURL('/verify-email');
        await expect(page.getByRole('heading', { name: 'Check your inbox' })).toBeVisible();
        await expect(page.getByRole('status').filter({ hasText: INVALID_VERIFICATION })).toHaveCount(1);
        await expect(
            page.getByText(
                `We sent a verification link to ${unverifiedEmail}. Open it to finish setting up your account.`,
                {
                    exact: true,
                },
            ),
        ).toBeVisible();
        await expect(page.getByRole('heading', { name: 'Hello, Ada' })).toHaveCount(0);
        await expect(page.getByText('403', { exact: true })).toHaveCount(0);

        await page.goto('/dashboard');
        await expect(page).toHaveURL('/verify-email');
    });
});
