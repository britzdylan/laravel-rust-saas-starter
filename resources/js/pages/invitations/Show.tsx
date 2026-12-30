import { Form } from '@inertiajs/react';

import { Button } from '../../components/ui/button';
import { useTranslation } from '../../lang';
import AuthLayout from '../../layouts/AuthLayout';

interface Props {
    team_name: string;
    accept_url: string;
    decline_url: string;
}

export default function Show({ team_name, accept_url, decline_url }: Props) {
    const { t } = useTranslation();

    return (
        <AuthLayout
            title={t('Join :team', { team: team_name })}
            description={t('You have been invited to join :team.', { team: team_name })}
        >
            <Form action={accept_url} method="post" className="flex flex-col gap-3">
                {({ processing }) => (
                    <Button type="submit" disabled={processing}>
                        {t('Accept invitation')}
                    </Button>
                )}
            </Form>

            <Form action={decline_url} method="post">
                {({ processing }) => (
                    <Button type="submit" variant="outline" disabled={processing}>
                        {t('Decline')}
                    </Button>
                )}
            </Form>
        </AuthLayout>
    );
}
