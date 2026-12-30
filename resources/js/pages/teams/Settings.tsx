import { Form, usePage } from '@inertiajs/react';
import { useRef, useState, type ComponentRef } from 'react';

import ConfirmDialog from '../../components/ConfirmDialog';
import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { Separator } from '../../components/ui/separator';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';
import type { SharedProps } from '../../types';

const DeleteTeamForm = Form<Record<string, never>>;

export default function Settings() {
    const { current_team } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const form = useRef<ComponentRef<typeof DeleteTeamForm>>(null);
    const [open, setOpen] = useState(false);

    if (!current_team) {
        return null;
    }

    const description = t('This action cannot be undone. All members will lose access to this team.');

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
