# Publish your first app with AI

Build a coffee calculator in chat, publish it, then ask your assistant to
add a cold brew setting. The whole app runs in a browser, so the assistant
only needs access to Toolsite.

If you already have an account, [connect your assistant](#connect-your-assistant).
To set up a new site, [ask a coding agent](#ask-an-agent-to-help-with-setup),
[use Docker](#start-a-site) or [choose a hosting provider](../deploy/README.md).

## Connect your assistant

Sign in to Toolsite. You need **Edit** or **Manage** on the project where
you'll publish, or a site admin account. If you only have **View**, ask the
project owner for **Edit**.

Select **Connect AI** on the Apps page. On a new site, you'll see the
setup panel immediately. Choose **Add to Claude** or **Add to ChatGPT**
on HTTPS sites, or use **Copy URL** for manual setup.

![First app setup showing the connector address, client instructions and starter prompt](images/first-app.png)

The address ends in `/mcp`. This is the publishing connector. It uses
Streamable HTTP and OAuth, so you sign in through a browser. Replace
`tools.example.com` below with **your installation's hostname**. The product
domain `toolsite.ai` isn't a shared publishing server.

Choose your assistant below. Publishing requires permission to use tools that make changes.

### Claude

**Add to Claude** fills in the server URL. Check the address and continue.
For manual setup, open [Connectors](https://claude.ai/customize/connectors) and add a custom connector.
Enter **Toolsite** and the URL you copied. Connect, sign in to Toolsite and
review the permissions. Enable Toolsite in your chat's tools menu.

### Claude Code

Run this in your project directory.

```sh
claude mcp add --transport http toolsite https://tools.example.com/mcp
```

Start Claude Code, open `/mcp`, select **toolsite** and authenticate in the
browser. Return to Claude Code after approval.

### Codex CLI

Run this in a terminal.

```sh
codex mcp add toolsite --url https://tools.example.com/mcp
```

Complete browser sign-in if prompted. If you still need to authenticate,
run `codex mcp login toolsite`. Start a new Codex session and use `/mcp`
to check that Toolsite is connected.

### ChatGPT

**Add to ChatGPT** copies the URL and opens [Plugins](https://chatgpt.com/plugins).
You can also copy the URL and open Plugins manually. Choose **+ → Add custom MCP server**,
enter **Toolsite**, paste the URL and select **OAuth**. Choose **Create as a plugin**,
install it from [Personal plugins](https://chatgpt.com/plugins?view=personal)
and sign in. Select **@Toolsite** in a new chat. Choose **Work** if prompted.
Some workspaces use **Settings → Apps** with developer mode instead.
Publishing needs a workspace that permits write actions.

### Gemini and Antigravity

In [Antigravity](plugins.md#antigravity), open **Plugins → Installed → MCP Servers → Add MCP Server → Custom**. Paste the URL, leave OAuth on **Automatic**, then choose **Add** and **Authenticate**. Use this path if Gemini doesn’t offer custom MCP servers.

### Another MCP client

Choose **Streamable HTTP**, enter the same URL and sign in with OAuth. Your
client needs to support Toolsite's registration and consent flow. A client
running in the cloud must be able to reach your server over HTTPS.

## Try the connection

Approve only a connection you started. Check the account and client destination
on the consent screen. Your assistant can act with your permissions. Keep
passwords, setup links, recovery codes and bearer tokens out of chat.

First ask for a read-only check.

> Use the Toolsite connector to list the projects I can edit. If this is a new
> site, tell me whether I can publish at the top level. Don't change anything.

Look for a Toolsite tool call. An empty list is normal for a new installation.
If there is more than one writable project, name one in the next prompt.

## Publish a coffee calculator

> Use Toolsite to build a coffee calculator. Let me change the number of cups and the brew ratio, then show grams of coffee and water. Publish it as a new app in a project I can edit, keep the current access rules, and give me the link.

Open the link and change the cup count. Both amounts should change.
You can find the calculator again under **Apps**. In the same chat, ask
for one more setting.

> Update that same Toolsite app. Add a cold brew preset with a 1 to 8 ratio
> and keep the existing URL. Check that the original controls still work.

Open the original link and try the new preset. If you want to share it, review
the app's **Access** tab first. New installations default to restricted access.
Project rules and explicit public settings can change who can open an app.

In the [sample calculator](examples/coffee.html), two 240 ml cups take 30 g
of coffee and 480 g of water. Switching to cold brew doubles the coffee
and keeps the water the same.

![Coffee calculator with cup controls, a brew ratio selector and calculated weights](images/coffee.png)

## Build something with data

An assistant with a shell can use your server's `/guide` and `/examples`
to build a frontend and a Rust WebAssembly handler. For example, try this
after replacing the hostname.

> Read https://tools.example.com/guide and look at the orders example on that
> site. Build a small order tracker in my project with sample data, a status
> filter and a form to add an order. Store orders in the app database. Check
> that an order survives a reload and publish the source with the app.

For a self-contained page, an assistant without a shell can use `push_page`.
For compiled apps, use a coding agent with the build tools described in the
[agent guide](../templates/guide.md). You can also use the [CLI](reference.md#the-cli).

## Start a site

For a first installation with one trusted publisher, use a server with Docker,
a hostname and an HTTPS reverse proxy. The following example keeps the app
port on loopback for a proxy on the same machine. Replace the example origin
and email with your own. Run these in a fresh directory.

```sh
git clone https://github.com/bherbruck/toolsite.git
cd toolsite
docker build --tag toolsite .
docker run --detach --name toolsite --restart unless-stopped \
  --publish 127.0.0.1:8080:8080 \
  --volume toolsite-data:/data \
  --env TOOLSITE_BASE_URL=https://tools.example.com \
  toolsite
```

Point your DNS record at the server, configure the proxy to serve the same
HTTPS hostname and forward to `http://127.0.0.1:8080`, and preserve the
original Host header. Open your HTTPS address and confirm you get the sign-in
page. Create the first account from the server terminal.

```sh
docker exec toolsite toolsite user add you@example.com --admin
```

Open the one-time link privately, set a password, enroll an authenticator
and save the recovery codes. [Connect your assistant](#connect-your-assistant).
For daily use, create a project and grant a separate account **Edit** on it.

The volume holds your site data and, by default, its local encryption key.
Keep a [backup](backup.md). For multiple publishers who don't fully trust each
other, configure [separate app origins](reference.md#subdomain-mode) first.
Read the [deployment checks](reference.md#deployment-checks) before selecting
a profile or changing key storage.

## Ask an agent to help with setup

Paste this into your assistant.

> Read https://toolsite.ai/start.md and walk me through self-hosting Toolsite. Ask one question at a time and help me connect my AI assistant.

If your assistant can’t open links, copy the [setup guide](agent-setup.md) into the chat. A coding agent with terminal access can run commands on the machine you choose. A chat assistant can guide you through each step.

Run the first-admin command privately. The setup link, password and recovery codes should stay out of chat. Then [connect your assistant](#connect-your-assistant).

## Troubleshooting

| What you see | What to check |
| --- | --- |
| No **Connect AI** button | On an empty site the setup is already visible. Otherwise return to the top-level **Apps** page, sign in and check for Edit or Manage access. |
| A message about the base URL | Set `TOOLSITE_BASE_URL` to the site's HTTPS origin, without `/mcp`, and restart the server. |
| The assistant only lists existing apps | Check for the publishing URL `/mcp`. The personal connector `/me/mcp` and individual app connectors serve different purposes. Check whether your client allows write tools. |
| A browser error when connecting | Check that the client can reach the hostname, the certificate is valid and the proxy forwards OAuth discovery and sign-in requests. A cloud client cannot reach your laptop's localhost. |
| The assistant replies with a file | Ask it to publish through Toolsite and return the URL. For plain HTML it can use `push_page` when a shell upload is unavailable. |
| The link works for you but a teammate cannot open it | Review the project's permissions and the app's access settings. Grant the teammate access without making the app public. |

[Back to Toolsite](../README.md) · [Reference](reference.md) · [Examples](../examples/)
