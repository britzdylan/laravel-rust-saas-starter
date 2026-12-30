import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export function databaseUrl(): string {
    if (process.env.DATABASE_URL) {
        return process.env.DATABASE_URL;
    }

    const file = readFileSync(resolve(process.cwd(), '.env'), 'utf8');
    for (const line of file.split('\n')) {
        const trimmed = line.trim();
        if (!trimmed || trimmed.startsWith('#')) {
            continue;
        }
        const separator = trimmed.indexOf('=');
        if (separator === -1) {
            continue;
        }
        if (trimmed.slice(0, separator) === 'DATABASE_URL') {
            return trimmed.slice(separator + 1).replace(/^["']|["']$/g, '');
        }
    }

    throw new Error('DATABASE_URL is not set in the environment or .env');
}

export function databaseUrlFor(name: string): string {
    const url = databaseUrl();
    const [beforeQuery, query] = url.includes('?') ? url.split('?', 2) : [url, undefined];
    const prefix = beforeQuery!.slice(0, beforeQuery!.lastIndexOf('/'));

    return query === undefined ? `${prefix}/${name}` : `${prefix}/${name}?${query}`;
}

export function sqlString(value: string): string {
    return `'${value.replaceAll("'", "''")}'`;
}

function psql(url: string, sql: string): string {
    const result = spawnSync('psql', [url, '-X', '-v', 'ON_ERROR_STOP=1', '-At', '-c', sql], {
        encoding: 'utf8',
    });

    if (result.status !== 0) {
        throw new Error(`psql failed with ${result.status}: ${result.stderr}\nSQL: ${sql}`);
    }

    return (result.stdout ?? '').trim();
}

export function executeSql(url: string, sql: string): void {
    psql(url, sql);
}

export function queryRows<T = Record<string, unknown>>(url: string, sql: string): T[] {
    const output = psql(url, `SELECT COALESCE(json_agg(row_to_json(t)), '[]')::text FROM (${sql}) t`);

    return JSON.parse(output) as T[];
}

export function scalarText(url: string, sql: string): string {
    return psql(url, sql);
}

export function scalarInt(url: string, sql: string): number {
    const value = scalarText(url, sql);

    return value === '' ? 0 : Number(value);
}

export function createDatabase(name: string): void {
    executeSql(databaseUrlFor('postgres'), `CREATE DATABASE "${name}"`);
}

export function dropDatabase(name: string): void {
    executeSql(databaseUrlFor('postgres'), `DROP DATABASE IF EXISTS "${name}" WITH (FORCE)`);
}

export function uniqueDatabaseName(prefix: string): string {
    return `${prefix}_${Date.now().toString(36)}_${randomUUID().replaceAll('-', '').slice(0, 10)}`;
}
