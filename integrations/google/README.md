# Toolsite for Gemini and Antigravity

Want to set up a site? [Download the Gemini skill](https://toolsite.ai/integrations/google/SKILL.md). Already have a site? [Download the Antigravity plugin](https://toolsite.ai/integrations/google/toolsite.zip) to publish apps from chat.

Toolsite maintains both downloads. You can install them directly without a marketplace listing.

## Gemini web and desktop

1. In [Gemini](https://gemini.google.com/), open **Settings → Skills → Upload**. Select the downloaded `SKILL.md`.
2. Start a chat and type `@toolsite`. Try **Help me set up Toolsite for a team of five. Ask me one question at a time.**

If Skills is missing on your desktop app or account, paste this into a regular chat.

> Read https://toolsite.ai/start.md and walk me through setting up Toolsite. Ask before spending money or making anything public.

The skill guides setup and helps plan your app. Installing it gives Gemini no access to your site. To publish, use the Antigravity plugin below or [another client with MCP publishing tools](https://docs.toolsite.ai/getting-started/).

## Antigravity desktop and IDE

1. Sign in to your Toolsite installation. On **Apps**, select **Connect AI → Copy URL**. The address should look like `https://tools.example.com/mcp` with your own hostname. Use an account with **Edit** on your project.
2. Unzip the plugin. Move the folder containing `plugin.json` to `.agents/plugins/toolsite/` in your workspace. To use it across projects, use `~/.gemini/config/plugins/toolsite/` instead.
3. Reopen Antigravity. In the desktop app, open **Plugins → Installed**, enable **Toolsite** and paste the URL into **Toolsite connector URL**. The plugin starts disabled until you configure it. In the IDE, review loaded skills under **Customizations**. You can also configure the global plugin from the CLI below.
4. Choose **Authenticate** for the Toolsite server when prompted. Check your site and account in the browser before approving OAuth. Keep passwords, setup links and tokens out of chat.
5. In a new chat, ask **/toolsite Which projects can I edit? Don't change anything.** Look for a Toolsite tool call. A new site can have an empty project list.

Try **Build a coffee calculator in my Tools project. Ask how many cups and show grams of coffee and water. Keep the current access rules and send me the published link.** Replace Tools with your project.

If you already connected Toolsite manually, avoid a duplicate server. Copy only the extracted `skills/toolsite/` folder into `.agents/skills/toolsite/` in your workspace.

### Antigravity Web

For setup with Remote Agents, open **Plugins → Skills → +** and upload the extracted `skills/toolsite/` folder containing `SKILL.md`. Invoke it with `/toolsite`. This uploads only the skill. To publish from a browser using your desktop plugin, use [Remote Control](https://antigravity.google/docs/remote-control/) on a supported account and select your connected computer. A separate cloud session won't inherit local plugins.

### Antigravity CLI

From a checkout of this repository, install the plugin globally.

```sh
agy plugin install ./integrations/google/antigravity
```

Open `/plugin` in an interactive Antigravity session. Turn on **Toolsite** and enter your connector URL. Run `/mcp`, select the Toolsite server and choose **Authenticate**. If you're using only the skill, you can add the server separately in the desktop app under **Plugins → Installed → MCP Servers → Add MCP Server → + Custom**. Use your own URL, choose **Automatic** OAuth, add the server and authenticate.

## Verify the download

From the repository root, run `python3 integrations/google/package.py --check` to compare the ZIP with its sources. Omit `--check` to rebuild. With the [Antigravity CLI](https://antigravity.google/docs/build-plugins/) installed, run `agy plugin validate --strict ./integrations/google/toolsite.zip`.

Google documents [Gemini skills](https://gemini.google/overview/productivity/), [Antigravity plugins](https://antigravity.google/docs/plugins/), [Remote Agents](https://antigravity.google/docs/remote-agents/), [skills](https://antigravity.google/docs/skills/) and [MCP authentication](https://antigravity.google/docs/mcp/).
