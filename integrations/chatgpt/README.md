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

## Install the setup skill on desktop

This Toolsite-maintained package uses OpenAI's local marketplace format.
The default download includes a guided setup skill. It has no connection to
anyone's installation. To publish, connect your own site as above or use a
site-specific package below.

1. Extract the marketplace ZIP to its own folder. Keep the hidden
   `.agents` folder alongside `plugins`.
2. In a desktop client with local marketplace support, use the extracted
   directory as your project root. Alternatively, register the marketplace
   with the Codex CLI from inside that directory using
   `codex plugin marketplace add .`.
3. Restart ChatGPT desktop, open **Plugins** and install **Toolsite** from
   **toolsite-local**. Select it with `@` and ask “Help me set up Toolsite
   for my team.”

For a terminal-only install in Codex, run these commands inside the
extracted folder.

```sh
codex plugin marketplace add .
codex plugin add toolsite@toolsite-local
codex plugin list
```

The ZIP is for desktop local marketplaces. For ChatGPT web, use the custom
server steps above. This package has no public OpenAI directory listing.

## Package for a team

From the Toolsite repository root, use Python 3.9+ with no dependencies.
The first command builds the public setup download. The second bundles your
own Streamable HTTP connector. Replace the example URL before running it.

```sh
python3 integrations/chatgpt/package.py dist/toolsite-chatgpt.zip
python3 integrations/chatgpt/package.py dist/team.zip --site https://tools.example.com/mcp
```

Share the team ZIP only with the intended users. It contains the server URL.
The client discovers OAuth through Toolsite's metadata and each user signs in
individually. To inspect the portable plugin on its own, add `--plugin-only`
to omit the marketplace wrapper. Run the tests with
`python3 -B -m unittest discover -s integrations/chatgpt`.

See OpenAI's [plugin quickstart](https://developers.openai.com/plugins/quickstart/),
[custom MCP guide](https://developers.openai.com/api/docs/guides/custom-mcp-server/)
and [local marketplace instructions](https://developers.openai.com/plugins/build/plugins/#install-a-local-plugin-manually).
Public distribution with a different server URL for each customer requires
[plugin template access](https://developers.openai.com/plugins/build/plugins/#package-plugin-templates).
