import { Link, router, usePage } from '@inertiajs/react';
import { BellIcon } from 'lucide-react';
import { useState } from 'react';

import { useTranslation } from '../lang';
import type { InboxNotification, SharedProps } from '../types';
import { Button } from './ui/button';
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from './ui/popover';

function csrfToken(): string {
    return decodeURIComponent(document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]*)/)?.[1] ?? '');
}

export default function NotificationBell() {
    const { unread_count } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const [items, setItems] = useState<InboxNotification[]>([]);
    const [loading, setLoading] = useState(false);
    const [failed, setFailed] = useState(false);

    async function load() {
        setItems([]);
        setLoading(true);
        setFailed(false);

        try {
            const res = await fetch('/api/notifications', { credentials: 'same-origin' });
            if (!res.ok) {
                throw new Error('Failed to load notifications');
            }
            const body = (await res.json()) as { data: { notifications: InboxNotification[] } };
            setItems(body.data.notifications);
        } catch {
            setFailed(true);
        } finally {
            setLoading(false);
        }
    }

    async function markRead(id: number, keepalive: boolean) {
        const res = await fetch(`/api/notifications/${id}/read`, {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'X-XSRF-TOKEN': csrfToken() },
            ...(keepalive ? { keepalive: true } : {}),
        });
        if (!res.ok) {
            return;
        }
        setItems((current) => current.filter((item) => item.id !== id));
        router.reload({ only: ['unread_count'] });
    }

    async function markAll() {
        const res = await fetch('/api/notifications/read-all', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'X-XSRF-TOKEN': csrfToken() },
        });
        if (!res.ok) {
            return;
        }
        setItems([]);
        router.reload({ only: ['unread_count'] });
    }

    return (
        <Popover onOpenChange={(open) => void (open && load())}>
            <PopoverTrigger
                render={
                    <Button
                        variant="ghost"
                        size="icon"
                        className="h-8 w-auto gap-1 px-2"
                        aria-label={t('Notifications')}
                    />
                }
            >
                <BellIcon />
                <span aria-hidden="true" className="text-xs font-medium tabular-nums">
                    {unread_count}
                </span>
            </PopoverTrigger>

            <PopoverContent
                align="end"
                className="max-h-[min(30rem,calc(100vh-4rem))] w-[min(20rem,calc(100vw-2rem))] overflow-y-auto"
            >
                <PopoverTitle>{t('Notifications')}</PopoverTitle>
                <Button type="button" variant="outline" disabled={items.length === 0} onClick={() => void markAll()}>
                    {t('Mark all as read')}
                </Button>

                {loading ? null : failed ? (
                    <p role="alert">{t('We could not load this.')}</p>
                ) : items.length === 0 ? (
                    <p>{t('You have no unread notifications.')}</p>
                ) : (
                    <ul className="flex flex-col gap-2.5">
                        {items.map((item) => (
                            <li key={item.id} className="flex flex-col items-start gap-1 border-t pt-2.5">
                                <Link
                                    href={item.url}
                                    className="font-medium hover:underline"
                                    onClick={() => void markRead(item.id, true)}
                                >
                                    {item.title}
                                </Link>
                                <p className="text-muted-foreground">{item.body}</p>
                                <span className="text-xs text-muted-foreground">{item.created_at}</span>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => void markRead(item.id, false)}
                                >
                                    {t('Mark as read')}
                                </Button>
                            </li>
                        ))}
                    </ul>
                )}
            </PopoverContent>
        </Popover>
    );
}
