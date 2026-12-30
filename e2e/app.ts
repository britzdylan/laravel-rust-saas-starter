import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:net';
import { resolve } from 'node:path';

const BINARY = resolve(process.cwd(), 'target/debug/laravel-rust-playground');

export interface AppCommandResult {
    status: number;
    stdout: string;
    stderr: string;
}

export interface RunningApp {
    baseUrl: string;
    stop: () => Promise<void>;
}

export function appEnvironment(databaseUrl: string, overrides: Record<string, string> = {}): NodeJS.ProcessEnv {
    return {
        ...process.env,
        APP_LOCALE: 'en',
        CACHE_STORE: 'memory',
        QUEUE_CONNECTION: 'database',
        MAIL_MAILER: 'smtp',
        MAIL_HOST: '127.0.0.1',
        MAIL_PORT: process.env.MAILPIT_SMTP_PORT ?? '1025',
        DATABASE_URL: databaseUrl,
        ...overrides,
    };
}

export function runAppCommand(
    databaseUrl: string,
    args: string[],
    overrides: Record<string, string> = {},
): AppCommandResult {
    const result = spawnSync(BINARY, args, {
        encoding: 'utf8',
        env: appEnvironment(databaseUrl, overrides),
    });

    if (result.error) {
        throw result.error;
    }

    return {
        status: result.status ?? 1,
        stdout: result.stdout ?? '',
        stderr: result.stderr ?? '',
    };
}

async function freePort(): Promise<number> {
    return await new Promise((resolvePort, reject) => {
        const server = createServer();
        server.once('error', reject);
        server.listen(0, '127.0.0.1', () => {
            const address = server.address();
            if (!address || typeof address === 'string') {
                server.close();
                reject(new Error('could not reserve a port'));
                return;
            }
            const port = address.port;
            server.close(() => resolvePort(port));
        });
    });
}

export async function startAppServer(databaseUrl: string, overrides: Record<string, string> = {}): Promise<RunningApp> {
    const port = await freePort();
    const baseUrl = `http://127.0.0.1:${port}`;
    const child = spawn(BINARY, [], {
        env: appEnvironment(databaseUrl, {
            APP_URL: baseUrl,
            SERVER_PORT: String(port),
            ...overrides,
        }),
        stdio: ['ignore', 'pipe', 'pipe'],
    });

    let output = '';
    let exited = false;
    let exitCode: number | null = null;
    child.stdout?.on('data', (chunk) => {
        output += String(chunk);
    });
    child.stderr?.on('data', (chunk) => {
        output += String(chunk);
    });
    child.once('exit', (code) => {
        exited = true;
        exitCode = code;
    });

    const stop = async (): Promise<void> => {
        if (exited) {
            return;
        }
        await new Promise<void>((resolveStop) => {
            const timer = setTimeout(() => {
                if (!exited) {
                    child.kill('SIGKILL');
                }
                resolveStop();
            }, 3000);
            child.once('exit', () => {
                clearTimeout(timer);
                resolveStop();
            });
            child.kill('SIGTERM');
        });
    };

    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline) {
        if (exited) {
            throw new Error(`app exited early with ${exitCode}: ${output}`);
        }
        try {
            const response = await fetch(`${baseUrl}/ready`);
            if (response.ok) {
                return { baseUrl, stop };
            }
        } catch {
            // The server has not opened its port yet.
        }
        await new Promise((resolveWait) => setTimeout(resolveWait, 200));
    }

    await stop();
    throw new Error(`app did not become ready: ${output}`);
}
