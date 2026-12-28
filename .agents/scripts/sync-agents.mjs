#!/usr/bin/env node
// Builds the agent files of each harness from `.agents/agents/*.md`.
// Usage: `node .agents/scripts/sync-agents.mjs` to write, or `--check` to compare.
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const source = join(root, '.agents/agents');
const orchestratorSubagents = ['story-planner', 'backend', 'frontend', 'translator', 'tester', 'reviewer'];

function parseFrontmatter(text) {
    const match = /^---\n([\s\S]*?)\n---\n\n([\s\S]*)$/.exec(text);
    if (!match) {
        throw new Error('an agent file must have frontmatter and a body');
    }

    const data = { skills: [] };
    let key = null;
    for (const line of match[1].split('\n')) {
        const listItem = /^\s+-\s+(.*)$/.exec(line);
        if (listItem) {
            if (!key) {
                throw new Error('a list item has no key');
            }
            data[key].push(listItem[1]);
            continue;
        }
        const pair = /^([\w-]+):\s*(.*)$/.exec(line);
        if (!pair) {
            throw new Error(`cannot read frontmatter line: ${line}`);
        }
        key = pair[1];
        if (pair[2] === '') {
            data[key] = [];
        } else {
            data[key] = pair[2];
        }
    }

    return { data, body: match[2] };
}

function yaml(value) {
    return /^[\w][\w .,()/`<>-]*$/.test(value) && !value.endsWith(':') ? value : JSON.stringify(value);
}

function claudeAgent(agent) {
    const skills = agent.skills.map((skill) => `  - ${skill}`).join('\n');
    return [
        '---',
        `name: ${yaml(agent.name)}`,
        `description: ${yaml(agent.description)}`,
        `tools: ${agent.tools}`,
        'skills:',
        skills,
        'hooks:',
        '  PreToolUse:',
        '    - matcher: "Bash|Edit|Write|NotebookEdit"',
        '      hooks:',
        '        - type: command',
        `          command: 'node "$CLAUDE_PROJECT_DIR"/.agents/hooks/guard.mjs claude ${agent.name}'`,
        '---',
        '',
        agent.body,
    ].join('\n');
}

function opencodeAgent(agent) {
    const lines = [
        '---',
        `description: ${yaml(agent.description)}`,
        `mode: ${agent.name === 'orchestrator' ? 'primary' : 'subagent'}`,
        'permissions:',
    ];

    if (agent.name === 'orchestrator') {
        lines.push('  - action: edit', '    resource: "*"', '    effect: deny');
    }
    if (agent.name === 'reviewer') {
        lines.push('  - action: edit', '    resource: "*"', '    effect: deny');
    }

    lines.push('  - action: subagent', '    resource: "*"', '    effect: deny');
    if (agent.name === 'orchestrator') {
        for (const name of orchestratorSubagents) {
            lines.push('  - action: subagent', `    resource: ${name}`, '    effect: allow');
        }
    }

    lines.push('---', '', agent.body);
    return lines.join('\n');
}

function codexAgent(agent) {
    return [
        `name = ${JSON.stringify(agent.name)}`,
        `description = ${JSON.stringify(agent.description)}`,
        `developer_instructions = ${JSON.stringify(agent.body)}`,
        '',
    ].join('\n');
}

export function buildAgents() {
    const files = [
        ...readdirSync(source)
            .filter((name) => name.endsWith('.md'))
            .map((name) => {
                const { data, body } = parseFrontmatter(readFileSync(join(source, name), 'utf8'));
                if (!data.name || !data.description || !data.tools) {
                    throw new Error(`${name} needs name, description and tools`);
                }
                data.body = body;
                return data;
            }),
    ].sort((a, b) => a.name.localeCompare(b.name));

    const outputs = new Map();
    for (const agent of files) {
        outputs.set(join(root, '.claude/agents', `${agent.name}.md`), claudeAgent(agent));
        outputs.set(join(root, '.opencode/agents', `${agent.name}.md`), opencodeAgent(agent));
        outputs.set(join(root, '.codex/agents', `${agent.name}.toml`), codexAgent(agent));
    }

    return outputs;
}

export function checkAgents(outputs) {
    const problems = [];

    for (const [path, text] of outputs) {
        let current = null;
        try {
            current = readFileSync(path, 'utf8');
        } catch {
            // A missing file is a problem below.
        }
        if (current !== text) {
            problems.push(`${path} is not current`);
        }
    }

    for (const dir of ['.claude/agents', '.opencode/agents', '.codex/agents']) {
        let names = [];
        try {
            names = readdirSync(join(root, dir));
        } catch {
            continue;
        }
        for (const name of names) {
            const path = join(root, dir, name);
            if (!outputs.has(path)) {
                problems.push(`${path} has no source in .agents/agents`);
            }
        }
    }

    return problems;
}

function main() {
    const outputs = buildAgents();

    if (process.argv.includes('--check')) {
        const problems = checkAgents(outputs);
        if (problems.length > 0) {
            process.stderr.write(`${problems.join('\n')}\nRun: npm run agents:sync\n`);
            process.exit(1);
        }
        return;
    }

    for (const dir of ['.claude/agents', '.opencode/agents', '.codex/agents']) {
        mkdirSync(join(root, dir), { recursive: true });
        for (const name of readdirSync(join(root, dir))) {
            const path = join(root, dir, name);
            if (!outputs.has(path)) {
                rmSync(path, { force: true });
            }
        }
    }
    for (const [path, text] of outputs) {
        mkdirSync(dirname(path), { recursive: true });
        writeFileSync(path, text);
    }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main();
}
