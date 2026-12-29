import { Form, usePage } from '@inertiajs/react';
import { type ChangeEvent, useEffect, useId, useRef, useState } from 'react';

import Input from '../../components/Input';
import { Avatar, AvatarFallback, AvatarImage } from '../../components/ui/avatar';
import { Button } from '../../components/ui/button';
import { Field, FieldError, FieldLabel } from '../../components/ui/field';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../../components/ui/select';
import { Separator } from '../../components/ui/separator';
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

function AvatarSection() {
    const { auth } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const user = auth.user;
    const [previewUrl, setPreviewUrl] = useState<string | null>(null);
    const fileInputRef = useRef<HTMLInputElement>(null);

    useEffect(() => {
        return () => {
            if (previewUrl) {
                URL.revokeObjectURL(previewUrl);
            }
        };
    }, [previewUrl]);

    if (!user) {
        return null;
    }

    const avatarSrc = previewUrl ?? user.avatar_url ?? undefined;

    function handleFileChange(event: ChangeEvent<HTMLInputElement>) {
        const file = event.target.files?.[0];
        setPreviewUrl(file ? URL.createObjectURL(file) : null);
    }

    function clearSelection() {
        setPreviewUrl(null);
        if (fileInputRef.current) {
            fileInputRef.current.value = '';
        }
    }

    return (
        <div className="flex flex-col gap-4">
            <div>
                <h3 className="text-base font-semibold">{t('Avatar')}</h3>
                <p className="text-sm text-muted-foreground">{t('JPEG or PNG, up to 1 MB.')}</p>
            </div>

            <div className="flex flex-col gap-4 sm:flex-row sm:items-start">
                <Avatar className="size-16">
                    {avatarSrc && <AvatarImage src={avatarSrc} alt={t('Profile picture')} />}
                    <AvatarFallback className="text-lg uppercase">
                        {user.first_name.charAt(0)}
                        {user.last_name.charAt(0)}
                    </AvatarFallback>
                </Avatar>

                <div className="flex min-w-0 flex-1 flex-col gap-3">
                    <Form
                        action="/settings/profile/avatar"
                        method="post"
                        onSuccess={clearSelection}
                        className="flex flex-col gap-4"
                    >
                        {({ errors, processing }) => (
                            <>
                                <Input
                                    ref={fileInputRef}
                                    type="file"
                                    name="avatar"
                                    label={t('Profile picture')}
                                    accept="image/jpeg,image/png,.jpg,.jpeg,.png"
                                    error={errors.avatar}
                                    onChange={handleFileChange}
                                />
                                <Button type="submit" disabled={processing} className="self-start">
                                    {t('Upload avatar')}
                                </Button>
                            </>
                        )}
                    </Form>

                    {user.avatar_url && (
                        <Form action="/settings/profile/avatar" method="delete" onSuccess={clearSelection}>
                            {({ processing }) => (
                                <Button type="submit" variant="outline" disabled={processing}>
                                    {t('Remove avatar')}
                                </Button>
                            )}
                        </Form>
                    )}
                </div>
            </div>
        </div>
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

            <Separator className="my-2" />

            <AvatarSection />
        </SettingsLayout>
    );
}
