#!/usr/bin/env node
// Starts one agent-loop session for an issue in Claude Code, Codex or OpenCode.
// Usage: `npm run issue -- <number> [--claude|--codex|--opencode] [harness flags]`
import { spawnSync } from 'node:child_process';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HARNESSES = ['claude', 'codex', 'opencode'];

export function parseArgs(argv, env = process.env) {
    let harness = env.AGENT_HARNESS || 'claude';
    let issue = null;
    const extra = [];

    for (let i = 0; i < argv.length; i++) {
        const arg = argv[i];

        if (arg === '--help' || arg === '-h') {
            return { help: true };
        }
        if (arg === '--harness') {
            harness = argv[++i] ?? '';
            continue;
        }
        if (arg.startsWith('--harness=')) {
            harness = arg.slice('--harness='.length);
            continue;
        }
        if (arg.startsWith('--') && HARNESSES.includes(arg.slice(2))) {
            harness = arg.slice(2);
            continue;
        }
        if (arg === '--') {
            extra.push(...argv.slice(i + 1));
            break;
        }
        if (issue === null && !arg.startsWith('-')) {
            issue = arg;
            continue;
        }
        extra.push(arg);
    }

    if (!HARNESSES.includes(harness)) {
        throw new Error(`Unknown harness "${harness}". Use one of: ${HARNESSES.join(', ')}.`);
    }
    if (!issue) {
        throw new Error('Give an issue number. Example: npm run issue -- 11 --codex');
    }

    return { harness, issue, extra };
}

export function commandFor(harness, issue, extra = []) {
    if (harness === 'claude') {
        return {
            command: 'claude',
            args: ['--agent', 'orchestrator', ...extra, issue],
            env: {},
        };
    }
    if (harness === 'opencode') {
        return {
            command: 'opencode',
            args: ['mini', '--agent', 'orchestrator', ...extra, '--prompt', issue],
            env: {},
        };
    }

    return {
        command: 'codex',
        args: [
            '--dangerously-bypass-hook-trust',
            '--no-daemon',
            '--sandbox',
            'workspace-write',
            '--ask-for-approval',
            'on-request',
            ...extra,
            `Read .agents/agents/orchestrator.md and AGENTS.md. You are the orchestrator now, for issue ${issue}. Follow that file exactly. Do not edit files yourself. Give each change to the agent that owns the file.`,
        ],
        env: { AGENT_LOOP_AGENT: 'orchestrator' },
    };
}

function usage() {
    process.stdout.write(
        `Usage: npm run issue -- <number> [--claude|--codex|--opencode] [harness flags]\n\n` +
            `Default harness: $AGENT_HARNESS, or claude.\n`,
    );
}

function main() {
    let options;

    try {
        options = parseArgs(process.argv.slice(2));
    } catch (error) {
        process.stderr.write(`${error.message}\n`);
        process.exit(1);
    }

    if (options.help) {
        usage();
        return;
    }

    const run = commandFor(options.harness, options.issue, options.extra);
    const result = spawnSync(run.command, run.args, {
        stdio: 'inherit',
        env: { ...process.env, ...run.env },
    });

    if (result.error) {
        process.stderr.write(`Cannot start ${run.command}: ${result.error.message}\n`);
        process.exit(1);
    }
    process.exit(result.status ?? 1);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main();
}
