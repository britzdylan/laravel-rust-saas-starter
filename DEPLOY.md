# Deploying with Easypanel

One Docker image runs as three App services in the same Easypanel project. Postgres and Redis
run as their own services in that project, or as external hosts.

| Service     | Command override            | Domain | Storage mount   |
|-------------|-----------------------------|--------|-----------------|
| `web`       | none (migrates, then serves)| yes, port `8000` | Volume at `/app/storage` |
| `queue`     | `app queue:work`            | no     | same volume, if jobs touch files |
| `scheduler` | `app schedule:work`         | no     | none            |

The application has no scheduled tasks yet, so `scheduler` does no work until you add one.

## Each service

1. **Source:** this Git repository, Build Path `/`.
2. **Build:** Dockerfile, path `Dockerfile`.
3. **Environment:** paste `.env.production.example` and fill in the blanks. Use the same `APP_KEY`
   in all three services. Easypanel also passes these values to the build as build arguments,
   but the Dockerfile declares no `ARG`s, so none of them end up in the image.
4. **Deploy:** set the command override for `queue` and `scheduler`. Leave it empty for `web`.
5. **Domains (web only):** add your domain with HTTPS on, pointing at port `8000`. Traefik issues
   the certificate.

Deploy `queue` and `scheduler` whenever you deploy `web`, so they run the same build.

## Notes

- **Migrations** run each time `web` starts, before it accepts requests.
- **Build time:** a release build takes a few minutes and uses a lot of memory. If the server
  is small, build the image in CI, push it to a registry, and use Easypanel's Docker Image source
  instead.

## Storage

Uploaded files (such as user avatars) are written to the default disk configured by
`FILESYSTEM_DISK`.

- **Single-host deploy (`local`, default):** keep `FILESYSTEM_DISK=local` and mount a persistent
  volume at `/app/storage` on `web` (and the same volume on `queue` if jobs touch files). Files live
  under `storage/app/private/users/<id>/` and are served inline by the app at `/users/{id}/avatar`.
  Do not use the `local` disk across multiple `web` replicas or containers without shared storage.
- **Multi-instance / stateless deploy (`s3`):** `Cargo.toml` does not enable the `s3` Cargo feature
  by default (its current features are `["database-postgres", "redis", "sqs", "opentelemetry"]`).
  Add `"s3"` to the `laravel-rust` dependency features in `Cargo.toml`, rebuild the Docker image,
  and set `FILESYSTEM_DISK=s3` along with the variables below.

| Variable | Default | Purpose |
| --- | --- | --- |
| `FILESYSTEM_DISK` | `local` | Default disk (`local` or `s3`). |
| `AWS_BUCKET` | none | Bucket name (required when `FILESYSTEM_DISK=s3`). |
| `AWS_DEFAULT_REGION` | `us-east-1` | Bucket region. |
| `AWS_ACCESS_KEY_ID` | none | Optional access key ID. Without both key variables, the AWS SDK default credential chain (such as an IAM role) is used. |
| `AWS_SECRET_ACCESS_KEY` | none | Optional secret access key, paired with `AWS_ACCESS_KEY_ID`. |
| `AWS_SESSION_TOKEN` | none | Optional session token for temporary credentials. |
| `AWS_ENDPOINT` | none | Optional endpoint for S3-compatible stores (Cloudflare R2, DigitalOcean Spaces, MinIO). |
| `AWS_USE_PATH_STYLE_ENDPOINT` | `false` | Set `true` for MinIO or other path-style providers. |
| `AWS_PREFIX` | empty | Optional object key prefix. |
| `AWS_URL` | none | Optional public or CDN base URL. |

## Health checks

Only `web` serves HTTP, so only `web` has these.

| Path | Use it for | Answer |
|------|------------|--------|
| `/up` | Liveness: restart the service when it fails. | 200 while the app runs. It does not check Postgres or Redis, and it accepts any `Host` header. |
| `/ready` | Readiness: send an alert, or hold traffic. | 200 when Postgres answers, and Redis too if the cache, session or queue driver uses it. Else 503. |

- `/ready` needs the domain from `APP_URL` as the `Host` header. The app answers 400 to any other
  host.
- A 503 answer shows no connection details. The log has the cause.
- Do not use `/ready` for liveness. A database outage would then restart `web` again and again.

## Logs

The image writes one JSON object for each line to stderr (`LOG_FORMAT=json`). Easypanel shows them
in the logs of each service.

- A line from a web or API request has the request ID and, after sign-in, `context.user_id`. The
  lines of the jobs that the request queues have `context.request_id` and `context.user_id` too.
- A job line has `job.name`. A job that fails for good is an `error` line with the error.
- Each response has its request ID in the `X-Request-Id` header.
- To also log one line for each request, set `LOG_LEVEL=info,laravel::request=debug`.

## Traces

The app sends OpenTelemetry traces only when an OTLP endpoint is set. To use them, set these in all
three services:

- `OTEL_EXPORTER_OTLP_ENDPOINT` (the base URL of a collector) or
  `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` (the full URL).
- `OTEL_EXPORTER_OTLP_TRACES_HEADERS`, if the service needs a key.

Traces and error logs hold request paths as they are. The path of a password reset link holds its
token (`/reset-password/{token}`), so give access to these tools only to people who you trust with
accounts.
