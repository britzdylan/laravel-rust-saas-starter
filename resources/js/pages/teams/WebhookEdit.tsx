import { Form, usePage } from '@inertiajs/react';
import { useId } from 'react';

import Checkbox from '../../components/Checkbox';
import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { FieldError, FieldLegend, FieldSet } from '../../components/ui/field';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';
import type { SharedProps, WebhookEndpointEdit } from '../../types';

interface Props {
    endpoint: WebhookEndpointEdit;
    available_events: string[];
}

export default function WebhookEdit({ endpoint, available_events }: Props) {
    const { current_team } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const eventsId = useId();
    const eventsErrorId = `${eventsId}-error`;

    if (!current_team) {
        return null;
    }

    return (
        <AppLayout title={t('Edit webhook')}>
            <Form
                action={`/teams/${current_team.id}/webhooks/${endpoint.id}`}
                method="post"
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <Input
                            label={t('URL')}
                            name="url"
                            type="url"
                            defaultValue={endpoint.url}
                            required
                            autoFocus
                            error={errors.url}
                        />
                        <FieldSet
                            aria-invalid={errors.events ? true : undefined}
                            aria-describedby={errors.events ? eventsErrorId : undefined}
                        >
                            <FieldLegend variant="label">{t('Events')}</FieldLegend>
                            {available_events.map((event) => (
                                <Checkbox
                                    key={event}
                                    label={event}
                                    name="events[]"
                                    value={event}
                                    defaultChecked={endpoint.events.includes(event)}
                                />
                            ))}
                        </FieldSet>
                        {errors.events && <FieldError id={eventsErrorId}>{errors.events}</FieldError>}
                        <Checkbox label={t('Enabled')} name="enabled" value="1" defaultChecked={endpoint.enabled} />
                        <Button type="submit" disabled={processing}>
                            {t('Save')}
                        </Button>
                    </>
                )}
            </Form>
        </AppLayout>
    );
}
