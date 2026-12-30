# [![Toolsite. Build apps with AI. Manage them in one place.](assets/brand/readme.png)](docs/getting-started.md)

**Build the app you need. Skip another subscription.**

Toolsite lets the people who do the work build their own internal apps with AI. Your warehouse team can describe how they approve rush orders, open the app their assistant builds, and ask for changes as they use it.

IT runs Toolsite on your infrastructure and manages sign-in, apps, and permissions across the company. When the next team needs a shift planner or a sales dashboard, they can build it on the same site.

[**Try it locally**](#on-your-computer) · [**Deploy for a team**](#on-a-server) · [**Connect your AI**](#connect-your-ai) · [Browse examples](examples/)

![Toolsite's Apps page showing Finance, Operations and Sales projects alongside six restricted apps](docs/images/apps.png)

## Get started with an AI agent

Already have a Toolsite account? [Connect your AI](#connect-your-ai). Otherwise, give one of these prompts to a coding agent with terminal access.

### On your computer

Use this for a trial with Docker and an assistant running on the same computer.

> Set up Toolsite on this computer. Follow the Local steps in docs/agent-setup.md at https://github.com/bherbruck/toolsite. Keep it accessible only from this computer. Check that it works, show me how to create my admin account privately, and give me the site and connector URLs.

### On a server

Choose this for a team or an assistant that connects from the cloud.

> Help me deploy Toolsite using the Remote steps in docs/agent-setup.md at https://github.com/bherbruck/toolsite. Ask which host and domain to use. Check with me before spending money or changing DNS. Set up HTTPS and persistent storage, keep access restricted, and verify the site. Show me how to create my admin account privately and connect my AI.

[Agent setup guide](docs/agent-setup.md) · [Manual setup](docs/getting-started.md#start-a-site) · [All deployment options](deploy/README.md)

[![Docker Compose](assets/brand/deploy/compose.svg)](deploy/README.md#docker-compose) [![Railway](assets/brand/deploy/railway.svg)](deploy/railway/README.md) [![Coolify](assets/brand/deploy/coolify.svg)](deploy/README.md#coolify-and-dokploy) [![Downloads](assets/brand/deploy/downloads.svg)](deploy/README.md#native-downloads)

## Connect your AI

Sign in to Toolsite, select **Connect AI**, and copy the URL. Add it as an MCP connector in your assistant and approve access in your browser.

[Claude](docs/getting-started.md#claude) · [Claude Code](docs/getting-started.md#claude-code) · [Codex CLI](docs/getting-started.md#codex-cli) · [ChatGPT](docs/getting-started.md#chatgpt) · [Other clients](docs/getting-started.md#another-mcp-client)

For a quick first app, [build a coffee calculator in chat](docs/getting-started.md#publish-a-coffee-calculator). For an app with a database and approval rules, try the following with a coding agent that can run build commands.

## Build an app around your workflow

> Use Toolsite’s Orders example to build an order entry app. Let people save drafts, see totals, and submit orders for approval. Publish it as a new app in a restricted project I can edit. Keep the project’s access rules and send me the link.

![The included Orders example with sample orders, line items, totals and an approval queue](docs/images/orders.png)

Save a draft and submit it. Ask a project manager to give a reviewer the **approver** role in the app. Once you’ve tried the workflow, tell your agent what your team does differently.

> Add a rush checkbox. Require a reason for rush orders and put them at the top of the approval queue. Test both kinds of orders and update the same app at the same link.

Teammates can also connect their assistants to the [Orders app](examples/orders/) through [its own MCP connector](docs/reference.md#app-tools) and ask **“Start an order for ten standard pallets for Northwind Supply. Leave it in draft.”** The app runs that action as the signed-in teammate.

## How IT manages the apps

- **One directory.** Organize apps into [projects](docs/reference.md#projects-and-scopes). Give staff **View**, builders **Edit**, and team leads **Manage**. An assistant publishes with its user's permissions.
- **SSO is included.** Connect [Microsoft Entra, Google, GitHub, or another OpenID Connect provider](docs/reference.md#signing-in-with-a-provider).
- **Restricted by default.** Review each app's **Access** before sharing. Use [separate app subdomains](docs/reference.md#subdomain-mode) when publishers don't all trust each other. Keep [public demos separate from internal data](docs/isolation.md).

## What else can you build?

Try a [live team board](examples/live-board/), a [photo library](examples/blob-gallery/), or an [inventory tool](examples/inventory-policies/) that staff use entirely through chat. Apps can serve HTTP routes, run [scheduled jobs](docs/reference.md#scheduled-work), and handle [TCP or UDP traffic](docs/reference.md#tcp-and-udp) on ports the site owner assigns.

## Documentation

| I want to… | Read |
| --- | --- |
| Set up my assistant or fix a connection | [Getting started](docs/getting-started.md) · [Troubleshooting](docs/getting-started.md#troubleshooting) |
| Give an agent the build instructions | [Agent guide](templates/guide.md) · [Toolsite skill](.claude/skills/toolsite/SKILL.md) |
| Publish from a terminal or connect a repository | [CLI](docs/reference.md#the-cli) · [Publishing](docs/reference.md#publishing) · [GitHub](docs/reference.md#github) |
| Add data and backend logic | [Server-side code](docs/reference.md#server-side-code) · [Files](docs/reference.md#files) · [Scheduled work](docs/reference.md#scheduled-work) |
| Manage who can do what | [Accounts](docs/reference.md#accounts) · [Projects](docs/reference.md#projects-and-scopes) · [Access](docs/reference.md#gates) |
| Operate a site | [Deployment checks](docs/reference.md#deployment-checks) · [Configuration](docs/reference.md#environment-variables) · [Backups](docs/backup.md) · [Monitoring](docs/monitoring.md) |
| Use the logo or share Toolsite | [Brand assets](assets/brand/) |

## License

**You can sell your apps and keep their source private.** Toolsite uses [AGPL-3.0-only](LICENSE) with an [application exception](APPLICATION-EXCEPTION.md). The WIT contract, starter code and Toolsite-authored examples use the [MIT License](LICENSE-MIT). See [licensing and commercial hosting](LICENSING.md) for details.
