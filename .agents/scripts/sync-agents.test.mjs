import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buildAgents, checkAgents } from './sync-agents.mjs';

test('each harness has the agent files of .agents/agents', () => {
    assert.deepEqual(checkAgents(buildAgents()), []);
});
