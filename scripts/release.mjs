#!/usr/bin/env node
// Release command and CI check of the repository.
// `node scripts/release.mjs [--base <ref>] [--bump patch|minor|major] [--date YYYY-MM-DD]` writes the version
// bump in Cargo.toml and Cargo.lock, and a new section in CHANGELOG.md.
// `node scripts/release.mjs --check [--base <ref>]` checks the commits, the version bump and the changelog.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const CARGO = 'Cargo.toml';
const LOCK = 'Cargo.lock';
const CHANGELOG = 'CHANGELOG.md';
const BUMP_TYPES = ['patch', 'minor', 'major'];
const BUMP_RANK = { patch: 1, minor: 2, major: 3 };
const HEADER = /^([a-z][a-z0-9-]*)(?:\(([^()\r\n]+)\))?(!)?: (.+)$/;
const BREAKING_FOOTER = /(^|\n)BREAKING[ -]CHANGE:/;
const CHANGELOG_HEADING = /^## \[(\d+\.\d+\.\d+)\] - (\d{4}-\d{2}-\d{2})$/;

const GROUP_ORDER = [
    'Added',
    'Fixed',
    'Performance',
    'Changed',
    'Documentation',
    'Tests',
    'Maintenance',
    'Reverted',
    'Other',
];
const GROUPS = {
    feat: 'Added',
    fix: 'Fixed',
    perf: 'Performance',
    refactor: 'Changed',
    docs: 'Documentation',
    test: 'Tests',
    build: 'Maintenance',
    ci: 'Maintenance',
    chore: 'Maintenance',
    revert: 'Reverted',
};

export function git(args, cwd = process.cwd()) {
    return execFileSync('git', args, {
        cwd,
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
        stdio: ['ignore', 'pipe', 'pipe'],
    });
}

export function isVersion(text) {
    return /^\d+\.\d+\.\d+$/.test(text);
}

export function compareVersions(a, b) {
    const left = a.split('.').map(Number);
    const right = b.split('.').map(Number);

    return left[0] - right[0] || left[1] - right[1] || left[2] - right[2];
}

export function bumpVersion(version, bump) {
    if (!isVersion(version)) {
        throw new Error(`Not a semantic version: ${version}`);
    }
    if (!BUMP_TYPES.includes(bump)) {
        throw new Error(`Unknown version bump: ${bump}`);
    }

    const [major, minor, patch] = version.split('.').map(Number);

    if (bump === 'major') {
        return `${major + 1}.0.0`;
    }
    if (bump === 'minor') {
        return `${major}.${minor + 1}.0`;
    }

    return `${major}.${minor}.${patch + 1}`;
}

export function parseCommitMessage(subject, body = '') {
    const match = HEADER.exec(subject);

    if (!match) {
        return { valid: false, reason: 'use a conventional commit message, such as "feat: add a page"' };
    }

    const [, type, scope = null, bang, description] = match;

    return {
        valid: true,
        type,
        scope,
        description,
        breaking: Boolean(bang) || BREAKING_FOOTER.test(body),
    };
}

export function validateCommits(commits) {
    const errors = [];
    const entries = [];
    let required = 'patch';

    for (const commit of commits) {
        const parsed = parseCommitMessage(commit.subject, commit.body);
        const short = commit.hash.slice(0, 7);

        if (!parsed.valid) {
            errors.push(`${short} "${commit.subject}": ${parsed.reason}.`);
            continue;
        }

        entries.push({ ...commit, ...parsed });
        if (parsed.breaking) {
            required = 'major';
        } else if (parsed.type === 'feat' && required !== 'major') {
            required = 'minor';
        }
    }

    return { errors, entries, required };
}

