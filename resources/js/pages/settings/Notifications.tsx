import { Form } from '@inertiajs/react';
import { useId } from 'react';

import Checkbox from '../../components/Checkbox';
import { Button } from '../../components/ui/button';
import { Field, FieldDescription, FieldError } from '../../components/ui/field';
import { useTranslation } from '../../lang';
import SettingsLayout from '../../layouts/SettingsLayout';

interface Props {
    preferences: {
        marketing: boolean;
        product_updates: boolean;
        onboarding: boolean;
    };
}

interface PreferenceProps {
    name: keyof Props['preferences'];
    label: string;
    description: string;
    defaultChecked: boolean;
    error?: string;
}

function Preference({ name, label, description, defaultChecked, error }: PreferenceProps) {
    const id = useId();
    const descriptionId = `${id}-description`;
    const errorId = `${id}-error`;
    const describedBy = error ? errorId : descriptionId;

    return (
        <Field data-invalid={error ? true : undefined}>
            <Checkbox
                label={label}
                name={name}
                value="1"
                defaultChecked={defaultChecked}
                aria-invalid={error ? true : undefined}
                aria-describedby={describedBy}
            />
            <FieldDescription id={descriptionId}>{description}</FieldDescription>
            {error && <FieldError id={errorId}>{error}</FieldError>}
        </Field>
    );
}

export default function Notifications({ preferences }: Props) {
    const { t } = useTranslation();

    return (
        <SettingsLayout title={t('Notifications')} description={t('Choose which optional emails you receive.')}>
            <Form action="/settings/notifications" method="post" className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <Preference
                            name="marketing"
                            label={t('Marketing')}
                            description={t('News, offers and announcements.')}
                            defaultChecked={preferences.marketing}
                            error={errors.marketing}
                        />
                        <Preference
                            name="product_updates"
                            label={t('Product updates')}
                            description={t('New features and improvements.')}
                            defaultChecked={preferences.product_updates}
                            error={errors.product_updates}
                        />
                        <Preference
                            name="onboarding"
                            label={t('Onboarding')}
                            description={t('Guides to help you get started.')}
                            defaultChecked={preferences.onboarding}
                            error={errors.onboarding}
                        />

                        <Button type="submit" disabled={processing}>
                            {t('Save')}
                        </Button>
                    </>
                )}
            </Form>

            <p className="text-sm text-muted-foreground">{t('Security and account emails are always sent.')}</p>
        </SettingsLayout>
    );
}
