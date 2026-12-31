# Toolsite Demo

[Open the demo](https://demo.toolsite.ai) or see the [deployed branch](https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai). This branch is specific to the hosted showcase. Use main for regular installations.

Visitors can create a demo username and password without using a real email address. Internally the username has a reserved @demo.invalid suffix. No recovery email is sent. Use a unique password and sample data only. Real provider email addresses and password handles are separate identities. The demo keeps account records on the private volume. Each work app below has its own SQLite database on the demo volume, with a table for each kind of record. The schemas are numbered migrations in [demo/business/migrations](business/migrations), applied with Toolsite's `app_migrations` tool. Saving writes only the records you changed, and the browser then downloads only what is new.

## Compare scenarios

Enter exact values or drag the sliders. Save a baseline, change an assumption and compare the results. You can restore any of ten saved scenarios per calculator. Reloading resets the current inputs. Saved scenarios stay in the current browser tab until you remove them or end the session.

- **Dispatch** routes 18 deliveries across two to five vans. Drag a stop to another van, close a bridge or add traffic, then select **Optimize routes** to search for fewer late stops and less driving. Play the morning to watch the vans run the plan.
- **Pressroom** schedules 18 orders on four presses, with wash-ups between ink colors and downtime on press 2. Drag orders between presses, compare simple rules or select **Optimize schedule**.
- **Runway** forecasts 13 weeks of cash with a range from 600 simulated quarters. Drag the purchase to another week, add hires and see the earliest week the purchase is safe.

## Work apps

Press **Ctrl K** or **⌘ K** to find a page or record. Open **Quick guide** in the sidebar for a walkthrough.

- [Planner](https://demo.toolsite.ai/p/planner/) opens with three linked projects. Drag cards and columns on the Kanban board. Move a Gantt bar or drag either end to reschedule, and dependent tasks move with it. The critical path is highlighted, and changes can be undone. Open a task to assign a teammate, add a checklist, set dependencies and estimate hours. Check Workload for each person's weekly load, overdue work and blocked tasks.
- [Ledger](https://demo.toolsite.ai/p/ledger/) opens on a dashboard with six months of sample books. It records itemized USD invoices and partial payments as balanced journal entries. Print an invoice, check customer aging, reconcile the sample bank statement, compare monthly profit or export a dated financial report. Correct mistakes with a reversing entry.
- [Stockroom](https://demo.toolsite.ai/p/stockroom/) tracks quantities, bins, reorder points and supplier orders for 24 products. Reorder suggestions use recent sales and days of cover. Drag products between bins on the floor map. Receive a partial shipment, count a shelf or print QR labels. In **Scan barcode**, allow camera access or enter a SKU with a USB scanner or keyboard. Try `LT-200`. Review the item before receiving or issuing stock. The browser decodes images locally. Orders stay in the demo.

### Reset the samples

Each app starts with sample data. A scheduled job clears every workspace at 08:00 UTC each night, and the next visit loads fresh samples dated around that day. Members and accounts stay. The workspace owner can also open **Sample data** to start over at any time.

### Invite a teammate

Each workspace starts private. Open **Team** in Planner or **Members** in Ledger and Stockroom. Select **Create invite code** and send it to a signed-in teammate. They can choose **Join another workspace** in Planner or **Join workspace** in the other apps. Codes expire after one hour. Generating a new code replaces the previous one.

Everyone who joins can see the workspace’s records and demo usernames. Members can edit all projects in a shared Planner workspace or add entries to the shared journal. Changes sync over WebSockets. Invite only people you trust. Two people can edit different tasks at the same time. If they edit the same one, the second save is refused and the latest version loads. Workspaces have no member or record limit. Use sample data only, since records are cleared each night.

Each work app offers a read-only MCP tool for the signed-in user's workspaces. Pass the `board` ID for a shared workspace. Balances, stock and open orders are calculated in SQL.

Each of the three calculators uses the same WebAssembly component for its UI and its read-only MCP calculation. Open **Connect AI** inside an app to connect to its own OAuth-protected endpoint. No download is needed. The personal connector at https://demo.toolsite.ai/me/mcp can also call app tools with the visitor's existing rights.

## Multiplayer

- [Ridge Rally](https://demo.toolsite.ai/p/rally/) runs a three-lap desert circuit. Drive through the gold gates in order.
- [Beacon Bay](https://demo.toolsite.ai/p/beacons/) is a speedboat race around five islands to collect ten crystals. Watch the map for respawns.
- [Skyline](https://demo.toolsite.ai/p/skyline/) starts a flight against a training drone until another pilot joins. Hold Space to fire when the sight turns amber. Five hits down a plane. The first pilot to five takedowns wins.

In Rally and Beacon Bay, computer drivers fill the field to four and leave as people join. They use the same controls as a player and ease off when they are far ahead. The grid waits until someone accelerates, then counts down. After the winner finishes, others have 20 seconds to place in Rally.

Tap to adjust your direction and hold for a tighter turn. Use the arrow keys, WASD or touch controls. Hold Space or the lightning button while accelerating to boost. Press M to mute.

The games match up to six players automatically. For a separate match, choose **Play with friends** (**Invite** in Skyline), then **Start a new room**. Share the link or eight-character code. Sign in before opening an invite link. Rooms use temporary callsigns, with no email addresses or chat.

### Fly Skyline

Choose **Flight** to try a solo lesson or free flight. Practice runs in your browser. You can pause with P and restart with R.

- **Takeoff**. Hold Shift for full power. At 84 knots, pull back gently with S or ↓.
- **Landing**. Start on final approach to runway 36. Keep the wings level and aim for about 105 knots. Descend at less than 1,180 feet per minute. After touchdown, hold B until power reaches idle to brake.
- **Free flight**. Bank with A/D or ←/→. Roll the other way to level the wings. Push W or ↑ to lower the nose and pull S or ↓ to raise it. Use Q/E for rudder. Shift adds power and B reduces it. C changes camera and M toggles sound. On touchscreens, drag the stick and hold + or − to set power.

The simplified flight model includes lift, drag, stalls and inverted flight. There is no automatic leveling. Watch airspeed when climbing and lower the nose to recover from a stall.

### How multiplayer works

Each game runs its own resident WebAssembly handler. The server sends room snapshots over WebSockets ten times per second, with five physics steps per tick for Skyline and four movement steps for the races. The browser predicts local motion between snapshots and interpolates other players from buffered positions. The arena code runs the computer drivers too, so every player sees the same race. Inputs go out on changes and periodic refreshes. The server decides scores. Closing the tab drops that player. Restarting the demo clears active matches. All sound is synthesized in the browser. Three.js and its MIT license ship with all three games.

## Deployment

Build the root Dockerfile on the demo/toolsite-ai branch. The service listens on PORT=8080 and responds on /healthz. Mount a dedicated persistent volume at /data. The startup script refreshes only the calculators, the games and their sidecars. It preserves .site including accounts and the server-generated site key.

The visitor registration flow requires TOOLSITE_DEMO=1, TOOLSITE_BASE_URL=https://demo.toolsite.ai and TOOLSITE_DEFAULT_ACCESS=authenticated together. Keep TOOLSITE_REQUIRE_MFA=admins. No static publishing token is needed. The signup and sign-in forms use the built-in hashing, sessions and MFA path. The deployment limits simultaneous password checks and registration attempts. New accounts have no publishing grants. Password registrations stop at 5,000 accounts.

### Publish the work apps

Planner, Ledger and Stockroom are published over MCP, like any Toolsite app, and a redeploy leaves them alone. Connect https://demo.toolsite.ai/mcp with an admin account. For each app:

1. Send the files in `demo/business/migrations/shared` and `demo/business/migrations/<app>` together with `app_migrations`. Each runs once. Add a numbered file for a later change and never edit one that has run.
2. Run `sh demo/business/bundle.sh <app> <folder>` after `npm ci --ignore-scripts` in `demo/games`, and build the handler with the command under Tests.
3. Call `create_upload` for the app. Upload the folder with `?bundle`, the handler with `?handler`, `<app>.toml` with `?manifest` and `<app>.icon` with `?icon`. The manifest sets access, the live socket, the AI tool and the nightly job.

## Provider setup

Create dedicated web OAuth clients for Toolsite Demo with https://demo.toolsite.ai as the home page. Choose basic identity and verified email access only. Add both variables per provider as private service variables in Railway. Keep the secrets out of Git and browser code.

| Provider | Authorized callback | Client ID variable | Secret variable |
| --- | --- | --- | --- |
| [Google](https://console.cloud.google.com/auth/clients?project=toolsite-demo) | https://demo.toolsite.ai/auth/callback/google | TOOLSITE_LOGIN_GOOGLE_CLIENT_ID | TOOLSITE_LOGIN_GOOGLE_CLIENT_SECRET |
| [GitHub OAuth App](https://github.com/settings/applications/new) | https://demo.toolsite.ai/auth/callback/github | TOOLSITE_LOGIN_GITHUB_CLIENT_ID | TOOLSITE_LOGIN_GITHUB_CLIENT_SECRET |

For Google, use an external audience and a support address approved for display. Enable production access when ready for public sign-in. For GitHub, use an OAuth App for sign-in. No repository access or GitHub App installation is needed. Redeploy and verify each option with a fresh visitor. Verified provider emails can create non-admin accounts on this demo only.

## Tests

Run `node --test demo/games/tests/*.test.*js` with Node 22.7 or newer to check browser prediction, uneven packet delivery and solo flight. `demo/games/tests/paths.json` holds one recorded drive per racing game. The browser and Rust tests both replay it, so a change to the driving physics on one side fails until the other matches. Run `cargo test --locked --manifest-path demo/handler/Cargo.toml --examples` to check game mechanics and the data rules, which run each app's SQL against SQLite. Run `TOOLSITE_DEMO=1 cargo test --locked --test hosted_demo` for the visitor lifecycle and `cargo test --locked --test hosted_demo` for the disabled flow. Build the calculation component with `cargo build --manifest-path demo/handler/Cargo.toml --locked --release --lib --examples --target wasm32-wasip2`.
