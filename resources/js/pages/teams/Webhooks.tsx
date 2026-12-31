import { Form, Link, usePage } from '@inertiajs/react';
import { useId } from 'react';

import Checkbox from '../../components/Checkbox';
import Input from '../../components/Input';
import { Button, buttonVariants } from '../../components/ui/button';
import { FieldError, FieldLegend, FieldSet } from '../../components/ui/field';
import { Separator } from '../../components/ui/separator';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';
import type { SharedProps, WebhookEndpoint } from '../../types';

interface Props {
    endpoints: WebhookEndpoint[];
    available_events: string[];
}

export default function Webhooks({ endpoints, available_events }: Props) {
    const { current_team } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const eventsId = useId();
    const eventsErrorId = `${eventsId}-error`;

    if (!current_team) {
        return null;
    }

    return (
        <AppLayout title={t('Webhooks')}>
            <section className="flex flex-col gap-4">
                <h2 className="text-base font-semibold">{t('Add webhook')}</h2>
                <Form
                    action={`/teams/${current_team.id}/webhooks`}
                    method="post"
                    resetOnSuccess
                    className="flex flex-col gap-4"
                >
                    {({ errors, processing }) => (
                        <>
                            <Input label={t('URL')} name="url" type="url" required error={errors.url} />
                            <FieldSet
                                aria-invalid={errors.events ? true : undefined}
                                aria-describedby={errors.events ? eventsErrorId : undefined}
                            >
                                <FieldLegend variant="label">{t('Events')}</FieldLegend>
                                {available_events.map((event) => (
                                    <Checkbox key={event} label={event} name="events[]" value={event} defaultChecked />
                                ))}
                            </FieldSet>
                            {errors.events && <FieldError id={eventsErrorId}>{errors.events}</FieldError>}
                            <Checkbox label={t('Enabled')} name="enabled" value="1" defaultChecked />
                            <Button type="submit" disabled={processing}>
                                {t('Add webhook')}
                            </Button>
                        </>
                    )}
                </Form>
            </section>

            <Separator />

            {endpoints.length > 0 && (
                <ul className="flex flex-col gap-3">
                    {endpoints.map((endpoint) => (
                        <li key={endpoint.id} className="flex min-w-0 flex-col gap-3 rounded-lg border p-4">
                            <div className="flex min-w-0 flex-col gap-1">
                                <p className="text-sm font-medium break-all">{endpoint.url}</p>
                                <p className="text-sm text-muted-foreground">
                                    {endpoint.enabled ? t('Enabled') : t('Disabled')}
                                </p>
                                <div className="flex flex-wrap gap-2">
                                    {endpoint.events.map((event) => (
                                        <span key={event} className="text-sm text-muted-foreground">
                                            {event}
                                        </span>
                                    ))}
                                </div>
                            </div>
                            <div className="flex min-w-0 flex-col gap-1">
                                <span className="text-sm font-medium">{t('Signing secret')}</span>
                                <code className="rounded bg-muted px-2 py-1 text-xs break-all text-muted-foreground">
                                    {endpoint.secret}
                                </code>
                            </div>
                            <div className="flex flex-wrap items-center gap-2">
                                <Link
                                    href={`/teams/${current_team.id}/webhooks/${endpoint.id}/edit`}
                                    className={buttonVariants({ variant: 'outline' })}
                                >
                                    {t('Edit')}
                                </Link>
                                <Form action={`/teams/${current_team.id}/webhooks/${endpoint.id}/test`} method="post">
                                    {({ processing }) => (
                                        <Button type="submit" variant="outline" disabled={processing}>
                                            {t('Send test')}
                                        </Button>
                                    )}
                                </Form>
                                <Form action={`/teams/${current_team.id}/webhooks/${endpoint.id}`} method="delete">
                                    {({ processing }) => (
                                        <Button type="submit" variant="ghost" disabled={processing}>
                                            {t('Delete')}
                                        </Button>
                                    )}
                                </Form>
                            </div>
                        </li>
                    ))}
                </ul>
            )}
        </AppLayout>
    );
}
