import { Link, router, usePage } from '@inertiajs/react';
import { CheckIcon, ChevronsUpDownIcon } from 'lucide-react';

import { useTranslation } from '../lang';
import type { SharedProps } from '../types';
import { Button } from './ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from './ui/dropdown-menu';
import { useSidebar } from './ui/sidebar';

export default function TeamSwitcher() {
    const { current_team, teams, team_permissions } = usePage<SharedProps>().props;
    const { t } = useTranslation();
    const { setOpenMobile } = useSidebar();

    if (!current_team) {
        return null;
    }

    return (
        <DropdownMenu>
            <DropdownMenuTrigger render={<Button variant="ghost" className="w-full min-w-0 justify-between" />}>
                <span className="sr-only">{t('Team menu')}</span>
                <span className="truncate">{current_team.name}</span>
                <ChevronsUpDownIcon aria-hidden />
            </DropdownMenuTrigger>

            <DropdownMenuContent align="start" className="w-64">
                <DropdownMenuGroup>
                    <DropdownMenuLabel>{t('Teams')}</DropdownMenuLabel>
                    {teams.map((team) => (
                        <DropdownMenuItem
                            key={team.id}
                            onClick={() => {
                                router.post(`/teams/${team.id}/switch`);
                                setOpenMobile(false);
                            }}
                        >
                            <span className="truncate">{team.name}</span>
                            {team.id === current_team.id && <CheckIcon className="ml-auto" aria-hidden />}
                        </DropdownMenuItem>
                    ))}
                </DropdownMenuGroup>
                <DropdownMenuSeparator />
                <DropdownMenuItem
                    render={<Link href={`/teams/${current_team.id}/members`} />}
                    onClick={() => setOpenMobile(false)}
                >
                    {t('Members')}
                </DropdownMenuItem>
                <DropdownMenuItem
                    render={<Link href={`/teams/${current_team.id}/webhooks`} />}
                    onClick={() => setOpenMobile(false)}
                >
                    {t('Webhooks')}
                </DropdownMenuItem>
                {team_permissions.update && (
                    <DropdownMenuItem
                        render={<Link href={`/teams/${current_team.id}/settings`} />}
                        onClick={() => setOpenMobile(false)}
                    >
                        {t('Team settings')}
                    </DropdownMenuItem>
                )}
                <DropdownMenuItem render={<Link href="/teams/create" />} onClick={() => setOpenMobile(false)}>
                    {t('Create team')}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
