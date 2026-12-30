# Connect your AI assistant

1. In your own Toolsite installation, open **Apps → Connect AI → Copy URL**. On an empty site, the URL is already on the Apps page. It ends in `/mcp`.
2. Add that URL in your assistant using the instructions below.
3. Sign in on your Toolsite site and approve the connection. You need **Edit** or **Manage** on the project to publish.

Use your installation’s address, such as `https://tools.example.com/mcp`. Cloud assistants need to reach it over HTTPS. For a local site, see [Claude Code](getting-started.md#claude-code) or [Codex CLI](getting-started.md#codex-cli).

## Claude

Open [Connectors](https://claude.ai/customize/connectors) and choose **Add custom connector**. Name it **Toolsite**, paste the URL and choose **Connect**. If prompted, choose OAuth with automatic registration. On a team plan, an owner may need to add the connector first.

## ChatGPT

Open [Plugins](https://chatgpt.com/plugins) and choose **+ → Add custom MCP server**. Enter **Toolsite**, paste the URL and select **OAuth**. Choose **Create as a plugin**, then enable it in [Personal plugins](https://chatgpt.com/plugins?view=personal). Start a new chat and select **@Toolsite**.

Some workspaces use **Settings → Apps** with developer mode. Your workspace must allow custom MCP servers and write actions for publishing.

## Antigravity

Open **Plugins → Installed → MCP Servers → Add MCP Server → Custom**. Paste the URL, choose **Continue** and leave OAuth on **Automatic**. Select **Add**, then **Authenticate**.

## Gemini

If your client offers custom remote MCP servers, add the URL with **Streamable HTTP** and **OAuth**. Otherwise, connect through [Antigravity](#antigravity).

## Check the connection

> List the Toolsite projects I can edit. Don't change anything.

Check that the assistant actually calls Toolsite. A new site may have an empty project list. If the tools are available, [publish a coffee calculator](getting-started.md#publish-a-coffee-calculator).

## Point at a change

On Toolsite v0.2.0 or later with [screenshots enabled](reference.md#looking-at-what-you-built), try this after publishing.

> Show me a screenshot of the coffee calculator so I can point out a change.

Screenshots open the page as a signed-out visitor by default. A restricted app may show the sign-in screen. Only a site admin can request a screenshot as a specific account. Use a test account with sample data for private apps.

In clients that render MCP Apps, select a spot on the screenshot and type a request such as “Put the unit selector here.” **Ask for change** sends the app name, page path, pixel coordinates and your text to the conversation. If the client doesn’t support follow-up messages, choose **Copy request** and paste it into chat.

The preview is a snapshot. **Open app** opens the actual site when the client permits links. Other clients get the regular screenshot. Images can contain private data, so check what your assistant is allowed to see before requesting one. The review panel itself has no publishing controls. Your assistant’s normal tool permissions still apply.

## Help and privacy

See [connection help](support.md#connect-your-assistant), [privacy](privacy.md) and [terms of use](terms.md). Your site administrator manages access and data requests.
