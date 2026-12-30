import { Form } from '@inertiajs/react';

import Input from '../../components/Input';
import { Button } from '../../components/ui/button';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';

export default function Create() {
    const { t } = useTranslation();

    return (
        <AppLayout title={t('Create team')}>
            <Form action="/teams" method="post" className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <Input label={t('Team name')} name="name" required autoFocus error={errors.name} />
                        <Button type="submit" disabled={processing}>
                            {t('Create team')}
                        </Button>
                    </>
                )}
            </Form>
        </AppLayout>
    );
}