export function packageFields(cargo) {
    let section = null;
    let name = null;
    let version = null;

    for (const line of cargo.replace(/\r\n/g, '\n').split('\n')) {
        const heading = /^\[([^\]]+)\]\s*$/.exec(line.trim());
        if (heading) {
            section = heading[1];
            continue;
        }
        if (section !== 'package') {
            continue;
        }
        const nameMatch = /^name\s*=\s*"([^"]+)"/.exec(line.trim());
        const versionMatch = /^version\s*=\s*"([^"]+)"/.exec(line.trim());
        if (nameMatch) {
            name = nameMatch[1];
        }
        if (versionMatch) {
            version = versionMatch[1];
        }
    }

    if (!name || !version) {
        throw new Error('Cargo.toml needs [package] name and version');
    }

    return { name, version };
}

export function setPackageVersion(cargo, version) {
    let section = null;
    let changed = 0;
    const lines = cargo.replace(/\r\n/g, '\n').split('\n');

    const result = lines.map((line) => {
        const heading = /^\[([^\]]+)\]\s*$/.exec(line.trim());
        if (heading) {
            section = heading[1];
            return line;
        }
        if (section === 'package' && /^version\s*=\s*"[^"]+"\s*$/.test(line.trim())) {
            changed++;
            return `version = "${version}"`;
        }
        return line;
    });

    if (changed !== 1) {
        throw new Error('Cargo.toml must have one version in [package]');
    }

    return result.join('\n');
}

export function lockPackageVersion(lock, name) {
    for (const block of lock.replace(/\r\n/g, '\n').split(/(?=^\[\[package\]\]\s*$)/m)) {
        if (!new RegExp(`^name = "${escapeRegExp(name)}"\\s*$`, 'm').test(block)) {
            continue;
        }
        const match = /^version = "([^"]+)"\s*$/m.exec(block);
        if (match) {
            return match[1];
        }
    }

    return null;
}

export function setLockPackageVersion(lock, name, version) {
    let changed = 0;
    const blocks = lock
        .replace(/\r\n/g, '\n')
        .split(/(?=^\[\[package\]\]\s*$)/m)
        .map((block) => {
            if (!new RegExp(`^name = "${escapeRegExp(name)}"\\s*$`, 'm').test(block)) {
                return block;
            }
            return block.replace(/^version = "[^"]+"\s*$/m, () => {
                changed++;
                return `version = "${version}"`;
            });
        });

    if (changed !== 1) {
        throw new Error(`Cargo.lock must have one package named ${name}`);
    }

    return blocks.join('');
}

