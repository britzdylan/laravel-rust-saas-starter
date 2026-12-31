import { Form, usePage } from '@inertiajs/react';
import { useRef, useState, type ComponentRef } from 'react';

import Checkbox from '../../components/Checkbox';
import ConfirmDialog from '../../components/ConfirmDialog';
import Input from '../../components/Input';
import { Alert, AlertDescription, AlertTitle } from '../../components/ui/alert';
import { Button } from '../../components/ui/button';
import { FieldError, FieldLegend, FieldSet } from '../../components/ui/field';
import { Separator } from '../../components/ui/separator';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';
import type { SharedProps } from '../../types';

interface Invitation {
    id: number;
    email: string;
}

interface ApiKey {
    id: number;
    name: string;
    scopes: ('read' | 'write')[];
    created_at: string;
    last_used_at: string | null;
}

interface Props {
    invitations: Invitation[];
    api_keys: ApiKey[];
}

const DeleteTeamForm = Form<Record<string, never>>;
const RevokeKeyForm = Form<Record<string, never>>;

function ApiKeyRow({ apiKey, teamId }: { apiKey: ApiKey; teamId: number }) {
    const { t } = useTranslation();
    const form = useRef<ComponentRef<typeof RevokeKeyForm>>(null);
    const [open, setOpen] = useState(false);

    return (
        <li className="flex flex-wrap items-center gap-3 px-3 py-2">
            <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                    <span className="min-w-0 text-sm font-medium break-all">{apiKey.name}</span>
                    {apiKey.scopes.map((scope) => (
                        <span key={scope} className="rounded-md border px-1.5 py-0.5 text-xs text-muted-foreground">
                            {scope === 'read' ? t('Read') : t('Write')}
                        </span>
                    ))}
                </div>
                <div className="flex flex-wrap gap-x-3 gap-y-0.5 text-sm text-muted-foreground">
                    <span>{t('Created :date', { date: apiKey.created_at })}</span>
                    <span>
                        {apiKey.last_used_at ? t('Last used :date', { date: apiKey.last_used_at }) : t('Never used')}
                    </span>
                </div>
            </div>
            <RevokeKeyForm ref={form} action={`/teams/${teamId}/api-keys/${apiKey.id}`} method="delete">
                {({ processing }) => (
                    <>
                        <Button type="button" variant="outline" disabled={processing} onClick={() => setOpen(true)}>
                            {t('Revoke')}
                        </Button>

                        <ConfirmDialog
                            open={open}
                            onClose={() => setOpen(false)}
                            onConfirm={() => {
                                setOpen(false);
                                form.current?.submit();
                            }}
                            title={t('Revoke API key')}
                            description={t('This key will stop working immediately.')}
                            confirmLabel={t('Revoke')}
                            destructive
                            processing={processing}
                        />
                    </>
                )}
            </RevokeKeyForm>
        </li>
    );
}

