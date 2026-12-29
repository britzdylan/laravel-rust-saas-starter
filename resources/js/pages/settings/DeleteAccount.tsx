import { Form } from '@inertiajs/react';
import { useRef, useState, type ComponentRef } from 'react';

import ConfirmDialog from '../../components/ConfirmDialog';
import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { useTranslation } from '../../lang';
import SettingsLayout from '../../layouts/SettingsLayout';

const DeleteAccountForm = Form<{ current_password: string }>;

export default function DeleteAccount() {
    const { t } = useTranslation();
    const form = useRef<ComponentRef<typeof DeleteAccountForm>>(null);
    const [open, setOpen] = useState(false);

    return (
        <SettingsLayout
            title={t('Delete account')}
            description={t('Permanently delete your account and all of its data.')}
        >
            <DeleteAccountForm
                ref={form}
                action="/settings/delete-account"
                method="post"
                resetOnError={['current_password']}
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <Input
                            label={t('Current password')}
                            name="current_password"
                            type="password"
                            autoComplete="current-password"
                            required
                            autoFocus
                            error={errors.current_password}
                        />

                        <Button type="button" variant="destructive" disabled={processing} onClick={() => setOpen(true)}>
                            {t('Delete account')}
                        </Button>

                        <ConfirmDialog
                            open={open}
                            onClose={() => setOpen(false)}
                            onConfirm={() => {
                                setOpen(false);
                                form.current?.submit();
                            }}
                            title={t('Delete account')}
                            description={t(
                                'This action cannot be undone. Your account and all of its data will be permanently deleted.',
                            )}
                            confirmLabel={t('Delete account')}
                            destructive
                            processing={processing}
                        />
                    </>
                )}
            </DeleteAccountForm>
        </SettingsLayout>
    );
}
