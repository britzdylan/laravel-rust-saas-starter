import { Form, usePage } from '@inertiajs/react';

import Input from '../../components/Input';
import { Alert, AlertDescription } from '../../components/ui/alert';
import { Button } from '../../components/ui/button';
import { useTranslation } from '../../lang';
import SettingsLayout from '../../layouts/SettingsLayout';
import type { SharedProps } from '../../types';

interface Props {
    pending_email: string | null;
}

export default function Email({ pending_email }: Props) {
    const { auth } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const currentEmail = auth.user?.email ?? '';

    return (
        <SettingsLayout
            title={t('Email')}
            description={t(
                'Change your email address. Your current address stays active until you confirm the new one.',
            )}
        >
            <p className="text-sm break-all text-muted-foreground">
                {t('Current email: :email', { email: currentEmail })}
            </p>

            {pending_email && (
                <Alert role="status" className="gap-3 p-3">
                    <AlertDescription className="break-all">
                        {t('Pending email: :email', { email: pending_email })}
                    </AlertDescription>
                    <div className="flex flex-wrap items-center gap-2">
                        <Form action="/settings/email/resend" method="post">
                            {({ processing }) => (
                                <Button variant="outline" type="submit" disabled={processing}>
                                    {t('Resend confirmation')}
                                </Button>
                            )}
                        </Form>
                        <Form action="/settings/email" method="delete">
                            {({ processing }) => (
                                <Button variant="ghost" type="submit" disabled={processing}>
                                    {t('Cancel request')}
                                </Button>
                            )}
                        </Form>
                    </div>
                </Alert>
            )}

            <Form
                action="/settings/email"
                method="post"
                resetOnSuccess
                resetOnError={['current_password']}
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <Input
                            label={t('New email')}
                            name="email"
                            type="email"
                            autoComplete="email"
                            required
                            autoFocus
                            error={errors.email}
                        />
                        <Input
                            label={t('Current password')}
                            name="current_password"
                            type="password"
                            autoComplete="current-password"
                            required
                            error={errors.current_password}
                        />

                        <Button type="submit" disabled={processing}>
                            {t('Request email change')}
                        </Button>
                    </>
                )}
            </Form>
        </SettingsLayout>
    );
}