function escapeRegExp(text) {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function renderChangelogSection(version, date, entries) {
    const groups = new Map(GROUP_ORDER.map((heading) => [heading, []]));

    for (const entry of entries) {
        const heading = GROUPS[entry.type] ?? 'Other';
        const scope = entry.scope ? `**${entry.scope}:** ` : '';
        const breaking = entry.breaking ? ' **BREAKING**' : '';
        groups.get(heading).push(`- ${scope}${entry.description}${breaking} (${entry.hash.slice(0, 7)})`);
    }

    const lines = [`## [${version}] - ${date}`];
    for (const heading of GROUP_ORDER) {
        const items = groups.get(heading);
        if (items.length === 0) {
            continue;
        }
        lines.push('', `### ${heading}`, '', ...items);
    }

    return lines.join('\n');
}

export function prependChangelog(existing, section) {
    const header = '# Changelog\n\nAll notable changes to this project are recorded in this file.\n';

    if (!existing || existing.trim() === '') {
        return `${header}\n${section.trim()}\n`;
    }

    const lines = existing.replace(/\r\n/g, '\n').split('\n');
    const index = lines.findIndex((line) => /^##\s/.test(line));

    if (index === -1) {
        return `${existing.trimEnd()}\n\n${section.trim()}\n`;
    }

    const before = lines.slice(0, index).join('\n').trimEnd();
    const after = lines.slice(index).join('\n').trimStart();

    return `${before}\n\n${section.trim()}\n\n${after}`;
}

export function checkChangelog(text, version) {
    if (!text) {
        return 'CHANGELOG.md is missing. Run `npm run release`.';
    }

    const lines = text.replace(/\r\n/g, '\n').split('\n');
    const index = lines.findIndex((line) => /^##\s/.test(line));

    if (index === -1) {
        return 'CHANGELOG.md has no release section. Run `npm run release`.';
    }

    const match = CHANGELOG_HEADING.exec(lines[index].trim());
    if (!match) {
        return 'The first section of CHANGELOG.md must look like "## [0.2.0] - 2026-12-28".';
    }
    if (match[1] !== version) {
        return `The first section of CHANGELOG.md is ${match[1]}, but Cargo.toml has ${version}. Run \`npm run release\`.`;
    }

    let end = lines.findIndex((line, i) => i > index && /^##\s/.test(line));
    if (end === -1) {
        end = lines.length;
    }
    if (!lines.slice(index + 1, end).some((line) => /^\s*[-*]\s+\S/.test(line))) {
        return `The changelog section ${version} has no entries.`;
    }

    return null;
}

export function readCommits(base, cwd = process.cwd()) {
    const raw = git(['log', '--format=%H%x1f%P%x1f%s%x1f%b%x1e', `${base}..HEAD`], cwd);
    const commits = [];

    for (const record of raw.split('\x1e')) {
        const text = record.replace(/^\n+/, '');
        if (text.trim() === '') {
            continue;
        }
        const fields = text.split('\x1f');
        const hash = fields[0].trim();
        const parents = fields[1].trim().split(/\s+/).filter(Boolean);
        const subject = fields[2].trim();
        const body = fields.slice(3).join('\x1f').trim();

        // Merge commits do not release code of their own.
        if (parents.length <= 1) {
            commits.push({ hash, subject, body });
        }
    }

    return commits;
}

function readAt(ref, path) {
    try {
        return git(['show', `${ref}:${path}`]);
    } catch {
        return null;
    }
}

export function parseArgs(argv, env = process.env) {
    const options = {
        check: false,
        base: env.BASE_SHA || 'origin/master',
        bump: null,
        date: new Date().toISOString().slice(0, 10),
    };

    for (let i = 0; i < argv.length; i++) {
        const arg = argv[i];

        if (arg === '--check') {
            options.check = true;
        } else if (arg === '--base') {
            options.base = argv[++i] ?? '';
        } else if (arg === '--bump') {
            options.bump = argv[++i] ?? '';
        } else if (arg === '--date') {
            options.date = argv[++i] ?? '';
        } else if (arg === '--help' || arg === '-h') {
            options.help = true;
        } else {
            throw new Error(`Unknown argument: ${arg}`);
        }
    }

    if (!options.base) {
        throw new Error('Give a base ref with --base.');
    }
    if (!/^\d{4}-\d{2}-\d{2}$/.test(options.date)) {
        throw new Error('Give a date as YYYY-MM-DD.');
    }
    if (options.bump && !BUMP_TYPES.includes(options.bump)) {
        throw new Error(`Give a bump of patch, minor or major, not "${String(options.bump)}".`);
    }

    return options;
}

function fail(errors) {
    for (const error of errors) {
        process.stderr.write(`Release check failed: ${error}\n`);
    }
    process.exit(1);
}

function runCheck(options) {
    const errors = [];
    const commits = readCommits(options.base);
    const result = validateCommits(commits);
    errors.push(...result.errors);

    if (commits.length === 0) {
        errors.push(`No commits between ${options.base} and HEAD. Make the changes in a commit first.`);
    }

    const baseCargo = readAt(options.base, CARGO);
    if (!baseCargo) {
        errors.push(`Cannot read ${CARGO} at ${options.base}.`);
    }

    const cargo = existsSync(CARGO) ? readFileSync(CARGO, 'utf8') : null;
    const lock = existsSync(LOCK) ? readFileSync(LOCK, 'utf8') : null;
    let oldVersion = null;
    let name = null;
    let newVersion = null;

    if (baseCargo) {
        try {
            oldVersion = packageFields(baseCargo).version;
            name = packageFields(baseCargo).name;
        } catch (error) {
            errors.push(error.message);
        }
    }

    if (!cargo) {
        errors.push('Cargo.toml is missing.');
    } else {
        try {
            const current = packageFields(cargo);
            newVersion = current.version;
            name = current.name;
        } catch (error) {
            errors.push(error.message);
        }
    }

    if (oldVersion && newVersion) {
        if (!isVersion(newVersion)) {
            errors.push(`Cargo.toml version "${newVersion}" is not a semantic version.`);
        } else if (compareVersions(newVersion, oldVersion) <= 0) {
            errors.push(`Cargo.toml version must be more than ${oldVersion}. Run \`npm run release\`.`);
        } else {
            const expected = bumpVersion(oldVersion, result.required);
            if (compareVersions(newVersion, expected) < 0) {
                errors.push(
                    `The commits need at least version ${expected} (${result.required}). Run \`npm run release\`.`,
                );
            }
        }
    }

    if (newVersion && name) {
        if (!lock) {
            errors.push('Cargo.lock is missing.');
        } else {
            const lockVersion = lockPackageVersion(lock, name);
            if (lockVersion !== newVersion) {
                errors.push(
                    `Cargo.lock has version ${lockVersion ?? 'none'}, but Cargo.toml has ${newVersion}. Run \`npm run release\`.`,
                );
            }
        }
    }

    if (newVersion) {
        const changelog = existsSync(CHANGELOG) ? readFileSync(CHANGELOG, 'utf8') : null;
        const baseChangelog = readAt(options.base, CHANGELOG);
        const changelogError = checkChangelog(changelog, newVersion);
        if (changelogError) {
            errors.push(changelogError);
        } else if (baseChangelog === changelog) {
            errors.push('CHANGELOG.md has no change for this release. Run `npm run release`.');
        }
    }

    if (errors.length > 0) {
        fail(errors);
    }

    process.stdout.write(
        `Release check passed: ${oldVersion} -> ${newVersion}, ${commits.length} conventional commit(s), CHANGELOG.md updated.\n`,
    );
}

function runRelease(options) {
    const commits = readCommits(options.base);
    const result = validateCommits(commits);

    if (commits.length === 0) {
        result.errors.push(`No commits between ${options.base} and HEAD. Make the changes in a commit first.`);
    }
    if (result.errors.length > 0) {
        fail(result.errors);
    }

    const cargo = readFileSync(CARGO, 'utf8');
    const { name, version } = packageFields(cargo);
    if (!isVersion(version)) {
        fail([`Cargo.toml version "${version}" is not a semantic version.`]);
    }

    const bump = options.bump ?? result.required;
    if (BUMP_RANK[bump] < BUMP_RANK[result.required]) {
        fail([`The commits need a ${result.required} version bump, not ${bump}.`]);
    }

    const next = bumpVersion(version, bump);
    const section = renderChangelogSection(next, options.date, result.entries);

    writeFileSync(CARGO, setPackageVersion(cargo, next));
    if (existsSync(LOCK)) {
        writeFileSync(LOCK, setLockPackageVersion(readFileSync(LOCK, 'utf8'), name, next));
    }
    const changelog = existsSync(CHANGELOG) ? readFileSync(CHANGELOG, 'utf8') : null;
    writeFileSync(CHANGELOG, prependChangelog(changelog, section));

    process.stdout.write(
        `Released ${next} with ${commits.length} commit(s). Cargo.toml${existsSync(LOCK) ? ', Cargo.lock' : ''} and CHANGELOG.md now hold the release.\n`,
    );
}

function usage() {
    process.stdout.write(
        'Usage:\n' +
            '  npm run release                  Bump Cargo.toml, Cargo.lock and CHANGELOG.md from the commits since origin/master\n' +
            '  npm run release:check            Check a pull request for a conventional commit history, a version bump and a changelog\n' +
            '\nOptions:\n' +
            '  --base <ref>                     Base commit or branch (default: $BASE_SHA or origin/master)\n' +
            '  --bump patch|minor|major         Force a bump that is not lower than the commits need\n' +
            '  --date YYYY-MM-DD                Date of the changelog entry (default: today)\n' +
            '  --check                          Check the release, do not write files\n',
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

    try {
        if (options.check) {
            runCheck(options);
        } else {
            runRelease(options);
        }
    } catch (error) {
        process.stderr.write(`Release failed: ${error.message}\n`);
        process.exit(1);
    }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main();
}