export default function Settings({ invitations, api_keys }: Props) {
    const { props, flash } = usePage<SharedProps>();
    const { current_team } = props;
    const { t } = useTranslation();
    const form = useRef<ComponentRef<typeof DeleteTeamForm>>(null);
    const [open, setOpen] = useState(false);

    if (!current_team) {
        return null;
    }

    const description = t('This action cannot be undone. All members will lose access to this team.');
    const newKey = typeof flash.api_key === 'string' ? flash.api_key : null;

    return (
        <AppLayout title={t('Team settings')}>
            <h2 className="text-base font-semibold">{t('Team name')}</h2>
            <Form action={`/teams/${current_team.id}/settings`} method="post" className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <Input
                            label={t('Team name')}
                            name="name"
                            defaultValue={current_team.name}
                            required
                            autoFocus
                            error={errors.name}
                        />
                        <Button type="submit" disabled={processing}>
                            {t('Save')}
                        </Button>
                    </>
                )}
            </Form>

            <Separator className="my-2" />

            <h2 className="text-base font-semibold">{t('Invitations')}</h2>
            <Form
                action={`/teams/${current_team.id}/invitations`}
                method="post"
                resetOnSuccess
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <Input label={t('Email')} name="email" type="email" required error={errors.email} />
                        <Button type="submit" disabled={processing}>
                            {t('Send invitation')}
                        </Button>
                    </>
                )}
            </Form>

            {invitations.length > 0 && (
                <ul className="flex flex-col divide-y rounded-lg border">
                    {invitations.map((invitation) => (
                        <li key={invitation.id} className="flex flex-wrap items-center gap-2 px-3 py-2">
                            <span className="min-w-0 flex-1 text-sm break-all">{invitation.email}</span>
                            <div className="flex shrink-0 gap-2">
                                <Form
                                    action={`/teams/${current_team.id}/invitations/${invitation.id}/resend`}
                                    method="post"
                                >
                                    {({ processing }) => (
                                        <Button type="submit" variant="outline" disabled={processing}>
                                            {t('Resend')}
                                        </Button>
                                    )}
                                </Form>
                                <Form action={`/teams/${current_team.id}/invitations/${invitation.id}`} method="delete">
                                    {({ processing }) => (
                                        <Button type="submit" variant="ghost" disabled={processing}>
                                            {t('Cancel')}
                                        </Button>
                                    )}
                                </Form>
                            </div>
                        </li>
                    ))}
                </ul>
            )}

            <Separator className="my-2" />

            <h2 className="text-base font-semibold">{t('API keys')}</h2>

            {newKey !== null && (
                <Alert>
                    <AlertTitle>{t('New API key')}</AlertTitle>
                    <AlertDescription>
                        <p>{t('Copy this key now. It will not be shown again.')}</p>
                        <code className="mt-2 block rounded-md border bg-muted px-2 py-1 font-mono text-sm break-all text-foreground select-all">
                            {newKey}
                        </code>
                    </AlertDescription>
                </Alert>
            )}

            <Form
                action={`/teams/${current_team.id}/api-keys`}
                method="post"
                resetOnSuccess
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <Input label={t('Name')} name="name" required error={errors.name} />
                        <FieldSet>
                            <FieldLegend variant="label">{t('Scopes')}</FieldLegend>
                            <div className="flex flex-wrap gap-4">
                                <Checkbox label={t('Read')} name="scopes[]" value="read" defaultChecked />
                                <Checkbox label={t('Write')} name="scopes[]" value="write" />
                            </div>
                            {errors.scopes && <FieldError>{errors.scopes}</FieldError>}
                        </FieldSet>
                        <Button type="submit" disabled={processing}>
                            {t('Create API key')}
                        </Button>
                    </>
                )}
            </Form>

            {api_keys.length > 0 && (
                <ul className="flex flex-col divide-y rounded-lg border">
                    {api_keys.map((apiKey) => (
                        <ApiKeyRow key={apiKey.id} apiKey={apiKey} teamId={current_team.id} />
                    ))}
                </ul>
            )}

            <Separator className="my-2" />

            <h2 className="text-base font-semibold">{t('Delete team')}</h2>
            {current_team.personal ? (
                <p className="text-sm text-muted-foreground">
                    {t('This is your personal team. It cannot be deleted.')}
                </p>
            ) : (
                <>
                    <p className="text-sm text-muted-foreground">{description}</p>
                    <DeleteTeamForm ref={form} action={`/teams/${current_team.id}/settings`} method="delete">
                        {({ processing }) => (
                            <>
                                <Button
                                    type="button"
                                    variant="destructive"
                                    disabled={processing}
                                    onClick={() => setOpen(true)}
                                >
                                    {t('Delete team')}
                                </Button>

                                <ConfirmDialog
                                    open={open}
                                    onClose={() => setOpen(false)}
                                    onConfirm={() => {
                                        setOpen(false);
                                        form.current?.submit();
                                    }}
                                    title={t('Delete team')}
                                    description={description}
                                    confirmLabel={t('Delete team')}
                                    destructive
                                    processing={processing}
                                />
                            </>
                        )}
                    </DeleteTeamForm>
                </>
            )}
        </AppLayout>
    );
}
