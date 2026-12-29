import { Form, usePage } from '@inertiajs/react';
import { useId } from 'react';

import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { Field, FieldError, FieldLabel } from '../../components/ui/field';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../../components/ui/select';
import { useTranslation } from '../../lang';
import SettingsLayout from '../../layouts/SettingsLayout';
import type { SharedProps } from '../../types';

interface Props {
    languages: { code: string; name: string }[];
}

interface LanguageFieldProps {
    languages: { code: string; name: string }[];
    defaultValue: string;
    error?: string;
}

function LanguageField({ languages, defaultValue, error }: LanguageFieldProps) {
    const id = useId();
    const errorId = error ? `${id}-error` : undefined;
    const { t } = useTranslation();

    return (
        <Field data-invalid={error ? true : undefined}>
            <FieldLabel htmlFor={id}>{t('Language')}</FieldLabel>
            <Select
                name="language"
                defaultValue={defaultValue}
                items={languages.map((language) => ({ value: language.code, label: language.name }))}
            >
                <SelectTrigger
                    id={id}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={errorId}
                    className="w-full"
                >
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {languages.map((language) => (
                        <SelectItem key={language.code} value={language.code}>
                            {language.name}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
            {error && <FieldError id={errorId}>{error}</FieldError>}
        </Field>
    );
}

export default function Profile() {
    const { auth, locale, languages } = usePage<SharedProps & Props>().props;
    const { t } = useTranslation();
    const user = auth.user;
    const initialLanguage =
        user?.locale && languages.some((language) => language.code === user.locale) ? user.locale : locale;

    return (
        <SettingsLayout title={t('Profile')} description={t('Update your name and language.')}>
            <Form action="/settings/profile" method="post" className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <Input
                            label={t('First name')}
                            name="first_name"
                            defaultValue={user?.first_name ?? ''}
                            autoComplete="given-name"
                            required
                            autoFocus
                            error={errors.first_name}
                        />
                        <Input
                            label={t('Last name')}
                            name="last_name"
                            defaultValue={user?.last_name ?? ''}
                            autoComplete="family-name"
                            required
                            error={errors.last_name}
                        />
                        {languages.length > 1 && (
                            <LanguageField
                                languages={languages}
                                defaultValue={initialLanguage}
                                error={errors.language}
                            />
                        )}

                        <Button type="submit" disabled={processing}>
                            {t('Save')}
                        </Button>
                    </>
                )}
            </Form>
        </SettingsLayout>
    );
}
