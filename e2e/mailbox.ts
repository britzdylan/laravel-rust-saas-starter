import { expect, type APIRequestContext } from '@playwright/test';

const MAILPIT = `http://127.0.0.1:${process.env.MAILPIT_UI_PORT ?? '8025'}/api/v1`;

/** The HTML of the email that Mailpit got. The queue sends the email, so it can come late. */
export async function emailTo(request: APIRequestContext, address: string, subject: string): Promise<string> {
    let id = '';

    await expect
        .poll(
            async () => {
                const search = await request.get(`${MAILPIT}/search`, {
                    params: { query: `to:"${address}" subject:"${subject}"` },
                });
                const { messages } = (await search.json()) as { messages: { ID: string }[] };
                id = messages[0]?.ID ?? '';

                return id;
            },
            { message: `no email "${subject}" to ${address}`, timeout: 30_000 },
        )
        .not.toBe('');

    const message = await request.get(`${MAILPIT}/message/${id}`);

    return ((await message.json()) as { HTML: string }).HTML;
}

/** How many emails with this subject Mailpit has for the address. */
export async function emailCountTo(request: APIRequestContext, address: string, subject: string): Promise<number> {
    const search = await request.get(`${MAILPIT}/search`, {
        params: { query: `to:"${address}" subject:"${subject}"` },
    });
    const { messages } = (await search.json()) as { messages: unknown[] };

    return messages.length;
}

/** The HTML of every email with this subject that Mailpit has for the address, once at least `min` arrive. */
export async function emailsTo(
    request: APIRequestContext,
    address: string,
    subject: string,
    min = 1,
): Promise<string[]> {
    let ids: string[] = [];

    await expect
        .poll(
            async () => {
                const search = await request.get(`${MAILPIT}/search`, {
                    params: { query: `to:"${address}" subject:"${subject}"` },
                });
                const { messages } = (await search.json()) as { messages: { ID: string }[] };
                ids = messages.map((message) => message.ID);

                return ids.length;
            },
            { message: `fewer than ${min} emails "${subject}" to ${address}`, timeout: 30_000 },
        )
        .toBeGreaterThanOrEqual(min);

    const bodies: string[] = [];
    for (const id of ids) {
        const message = await request.get(`${MAILPIT}/message/${id}`);
        bodies.push(((await message.json()) as { HTML: string }).HTML);
    }

    return bodies;
}
