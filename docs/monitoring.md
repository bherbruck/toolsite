# Monitor platform requests

Toolsite emits one `INFO` event on the `toolsite::audit` tracing target when
a selected HTTP request returns a response. The default log level includes
these events. If you filter logs with `RUST_LOG`, include
`toolsite::audit=info` alongside your existing directives. For example,
`RUST_LOG=warn,toolsite::audit=info` keeps warnings and errors across
Toolsite and also records these events.

```text
INFO toolsite::audit: http_response category=admin route=/admin/access method=POST status=403
INFO toolsite::audit: http_response category=auth route=/auth/callback/{provider} method=GET status=303
INFO toolsite::audit: http_response category=publish route=/upload/{ticket}/{*sub} method=PUT status=200
```

| Category | Requests included |
| --- | --- |
| `admin` | POST requests under `/admin/`, including permissions, roles, MFA resets and repository settings |
| `auth` | Sign-in, MFA and account form submissions, OAuth registration, consent and token submissions, provider redirects and callbacks, logout, handoff, landing and preview links |
| `publish` | Upload and deployment writes, plus GitHub webhook deliveries |
| `settings` | Submissions to the settings form |

The route comes from Axum's matched template. These events omit raw paths,
query strings, request and response bodies, headers, identities and IPs.
Unmatched routes, ordinary app traffic, visitor blob uploads and MCP tool
calls are outside this stream. Other log targets and reverse proxies can
include identifiable data. Restrict access, set a retention period and
filter on the tracing target before forwarding these events.

## Sign-in diagnostics

Toolsite's provider sign-in logs identify the configured provider and the
stage that failed. They omit raw provider errors and email addresses.
Successful identity checks use a local user ID. An accepted provider
identity can still require a Toolsite code before a session starts.

MFA and OAuth revocation events use local user IDs. For a web admin MFA
reset, use `admin_id` and `user_id` to identify the administrator and the
affected account. Update any log filters that previously used email fields.
IDs can still be linked to people. Other events, including account creation,
can contain email addresses. Keep full logs private and exclude query strings
from proxy logs.

## Local warnings

Toolsite also writes `WARN` events to `toolsite::audit`. Filter on the
`alert` field in your log collector to route notifications. Toolsite does
not send external notifications or block requests based on these counts.

| Alert | Trigger | What to check |
| --- | --- | --- |
| `privileged_admin_request` | Every POST response for `/admin/platform-role`, `/admin/mfa-reset` or `/admin/permissions/lock`, including refusals | Compare the route and status with planned work. Confirm roles, MFA state or permissions in the admin pages. |
| `auth_http_errors` | 10 responses with status 400, 401, 403 or 429 across the auth category in five minutes | Group the recent response events by route and status. Check provider availability and configuration changes. |
| `publish_http_errors` | 3 responses with a 5xx status across the publish category in five minutes | Compare with deployment jobs, webhook delivery records and storage health. |

Each process keeps one fixed window per error category. The first qualifying
response starts that category's five-minute window. Reaching the threshold
triggers one warning. Further errors in the same window count only in the
individual response logs. After expiry, the next qualifying response starts
a fresh window. Restarting the process resets both counters. For a site
with multiple replicas, aggregate the `INFO` events from all of them to
detect problems spread across processes or window boundaries.

A status describes the HTTP response, including early responses from host
and page guards. A 200 can display a form error. A redirect can lead to
another sign-in step. Webhook acceptance can precede background work.
Confirm the resulting state separately. These events cannot attribute a
change to a person or prove that an operation completed.
