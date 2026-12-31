# Laravel for Rust SaaS starter

A starting point for a SaaS product, built with [Laravel for Rust](https://laravel.com/rust/docs), Inertia, React,
TypeScript and Tailwind CSS.

It has sign-up, sign-in, email verification, password reset, a JSON API for the same, and translations. The rest of
the plan is in the [tracking issue](https://github.com/britzdylan/laravel-rust-saas-starter/issues/2).

## Requirements

- [rustup](https://rustup.rs). `rust-toolchain.toml` selects the Rust version.
- A C and C++ compiler, CMake and make.
- Node.js 22.18 or later in version 22, 24.11 or later in version 24, or 26 or later.
- Docker with Docker Compose.

On Debian or Ubuntu, this command installs the compilers and CMake:

```bash
sudo apt-get install -y build-essential cmake
```

On macOS:

```bash
xcode-select --install
brew install cmake
```

## Set up

Do these steps once, in the folder of the project.

1. Get the code.

    ```bash
    git clone https://github.com/britzdylan/laravel-rust-saas-starter.git
    cd laravel-rust-saas-starter
    ```

2. Install the Rust version and the Node packages.

    ```bash
    rustup toolchain install
    npm ci
    ```

3. Make your settings file and its application key.

    ```bash
    cp .env.example .env
    cargo run -- key:generate
    ```

    The first build takes a few minutes.

4. Start Postgres and Mailpit. The command uses `sudo`.

    ```bash
    npm run services:up
    ```

5. Make the tables and the test account.

    ```bash
    cargo run -- migrate
    cargo run -- db:seed
    ```

## Run

```bash
npm run dev
```

This starts the web server, the queue worker and Vite. Open <http://localhost:8000>.

| What         | Where                            |
| ------------ | -------------------------------- |
| Application  | <http://localhost:8000>          |
| Email inbox  | <http://localhost:8025>          |
| Postgres     | `127.0.0.1:5432`, database `laravel`, user `postgres`, no password |

The test account is verified:

- Email: `test@example.com`
- Password: `password`

The application sends no email outside your computer. Mailpit keeps each email, so you can open the links.

To erase the database and make the test account again:

```bash
cargo run -- migrate:fresh --seed
```

To stop the services:

```bash
npm run services:down
```

## Settings

`.env.example` lists the settings.

- `APP_NAME` is the name of your product. Pages, page titles, emails and the sender name use it.
- `APP_LOCALE` is the default language. See the translation rules in [`AGENTS.md`](AGENTS.md#translations).
- `API_KEY_PREFIX` is the start of each new API key. The default is `sk_`. A change affects only new keys.
- If port 5432 is not free, set `POSTGRES_PORT` and put the same port in `DATABASE_URL`.

## Webhook signature verification

Each webhook delivery is an HTTP `POST` with a JSON body. A receiver verifies the signature before it
trusts the request:

1. Keep the endpoint's signing secret from the `Signing secret` display on the team's Webhooks page.
   Use the whole displayed string, including the `whsec_` prefix, as UTF-8 key bytes.
2. Read the raw request body bytes. Do not parse and re-serialize the JSON before verifying.
3. Read `X-Webhook-Timestamp` as decimal Unix seconds. Reject the request when it differs from the
   receiver's current Unix time by more than 300 seconds.
4. Build the signed bytes `timestamp + "." + body` (the ASCII timestamp header text, one dot, then
   the exact body bytes).
5. Compute HMAC-SHA256 over those bytes with the secret and encode it as 64 lowercase hex
   characters. The expected header is `sha256=` followed by that hex string.
6. Compare the expected header with `X-Webhook-Signature` using a constant-time comparison. Accept
   only an exact match; reject otherwise.
7. Use `X-Webhook-Id` as the idempotency key to process each delivery once. `X-Webhook-Event` names
   the event.

### Headers

| Header | Value |
| --- | --- |
| `Content-Type` | `application/json` |
| `X-Webhook-Id` | decimal delivery ID |
| `X-Webhook-Event` | event name (`member.removed` or `webhook.test`) |
| `X-Webhook-Timestamp` | Unix seconds of the attempt, decimal |
| `X-Webhook-Signature` | `sha256=` followed by the lowercase hex HMAC-SHA256 of `<timestamp>.<raw body>` |

### Node.js example

```js
import { createHmac, timingSafeEqual } from "node:crypto";
import { createServer } from "node:http";

const secret = process.env.WEBHOOK_SECRET;
const seen = new Set();

createServer((request, response) => {
  const chunks = [];
  request.on("data", (chunk) => chunks.push(chunk));
  request.on("end", () => {
    const body = Buffer.concat(chunks);
    const timestamp = request.headers["x-webhook-timestamp"];
    const signature = request.headers["x-webhook-signature"];
    const id = request.headers["x-webhook-id"];
    const event = request.headers["x-webhook-event"];

    const now = Math.floor(Date.now() / 1000);
    if (!timestamp || Math.abs(now - Number(timestamp)) > 300) {
      response.writeHead(400).end("stale timestamp");
      return;
    }

    const signed = Buffer.concat([
      Buffer.from(timestamp + ".", "utf8"),
      body,
    ]);
    const expected =
      "sha256=" +
      createHmac("sha256", Buffer.from(secret, "utf8"))
        .update(signed)
        .digest("hex");

    const expectedBytes = Buffer.from(expected, "utf8");
    const signatureBytes = Buffer.from(signature ?? "", "utf8");
    if (
      expectedBytes.length !== signatureBytes.length ||
      !timingSafeEqual(expectedBytes, signatureBytes)
    ) {
      response.writeHead(401).end("invalid signature");
      return;
    }

    if (seen.has(id)) {
      response.writeHead(200).end();
      return;
    }
    seen.add(id);

    console.log("accepted", event, id);
    response.writeHead(200).end();
  });
}).listen(3000);
```

## Checks

CI is off while the product is in early development, so run the checks on your computer. The services must run for the
tests. The tests use numbered copies of the database, so your data stays.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run types:check
npm run check
npm run build
npm run test:e2e
```

### Browser test

A test in [`e2e/`](e2e) signs up in a real browser, reads the emails from Mailpit, signs in and resets the password.
Install the browser once:

```bash
npx playwright install --with-deps chromium
```

Start the services, then run the test:

```bash
npm run test:e2e
```

The command builds the app and runs it with a queue worker on port 8100. Each run makes one new account in your
database.

## Run an issue with agents

With [Claude Code](https://claude.com/claude-code), Codex or OpenCode, one command takes a GitHub issue to a pull request:

```bash
npm run issue -- 11              # Claude Code
npm run issue -- 11 --codex      # Codex
npm run issue -- 11 --opencode   # OpenCode
```

[`docs/agent-loop.md`](docs/agent-loop.md) explains the agents and the steps.

## Releases

Each pull request into `master` must have a release. Run the release command after the commits of the branch:

```bash
npm run release
```

It checks the conventional commits, bumps `Cargo.toml` and `Cargo.lock`, and adds the entry in `CHANGELOG.md`. Commit the result as `chore(release): <version>`. `.github/workflows/release.yml` runs `npm run release:check` on each pull request into `master` and fails when a release did not run. [`AGENTS.md`](AGENTS.md) has the rules.

## Project notes and deployment

- [`AGENTS.md`](AGENTS.md) has the folder layout and the conventions.
- [`DEPLOY.md`](DEPLOY.md) explains a deployment with Easypanel.

## License

[MIT](LICENSE.md)
