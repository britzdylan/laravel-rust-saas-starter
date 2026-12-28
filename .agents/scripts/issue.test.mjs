import assert from 'node:assert/strict';
import { test } from 'node:test';
import { commandFor, parseArgs } from './issue.mjs';

test('the issue command selects Claude Code by default', () => {
    assert.deepEqual(parseArgs(['11'], {}), { harness: 'claude', issue: '11', extra: [] });
    const run = commandFor('claude', '11');
    assert.equal(run.command, 'claude');
    assert.deepEqual(run.args, ['--agent', 'orchestrator', '11']);
});

test('the issue command accepts a harness flag, an environment value and harness flags', () => {
    assert.equal(parseArgs(['11', '--codex'], {}).harness, 'codex');
    assert.equal(parseArgs(['--harness', 'opencode', '11'], {}).harness, 'opencode');
    assert.equal(parseArgs(['--harness=codex', '11'], {}).harness, 'codex');
    assert.equal(parseArgs(['11'], { AGENT_HARNESS: 'opencode' }).harness, 'opencode');
    assert.deepEqual(parseArgs(['11', '--codex', '--model', 'gpt-6.3-astra'], {}).extra, ['--model', 'gpt-6.3-astra']);
    assert.deepEqual(parseArgs(['11', '--', '--permission-mode', 'acceptEdits'], {}).extra, [
        '--permission-mode',
        'acceptEdits',
    ]);
});

test('the issue command starts OpenCode with the orchestrator and the number', () => {
    const run = commandFor('opencode', '11', ['--model', 'openai/gpt-6.3-astra']);

    assert.equal(run.command, 'opencode');
    assert.deepEqual(run.args, [
        'mini',
        '--agent',
        'orchestrator',
        '--model',
        'openai/gpt-6.3-astra',
        '--prompt',
        '11',
    ]);
});

test('the issue command starts Codex with the orchestrator guard and the issue prompt', () => {
    const run = commandFor('codex', '11');

    assert.equal(run.command, 'codex');
    assert.equal(run.env.AGENT_LOOP_AGENT, 'orchestrator');
    assert.ok(run.args.includes('--dangerously-bypass-hook-trust'));
    assert.match(run.args.at(-1), /issue 11/);
    assert.match(run.args.at(-1), /\.agents\/agents\/orchestrator\.md/);
});

test('the issue command rejects a missing number, an unknown harness and asks for help', () => {
    assert.throws(() => parseArgs([], {}), /issue number/);
    assert.throws(() => parseArgs(['11', '--harness', 'other'], {}), /Unknown harness/);
    assert.deepEqual(parseArgs(['--help'], {}), { help: true });
});
