export interface User {
    id: number;
    first_name: string;
    last_name: string;
    email: string;
    email_verified_at: string | null;
    pending_email: string | null;
    locale: string | null;
    avatar_url: string | null;
    created_at: string;
    updated_at: string;
}

/** English text, with its translation in the language of the request. */
export type Translations = Record<string, string>;

export interface InboxNotification {
    id: number;
    title: string;
    body: string;
    url: string;
    created_at: string;
}

export type TeamRole = 'owner' | 'member';

export interface TeamSummary {
    id: number;
    name: string;
    role: TeamRole;
}

export interface CurrentTeam extends TeamSummary {
    personal: boolean;
}

export interface WebhookEndpoint {
    id: number;
    url: string;
    events: string[];
    enabled: boolean;
    secret: string;
}

export interface WebhookEndpointEdit {
    id: number;
    url: string;
    events: string[];
    enabled: boolean;
}

export interface TeamPermissions {
    view: boolean;
    manage_billing: boolean;
    manage_members: boolean;
    update: boolean;
    delete: boolean;
}

export interface Plan {
    name: string;
    features: string[];
    limits: { members: number | 'unlimited' };
}

export interface SharedProps {
    name: string;
    auth: { user: User | null };
    current_team: CurrentTeam | null;
    plan: Plan | null;
    billing_enabled: boolean;
    teams: TeamSummary[];
    team_permissions: TeamPermissions;
    status: string | null;
    unread_count: number;
    locale: string;
    dir: 'ltr' | 'rtl';
    translations: Translations;
    /** The text of each API `message` code. */
    codes: Translations;
    [key: string]: unknown;
}
