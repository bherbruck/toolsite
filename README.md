# [![Toolsite. Talk apps into existence.](assets/brand/readme.png)](docs/getting-started.md)

**Give everyone at work a way to build the apps they need.** Tell your AI assistant what you want, open the working app, then ask for changes in the same chat. IT manages sign-in, publishing and access for the whole company in one place. SSO is included.

## On a server

[![Deploy to Railway](assets/brand/deploy/railway.svg)](https://railway.com/new/template/TrkPi9)
[![Deploy to Render](assets/brand/deploy/render.svg)](https://render.com/deploy?repo=https://github.com/bherbruck/toolsite)
[![Deploy to Vercel](assets/brand/deploy/vercel.svg)](https://vercel.com/new/clone?repository-url=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel&env=PORT,TOOLSITE_BASE_URL,TOOLSITE_SECRET_KEY,DATABASE_URL,TOOLSITE_APPS_DATABASE_URL,TOOLSITE_BLOB_S3_ENDPOINT,TOOLSITE_BLOB_S3_BUCKET,TOOLSITE_BLOB_S3_REGION,TOOLSITE_BLOB_S3_ACCESS_KEY_ID,TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY&envDefaults=%7B%22PORT%22%3A%228080%22,%22TOOLSITE_BLOB_S3_REGION%22%3A%22auto%22%7D&envDescription=Use%20a%20stable%20HTTPS%20origin,%20two%20PostgreSQL%20servers%20and%20a%20private%20S3-compatible%20bucket.&envLink=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel%23settings)

[![Fly.io guide](assets/brand/deploy/fly.svg)](deploy/README.md#flyio)
[![Coolify guide](assets/brand/deploy/coolify.svg)](deploy/README.md#coolify)
[![Dokploy guide](assets/brand/deploy/dokploy.svg)](deploy/README.md#dokploy)

[![Kubernetes guide](assets/brand/deploy/helm.svg)](deploy/README.md#kubernetes)
[![Docker / VPS guide](assets/brand/deploy/compose.svg)](deploy/README.md#docker-compose)
[![Downloads](assets/brand/deploy/downloads.svg)](deploy/README.md#native-downloads)

[Railway](deploy/railway/README.md) sets up PostgreSQL and file storage. [Render](deploy/README.md#render) starts with one persistent disk. [Vercel](deploy/vercel/README.md#deploy) runs HTTP apps and MCP with your own PostgreSQL services and bucket. Check costs before creating services.

**Scale app workers** · [Railway](deploy/workers.md#railway) · [Render](deploy/workers.md#render) · [Fly.io](deploy/workers.md#flyio) · [Kubernetes](deploy/helm/README.md#autoscaling-worker-pools)

[Try it locally](#on-your-computer) · [Ask an agent to set it up](#deploy-with-an-agent) · [Connect your AI](#connect-your-ai) · [All deployment options](deploy/README.md)

![The Toolsite dashboard with Finance, Operations and Sales projects and six restricted apps](docs/images/apps.png)

## Get started with an AI agent

If your company already runs Toolsite, [connect your assistant](#connect-your-ai). Otherwise, copy one of these prompts into a coding agent with terminal access.

### On your computer

Run Docker and your agent on the same computer.

> Install Toolsite here using the local instructions at https://github.com/bherbruck/toolsite/blob/main/docs/agent-setup.md#local
>
> Keep it on localhost. Verify the installation and show me how to create my admin account privately. Give me the site and connector URLs.

### Deploy with an agent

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

By default your assistant builds apps locally. For a team that wants to upload source from chat, see [server-side builds](docs/builders.md).

## Contributing

Before opening a pull request, read the [contribution licensing terms](CONTRIBUTING.md#contribution-licensing). You keep your copyright and grant Brennen Herbruck the right to relicense your contribution, including commercially.

## License

You can sell your apps and keep their source private. Toolsite uses [AGPL-3.0-only](LICENSE) with an [application exception](APPLICATION-EXCEPTION.md). The WIT interfaces, starter code and Toolsite's own examples use [MIT](LICENSE-MIT). [Licensing details](LICENSING.md)
