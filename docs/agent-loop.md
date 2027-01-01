# The agent loop

One command takes a GitHub issue to a pull request. You merge it.

The loop works in Claude Code, Codex and OpenCode. In a terminal:

```bash
npm run issue -- 11                 # Claude Code (the default)
npm run issue -- 11 --codex         # Codex
npm run issue -- 11 --opencode      # OpenCode
```

Set `AGENT_HARNESS=codex` or `AGENT_HARNESS=opencode` to change the default. Flags that you give after the issue number go to the harness.

In a session that is open:

- Claude Code: `/issue 11`
- OpenCode: `/issue 11`
- Codex: `$issue 11`

Claude Code asks for permission as usual. To accept file edits without a question, add `--permission-mode acceptEdits` to the terminal command: `npm run issue -- 11 --permission-mode acceptEdits`. Codex starts with the `workspace-write` sandbox and `on-request` approvals. OpenCode asks for its permissions as usual.

## Agents

| Agent | Work | Edits | Skills |
| --- | --- | --- | --- |
| `orchestrator` | Manages the loop, reviews the spec, uses recommended answers, opens follow-up issues for deterministic checks, commits, runs the release, opens the pull request | nothing | `checking-framework-version` |
| `story-planner` | Writes the spec from the issue | `docs/specs/` | `writing-laravel-rust-apps`, `checking-for-packages` |
| `backend` | Rust, database, mail views, configuration, framework upgrades | `src/`, `database/`, `resources/views/`, `packages/`, project files | framework, database, validation, auth, queues |
| `frontend` | React and TypeScript | `resources/js/`, `resources/css/`, `public/`, npm and Vite files | `inertia-frontend` |
| `translator` | Adds and checks all texts | `lang/` | `translating-the-application` |
| `tester` | Writes and runs all tests from the spec | `tests/`, `e2e/`, `playwright.config.ts` | `testing-laravel-rust-apps`, `writing-browser-tests` |
| `reviewer` | Compares the changes with the spec | nothing | framework, validation, auth |

## Steps

1. Make a branch from `master`.
2. Check the framework version. Upgrade first, in its own commit, when each package supports the new release.
3. `story-planner` writes `docs/specs/<number>-<name>.md`. The orchestrator reviews it and uses the recommended answers to the open questions.
4. `backend`, then `frontend`. An agent without tasks does not run.
5. `translator`.
6. `tester`. A failure goes back to the agent that owns the code.
7. `reviewer`. A finding goes back in the same way.
8. The orchestrator finds issues from the loop that can become deterministic checks and opens a follow-up issue for each.
9. All checks run on your computer.
10. Commit the change with a conventional message, run `npm run release`, commit the release, and open the pull request.

After 3 rounds without success, the orchestrator stops and asks you.

## Guards

**The guards run only in a folder that you trust.** In Claude Code, accept the folder trust when it asks. In Codex, accept the project trust, or use `npm run issue -- 11 --codex`, which passes `--dangerously-bypass-hook-trust` for the hooks of this repository. In Codex, you can also run `/hooks` to trust the hooks.

`.agents/hooks/guard.mjs` refuses an edit outside the area of an agent. For the orchestrator, the planner and the reviewer it also permits only a list of commands. Only the orchestrator commits and changes branches. Each harness runs this same guard:

- Claude Code: the `hooks` of each agent in `.claude/agents/` and of the `issue` skill.
- Codex: `.codex/hooks.json` for `PreToolUse`. The main thread is the orchestrator when `AGENT_LOOP_AGENT=orchestrator`; a sub-agent uses its `agent_type`.
- OpenCode: the plugin `.opencode/plugins/guard.js` for `execute.before`. It uses the agent of the session.

The guard stops mistakes. It is not a sandbox: a build or a test that an agent runs can still write files. The orchestrator checks the changed files after each agent.

With `/issue` in Claude Code, the guard stays on until the end of that session. Start a new session, or use `/clear`, for other work.

## Change the loop

- The agents are in `.agents/agents/`. Run `npm run agents:sync` to write `.claude/agents/`, `.opencode/agents/` and `.codex/agents/`. Do not edit the files of a harness by hand; `npm run test:agents` fails when they are old.
- The skills are in `.agents/skills/`, with a link in `.claude/skills/`. The `issue` skill of Claude Code is separate because it has its own hook. On Windows, set `git config core.symlinks true` before you clone.
- The area of each agent is `AREAS` in `.agents/hooks/guard.mjs`. Change the table above at the same time.
- The command of the issue is `.agents/scripts/issue.mjs`.
- No agent edits `.agents/agents/`, `.claude/`, `.opencode/` or `.codex/`.

Test the guard, the agent files, the issue command and the version check:

```bash
npm run test:agents
```
