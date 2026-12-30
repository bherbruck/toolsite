# [![Toolsite. Talk apps into existence.](assets/brand/readme.png)](docs/getting-started.md)

Toolsite is a self-hosted platform for internal apps. Describe an app to your AI assistant and it publishes a working version to Toolsite. Open the link, try it out and ask for changes in the same chat.

Your warehouse team can build its own order form without buying another subscription. IT decides who can publish apps and who can use them across the company.

[Try it locally](#on-your-computer) · [Deploy for a team](#on-a-server) · [Connect your AI](#connect-your-ai) · [Documentation](docs/)

![The Toolsite dashboard with Finance, Operations and Sales projects and six restricted apps](docs/images/apps.png)

## Get started with an AI agent

If your company already runs Toolsite, [connect your assistant](#connect-your-ai). Otherwise, copy one of these prompts into a coding agent with terminal access.

### On your computer

Run Docker and your agent on the same computer.

> Install Toolsite here using the local instructions at https://github.com/bherbruck/toolsite/blob/main/docs/agent-setup.md#local
>
> Keep it on localhost. Verify the installation and show me how to create my admin account privately. Give me the site and connector URLs.

### On a server

The Railway, Render and Vercel buttons open deployment templates. Review costs before confirming. The other buttons take you to setup instructions or downloads.

[![Deploy to Railway](assets/brand/deploy/railway.svg)](https://railway.com/new/template/TrkPi9)
[![Deploy to Render](assets/brand/deploy/render.svg)](https://render.com/deploy?repo=https://github.com/bherbruck/toolsite)
[![Deploy to Vercel](assets/brand/deploy/vercel.svg)](https://vercel.com/new/clone?repository-url=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel&env=PORT,TOOLSITE_BASE_URL,TOOLSITE_SECRET_KEY,DATABASE_URL,TOOLSITE_APPS_DATABASE_URL,TOOLSITE_BLOB_S3_ENDPOINT,TOOLSITE_BLOB_S3_BUCKET,TOOLSITE_BLOB_S3_REGION,TOOLSITE_BLOB_S3_ACCESS_KEY_ID,TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY&envDefaults=%7B%22PORT%22%3A%228080%22,%22TOOLSITE_BLOB_S3_REGION%22%3A%22auto%22%7D&envDescription=Use%20a%20stable%20HTTPS%20origin,%20two%20PostgreSQL%20servers%20and%20a%20private%20S3-compatible%20bucket.&envLink=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel%23settings)

[![Deploy to Fly.io](assets/brand/deploy/fly.svg)](deploy/README.md#flyio)
[![Deploy to Coolify](assets/brand/deploy/coolify.svg)](deploy/README.md#coolify)
[![Deploy to Dokploy](assets/brand/deploy/dokploy.svg)](deploy/README.md#dokploy)

[![Deploy to Kubernetes](assets/brand/deploy/helm.svg)](deploy/README.md#kubernetes)
[![Deploy to Docker/VPS](assets/brand/deploy/compose.svg)](deploy/README.md#docker-compose)
[![Download binaries](assets/brand/deploy/downloads.svg)](deploy/README.md#native-downloads)

Choose [Railway](deploy/railway/README.md) for separate PostgreSQL databases for Toolsite and your apps, or [Render](deploy/README.md#render) for one service with a persistent disk. [Vercel](deploy/vercel/README.md#deploy) runs HTTP apps and MCP on its beta Container Runtime. Bring two PostgreSQL services and an S3-compatible bucket. Choose a persistent server for SQLite, schedules or resident apps.

To have your agent deploy Toolsite, give it this prompt.

> Deploy Toolsite using https://github.com/bherbruck/toolsite/blob/main/docs/agent-setup.md#remote
>
> Ask me which server and domain to use. Get my approval before spending money or changing DNS. Verify HTTPS, persistent storage and restricted access. Show me how to create my admin account privately and connect my assistant.

For manual setup, see the [deployment guide](deploy/README.md).

### Connect your AI

Sign in to Toolsite and select **Connect AI**. Copy the URL, add it as an MCP connector in your assistant, and approve the connection in your browser.

[Claude](docs/getting-started.md#claude) · [Claude Code](docs/getting-started.md#claude-code) · [Codex CLI](docs/getting-started.md#codex-cli) · [ChatGPT](docs/getting-started.md#chatgpt) · [Other clients](docs/getting-started.md#another-mcp-client)

To check the connection, [publish a coffee calculator](docs/getting-started.md#publish-a-coffee-calculator) entirely in chat.

## Build an order form for the warehouse

The [Orders example](examples/orders/) includes a database and an approval queue. Give this prompt to a coding agent that can compile the backend.

> Use Toolsite's Orders example to make an app for our warehouse. We need to save drafts, see totals and submit orders to Finance. Publish it in a restricted project I can edit and send me the link.

![An order for pallets and stretch wrap, ready to submit for approval](docs/images/orders.png)

A project manager can open **Access** and give a reviewer in Finance the **approver** role. Submit a test order and ask them to check the queue. If rush orders are hard to spot, go back to the same chat.

> Let me mark an order as urgent and require a reason. Put urgent orders at the top of the queue. Keep the same link.

The app also has [its own MCP connector](docs/reference.md#app-tools). A warehouse employee can connect it and ask, “Start a draft order for ten standard pallets for Northwind Supply.” Toolsite runs the request as that employee.

## Who can change an app?

IT can [connect your company's sign-in provider](docs/reference.md#signing-in-with-a-provider) and set [permissions by project](docs/reference.md#projects-and-scopes). SSO is included.

For example, give warehouse staff **View**, the people building the app **Edit**, and the project owner **Manage**. An assistant can publish only where its user can.

New sites default to restricted access. Check the app's **Access** tab before sharing it. If people who publish apps don't all trust each other, [give each app its own subdomain](docs/reference.md#subdomain-mode). Keep [public demos separate from internal data](docs/isolation.md).

## Contributing

Before opening a pull request, read the [contribution licensing terms](CONTRIBUTING.md#contribution-licensing). You keep your copyright and grant Brennen Herbruck the right to relicense your contribution, including commercially.

## License

You can sell your apps and keep their source private. Toolsite uses [AGPL-3.0-only](LICENSE) with an [application exception](APPLICATION-EXCEPTION.md). The WIT interfaces, starter code and Toolsite's own examples use [MIT](LICENSE-MIT). [Licensing details](LICENSING.md)
