import { Form } from '@inertiajs/react';

import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { useTranslation } from '../../lang';
import SettingsLayout from '../../layouts/SettingsLayout';

export default function Password() {
    const { t } = useTranslation();

    return (
        <SettingsLayout title={t('Password')} description={t('Your other sessions will be signed out.')}>
            <Form
                action="/settings/password"
                method="post"
                resetOnSuccess
                resetOnError={['current_password', 'password', 'password_confirmation']}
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
                        <Input
                            label={t('New password')}
                            name="password"
                            type="password"
                            autoComplete="new-password"
                            required
                            error={errors.password}
                        />
                        <Input
                            label={t('Confirm password')}
                            name="password_confirmation"
                            type="password"
                            autoComplete="new-password"
                            required
                            error={errors.password_confirmation}
                        />

                        <Button type="submit" disabled={processing}>
                            {t('Change password')}
                        </Button>
                    </>
                )}
            </Form>
        </SettingsLayout>
    );
}
