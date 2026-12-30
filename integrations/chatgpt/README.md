# Toolsite for ChatGPT

Already running Toolsite? Connect your installation in ChatGPT on the web.
You can use the same connection on desktop if your workspace supports it.

Starting from scratch? Ask ChatGPT to [walk you through setup](https://toolsite.ai/start.md).

> Read https://toolsite.ai/start.md and help me set up Toolsite for ChatGPT.
> Ask one question at a time. Check with me before creating anything that costs money.

## Connect on the web

1. In Toolsite, go to **Apps → Connect AI → Copy URL**. You need **Edit**
   or **Manage** access to a project to publish there.
2. Open [Plugins](https://chatgpt.com/plugins) and select **+ → Add custom
   MCP server**. Name it **Toolsite**. Paste your URL into **Server URL**.
   It should look like `https://tools.example.com/mcp` with your own hostname.
3. Choose **OAuth**. Use dynamic client registration if asked. Leave static
   credentials blank. Verify the domain, review the warning and select
   **Create as a plugin**.
4. In [Personal plugins](https://chatgpt.com/plugins?view=personal), select
   **Toolsite** and use **+** to install. Sign in directly on your Toolsite site
   and review the requested access. Keep passwords and tokens out of chat.
5. Start a new chat with plugins available. Select **Work** if you see separate
   Chat and Work options. Type `@` and choose **Toolsite**.

> List the Toolsite projects I can edit. Don't change anything.

Look for a call to `projects` with the `list` action. A fresh site may have
no projects. Once you've checked the result, try the
[coffee calculator](https://docs.toolsite.ai/getting-started/#publish-a-coffee-calculator).

- **The connection fails.** ChatGPT needs to reach the server over HTTPS.
  The product website hosts the setup guide. Use the URL from your own site.
  For a localhost trial, use a [local client](https://docs.toolsite.ai/getting-started/).
- **Plugins or publishing tools are missing.** Check your workspace and
  ask the admin whether custom MCP servers and write actions are enabled.
  On versions with **Settings → Apps**, look for developer mode and create
  a custom app with the same URL and OAuth.

## Directory submission

Toolsite needs a [plugin template](https://developers.openai.com/plugins/build/plugins/#package-plugin-templates) so each installation can supply its own HTTPS endpoint and OAuth settings. OpenAI restricts templates to trusted developers with an established relationship. Confirm eligibility and supported host patterns before using the [publisher portal](https://platform.openai.com/plugins).

[Template request, listing fields and reviewer walkthrough](directory/README.md)
