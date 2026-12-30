# [![Toolsite. Build apps with AI. Host them yourself.](assets/brand/readme.png)](docs/getting-started.md)

**Toolsite is a self-hosted app platform for AI assistants.** Point your AI at one URL, ask it to build something, and open the link it sends back. Your apps run on your server, on your domain. You decide who can use them.

[**Build your first app →**](docs/getting-started.md) · [All deployment options](deploy/README.md) · [Working examples](examples/) · [Full reference](docs/reference.md)

[![Docker Compose](assets/brand/deploy/compose.svg)](deploy/README.md#docker-compose) [![Railway](assets/brand/deploy/railway.svg)](deploy/railway/README.md) [![Coolify](assets/brand/deploy/coolify.svg)](deploy/README.md#coolify-and-dokploy) [![Downloads](assets/brand/deploy/downloads.svg)](deploy/README.md#native-downloads)

## From a prompt to a link

**1. Connect your AI.** Sign in to your Toolsite installation and select **Connect AI**. On an empty site the setup guide is already open. Copy the URL into an assistant that supports MCP, the Model Context Protocol.

```text
https://tools.example.com/mcp
```

Replace the example host with yours. [Claude](docs/getting-started.md#claude) · [Claude Code](docs/getting-started.md#claude-code) · [Codex CLI](docs/getting-started.md#codex-cli) · [ChatGPT](docs/getting-started.md#chatgpt)

**2. Ask for a working app.** Try this in a chat with Toolsite enabled.

> Use Toolsite to build a coffee calculator. Let me change the number of cups and the brew ratio, then show grams of coffee and water. Publish it as a new app in a project I can edit, keep the current access rules, and give me the link.

**3. Open the link and keep going.** Try changing the cup count. Then ask your assistant to add a cold brew preset and update the same URL. Anyone with access gets the new version when they reload.

![Toolsite's Apps page with two projects and seven apps, search, and the Connect AI button](docs/images/apps.png)

## What can you build?

| Ask for | What Toolsite provides | Example |
| --- | --- | --- |
| “Make a report I can send to the team.” | HTML or a built frontend, hosted at a stable URL | [Static report](examples/static-report/) |
| “Track orders and save edits across devices.” | An app database, migrations and a server-side WebAssembly handler | [Orders](examples/orders/) |
| “Give everyone a board that updates live.” | WebSockets and app sessions | [Live board](examples/live-board/) |
| “Let people upload photos and browse them later.” | Per-app file storage and access controls | [Photo gallery](examples/blob-gallery/) |

The same server accepts a publish request from the AI and serves the result to people. A small page can go up through MCP alone. An assistant with a shell can build a React bundle or compile a backend and upload it. For larger projects, point the assistant at your site's `/guide` and `/examples`.

## Run your own site

One container includes the MCP server, web host and local storage. Start with [Docker](docs/getting-started.md#start-a-site) or [Railway](deploy/railway/README.md). Find [native binaries, npm and Homebrew instructions](deploy/README.md#native-downloads) for your machine. Already have a site? Skip straight to [connecting an assistant](docs/getting-started.md#connect-your-assistant).

- **Publishing** follows the signed-in account's permissions. Give collaborators **Edit** on the project they work in.
- **Access** starts restricted on a new site. Apps can inherit a different rule from a project. Review **Access** before sharing a link.
- **Hosting** can use separate app subdomains. Use [subdomain mode](docs/reference.md#subdomain-mode) when publishers don't all trust each other. Keep public demos and internal data on [separate installations](docs/isolation.md).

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
