# Toolsite Demo

[Open the demo](https://demo.toolsite.ai) or see the [deployed branch](https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai). This branch is specific to the hosted showcase. Use main for regular installations.

Visitors can create a demo username and password without using a real email address. Internally the username has a reserved @demo.invalid suffix. No recovery email is sent. Use a unique password and sample data only. Real provider email addresses and password handles are separate identities. The demo keeps account records on the private volume. Use sample data only. The three calculators reset on reload. The work apps below store records in app-specific SQLite databases on the demo volume.

- Dispatch simulates six stops and compares 720 possible delivery orders.
- Pressroom schedules nine orders on three presses with planned downtime.
- Runway compares 13 weeks of cash flow under different payment assumptions.

## Work apps

- **Planner** starts with your own project. Select **Team → Create invite code** and give the code to another signed-in visitor. They use **Team → Join another project**. Codes expire after one hour and a new code replaces the previous one. Members can see each other's demo usernames and edit any task. Invite only people you trust. Board changes arrive over WebSockets. Drag column headers or focus them and use the left and right arrows. Drag a card by its grip, move a Gantt bar, drag either end to resize or open a task to type dates and select an assignee.
- **Ledger** records balanced USD entries in integer cents. Corrections post reversing entries. The trial balance and income statement include the entire journal.
- **Stockroom** tracks receipts and issues by SKU and bin with a fixed unit cost, reorder thresholds and a movement history.

Ledger and Stockroom are private to the current visitor. Each workspace supports up to 500 records or 128 KiB. These are small demos, with no guarantee of retention. Each work app provides a read-only MCP tool for the signed-in user's records.

Each of the three calculators uses the same WebAssembly component for its UI and its read-only MCP calculation. Open **Connect AI** inside an app to connect to its own OAuth-protected endpoint. No download is needed. The personal connector at https://demo.toolsite.ai/me/mcp can also call app tools with the visitor's existing rights.

## Multiplayer

- **Ridge Rally** runs a three-lap desert circuit. Drive through the gold gates in order.
- **Beacon Bay** is a speedboat race to collect ten crystals. Watch the map for respawns.

Use the arrow keys, WASD or touch controls. Hold Space or the lightning button while accelerating to boost. The games match up to six players automatically. For a separate match, choose **Play with friends → Start a new room** and share the link or eight-character code. Sign in before opening an invite link. Rooms use temporary color callsigns, with no email addresses or chat.

Each game runs its own resident WebAssembly handler on the demo server. The browser sends inputs over the app's WebSocket. The handler advances the simulation every 100 ms and sends the whole room a snapshot. Closing the tab drops that player. Restarting the demo clears active matches. Three.js and its MIT license ship with both games.

## Deployment

Build the root Dockerfile on the demo/toolsite-ai branch. The service listens on PORT=8080 and responds on /healthz. Mount a dedicated persistent volume at /data. The startup script refreshes only the shipped app bundles and their sidecars. It preserves .site including accounts and the server-generated site key.

The visitor registration flow requires TOOLSITE_DEMO=1, TOOLSITE_BASE_URL=https://demo.toolsite.ai and TOOLSITE_DEFAULT_ACCESS=authenticated together. Keep TOOLSITE_REQUIRE_MFA=admins. No static publishing token is needed. The signup and sign-in forms use the built-in hashing, sessions and MFA path. The deployment limits simultaneous password checks and registration attempts. New accounts have no publishing grants. Password registrations stop at 5,000 accounts.

## Provider setup

Create dedicated web OAuth clients for Toolsite Demo with https://demo.toolsite.ai as the home page. Choose basic identity and verified email access only. Add both variables per provider as private service variables in Railway. Keep the secrets out of Git and browser code.

| Provider | Authorized callback | Client ID variable | Secret variable |
| --- | --- | --- | --- |
| [Google](https://console.cloud.google.com/auth/clients?project=toolsite-demo) | https://demo.toolsite.ai/auth/callback/google | TOOLSITE_LOGIN_GOOGLE_CLIENT_ID | TOOLSITE_LOGIN_GOOGLE_CLIENT_SECRET |
| [GitHub OAuth App](https://github.com/settings/applications/new) | https://demo.toolsite.ai/auth/callback/github | TOOLSITE_LOGIN_GITHUB_CLIENT_ID | TOOLSITE_LOGIN_GITHUB_CLIENT_SECRET |

For Google, use an external audience and a support address approved for display. Enable production access when ready for public sign-in. For GitHub, use an OAuth App for sign-in. No repository access or GitHub App installation is needed. Redeploy and verify each option with a fresh visitor. Verified provider emails can create non-admin accounts on this demo only.

## Tests

Run `cargo test --locked --manifest-path demo/handler/Cargo.toml --examples` to check app data rules and game mechanics. Run `TOOLSITE_DEMO=1 cargo test --locked --test hosted_demo` for the visitor lifecycle and `cargo test --locked --test hosted_demo` for the disabled flow. Build the calculation component with `cargo build --manifest-path demo/handler/Cargo.toml --locked --release --lib --examples --target wasm32-wasip2`.
