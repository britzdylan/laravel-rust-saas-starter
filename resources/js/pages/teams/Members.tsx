import { Form, usePage } from '@inertiajs/react';

import { Button } from '../../components/ui/button';
import { FieldError } from '../../components/ui/field';
import { useTranslation } from '../../lang';
import AppLayout from '../../layouts/AppLayout';
import type { SharedProps } from '../../types';

interface Member {
    id: number;
    first_name: string;
    last_name: string;
    email: string;
    role: 'owner' | 'member';
}

interface Props {
    members: Member[];
}

interface PageProps extends SharedProps {
    errors?: { role?: string };
}

export default function Members({ members }: Props) {
    const { current_team, team_permissions, auth, errors } = usePage<PageProps>().props;
    const { t } = useTranslation();
    const user = auth.user;

    if (!current_team || !user) {
        return null;
    }

    return (
        <AppLayout title={t('Members')}>
            {errors?.role && <FieldError>{errors.role}</FieldError>}

            <ul className="flex flex-col divide-y rounded-lg border">
                {members.map((member) => (
                    <li key={member.id} className="flex flex-wrap items-center gap-3 px-3 py-2">
                        <div className="min-w-0 flex-1">
                            <p className="truncate text-sm font-medium">
                                {member.first_name} {member.last_name}
                            </p>
                            <p className="truncate text-sm text-muted-foreground">{member.email}</p>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="text-sm text-muted-foreground">
                                {member.role === 'owner' ? t('Owner') : t('Member')}
                            </span>
                            {team_permissions.manage_members && (
                                <>
                                    <Form action={`/teams/${current_team.id}/members/${member.id}`} method="patch">
                                        {({ processing }) => (
                                            <>
                                                <input
                                                    type="hidden"
                                                    name="role"
                                                    value={member.role === 'owner' ? 'member' : 'owner'}
                                                />
                                                <Button type="submit" variant="outline" disabled={processing}>
                                                    {member.role === 'owner' ? t('Make member') : t('Make owner')}
                                                </Button>
                                            </>
                                        )}
                                    </Form>
                                    {member.id !== user.id && (
                                        <Form action={`/teams/${current_team.id}/members/${member.id}`} method="delete">
                                            {({ processing }) => (
                                                <Button type="submit" variant="ghost" disabled={processing}>
                                                    {t('Remove')}
                                                </Button>
                                            )}
                                        </Form>
                                    )}
                                </>
                            )}
                        </div>
                    </li>
                ))}
            </ul>

            <Form action={`/teams/${current_team.id}/membership`} method="delete">
                {({ processing }) => (
                    <Button type="submit" variant="outline" disabled={processing}>
                        {t('Leave team')}
                    </Button>
                )}
            </Form>
        </AppLayout>
    );
}
