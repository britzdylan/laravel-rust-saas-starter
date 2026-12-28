import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { bumpVersion, checkChangelog, compareVersions, parseCommitMessage, validateCommits } from './release.mjs';

const script = fileURLToPath(new URL('release.mjs', import.meta.url));

function run(args, cwd) {
    return spawnSync(process.execPath, [script, ...args], { cwd, encoding: 'utf8' });
}

function git(args, cwd) {
    return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
}

function commit(message, cwd) {
    git(['add', '-A'], cwd);
    git(['commit', '-m', message], cwd);
    return git(['rev-parse', 'HEAD'], cwd);
}

function setup() {
    const repo = mkdtempSync(join(tmpdir(), 'release-test-'));
    git(['init', '-b', 'master'], repo);
    git(['config', 'user.name', 'Test'], repo);
    git(['config', 'user.email', 'test@example.com'], repo);
    git(['config', 'commit.gpgsign', 'false'], repo);
    writeFileSync(
        join(repo, 'Cargo.toml'),
        '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nserde = { version = "1" }\n',
    );
    writeFileSync(join(repo, 'Cargo.lock'), 'version = 4\n\n[[package]]\nname = "demo"\nversion = "0.1.0"\n');
    writeFileSync(join(repo, 'README.md'), '# Demo\n');
    const base = commit('chore: initial project', repo);
    git(['switch', '-c', 'feature'], repo);

    return { repo, base };
}

test('the release command bumps the version, the lock file and the changelog', () => {
    const { repo, base } = setup();

    try {
        writeFileSync(join(repo, 'widget.txt'), 'widget\n');
        const feature = commit('feat(widget): add widget', repo);

        const before = run(['--check', '--base', base], repo);
        assert.notEqual(before.status, 0);
        assert.match(before.stderr, /Cargo\.toml version must be more than 0\.1\.0/);
        assert.match(before.stderr, /CHANGELOG\.md is missing/);

        const low = run(['--base', base, '--bump', 'patch'], repo);
        assert.notEqual(low.status, 0);
        assert.match(low.stderr, /need a minor version bump/);
        assert.match(readFileSync(join(repo, 'Cargo.toml'), 'utf8'), /version = "0\.1\.0"/);

        const release = run(['--base', base, '--date', '2026-12-28'], repo);
        assert.equal(release.status, 0, release.stderr);
        assert.match(release.stdout, /Released 0\.2\.0/);
        assert.match(readFileSync(join(repo, 'Cargo.toml'), 'utf8'), /version = "0\.2\.0"/);
        assert.match(readFileSync(join(repo, 'Cargo.lock'), 'utf8'), /name = "demo"\nversion = "0\.2\.0"/);
        const changelog = readFileSync(join(repo, 'CHANGELOG.md'), 'utf8');
        assert.match(changelog, /^# Changelog/);
        assert.match(changelog, /## \[0\.2\.0\] - 2026-12-28/);
        assert.match(changelog, /### Added/);
        assert.match(changelog, new RegExp(`- \\*\\*widget:\\*\\* add widget \\(${feature.slice(0, 7)}\\)`));

        const releaseCommit = commit('chore(release): 0.2.0', repo);

        const after = run(['--check', '--base', base], repo);
        assert.equal(after.status, 0, after.stderr);
        assert.match(after.stdout, /Release check passed: 0\.1\.0 -> 0\.2\.0/);

        git(['switch', '-c', 'next', releaseCommit], repo);
        writeFileSync(join(repo, 'widget.txt'), 'fixed widget\n');
        commit('fix: repair widget', repo);
        const next = run(['--base', releaseCommit, '--date', '2027-01-01'], repo);
        assert.equal(next.status, 0, next.stderr);
        const nextChangelog = readFileSync(join(repo, 'CHANGELOG.md'), 'utf8');
        assert.match(nextChangelog, /## \[0\.2\.1\] - 2027-01-01/);
        assert.match(nextChangelog, /## \[0\.2\.0\] - 2026-12-28/);
        assert.ok(nextChangelog.indexOf('[0.2.1]') < nextChangelog.indexOf('[0.2.0]'));
    } finally {
        rmSync(repo, { recursive: true, force: true });
    }
});

test('the release check rejects commits that are not conventional and a low bump', () => {
    const { repo, base } = setup();

    try {
        writeFileSync(join(repo, 'widget.txt'), 'widget\n');
        commit('update widget', repo);

        const invalid = run(['--check', '--base', base], repo);
        assert.notEqual(invalid.status, 0);
        assert.match(invalid.stderr, /use a conventional commit message/);

        writeFileSync(
            join(repo, 'Cargo.toml'),
            readFileSync(join(repo, 'Cargo.toml'), 'utf8').replace('0.1.0', '0.1.1'),
        );
        writeFileSync(
            join(repo, 'Cargo.lock'),
            readFileSync(join(repo, 'Cargo.lock'), 'utf8').replace('0.1.0', '0.1.1'),
        );
        writeFileSync(
            join(repo, 'CHANGELOG.md'),
            '# Changelog\n\n## [0.1.1] - 2026-12-28\n\n### Added\n\n- the widget\n',
        );
        git(['commit', '--amend', '-m', 'feat: update widget'], repo);

        const low = run(['--check', '--base', base], repo);
        assert.notEqual(low.status, 0);
        assert.match(low.stderr, /need at least version 0\.2\.0/);
    } finally {
        rmSync(repo, { recursive: true, force: true });
    }
});

test('the release helpers read conventional commits and versions', () => {
    const breaking = validateCommits([
        { hash: '1234567890', subject: 'feat: add a page', body: '' },
        { hash: 'abcdef1234', subject: 'fix(api): repair a route', body: 'BREAKING CHANGE: the route moved' },
    ]);

    assert.equal(breaking.errors.length, 0);
    assert.equal(breaking.required, 'major');
    assert.equal(breaking.entries[1].scope, 'api');
    assert.equal(breaking.entries[1].breaking, true);

    assert.equal(parseCommitMessage('feat!: drop old route').breaking, true);
    assert.equal(parseCommitMessage('not a commit').valid, false);
    assert.equal(bumpVersion('0.1.0', 'minor'), '0.2.0');
    assert.equal(bumpVersion('0.1.0', 'major'), '1.0.0');
    assert.ok(compareVersions('1.0.0', '0.9.9') > 0);
    assert.match(checkChangelog('# Changelog\n\n## [0.2.0] - 2026-12-28\n\n- one\n', '0.1.0'), /is 0\.2\.0/);
    assert.match(checkChangelog('# Changelog\n\n## [0.2.0] - 2026-12-28\n\nNo entries\n', '0.2.0'), /no entries/);
    assert.equal(checkChangelog('# Changelog\n\n## [0.2.0] - 2026-12-28\n\n- one\n', '0.2.0'), null);
});
