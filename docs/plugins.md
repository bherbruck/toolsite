# Toolsite plugins

Use a setup skill to get a server running. Once you have one, connect your assistant to build and publish apps. Toolsite maintains these downloads directly. Availability of plugins, file uploads and write tools depends on your client and workspace.

**Just want help getting started?** Paste this into any assistant that can open links.

> Read https://toolsite.ai/start.md and walk me through self-hosting Toolsite. Ask one question at a time and help me connect my AI assistant.

## Connect your site

Sign in to your own Toolsite installation and choose **Apps → Connect AI → Copy URL**. The address should look like `https://tools.example.com/mcp`. A cloud assistant needs to reach it over HTTPS. For a local-only site, use [Claude Code or Codex CLI](getting-started.md#claude-code) on the same machine.

Use OAuth and sign in on your own domain. Give the account **Edit** access to the project where you want to publish. Keep passwords, setup links and recovery codes out of chat. The public downloads contain no account credentials.

### Claude

1. [Download the Claude plugin](https://toolsite.ai/integrations/claude/toolsite.zip). In [Your plugins](https://claude.ai/customize/plugins/yours), choose **Add → Upload plugin** and select the ZIP. It includes setup and publishing instructions for Claude web, Desktop and Cowork.
2. To work on your apps, add a custom [connector](https://claude.ai/customize/connectors) named **Toolsite**. Paste the URL, choose OAuth and automatic registration, then connect. Claude reaches your site from Anthropic's network even on desktop.

[Package the connector for a team](https://github.com/bherbruck/toolsite/tree/main/integrations/claude)

### ChatGPT

1. On the web, open [Plugins](https://chatgpt.com/plugins) and choose **+ → Add custom MCP server**. Name it **Toolsite**, paste your URL, select **OAuth** and choose **Create as a plugin**.
2. Install it from [Personal plugins](https://chatgpt.com/plugins?view=personal), sign in and select **@Toolsite** in a new chat. If you see separate modes, choose **Work**. Some workspaces use **Settings → Apps** and developer mode instead.

For desktop clients that support local marketplaces, [download the setup plugin](https://toolsite.ai/integrations/chatgpt/toolsite.zip) and [follow the desktop install steps](https://github.com/bherbruck/toolsite/tree/main/integrations/chatgpt#install-the-setup-skill-on-desktop). The ZIP guides setup. To give ChatGPT access to your site, connect it separately or package your own URL.

### Gemini

[Download SKILL.md](https://toolsite.ai/integrations/google/SKILL.md). If your account has **Settings → Skills → Upload**, select the file and start a chat with **@toolsite**. The skill can walk you through deployment. For publishing, connect Antigravity or another MCP client.

### Antigravity

1. [Download the Antigravity plugin](https://toolsite.ai/integrations/google/toolsite.zip). Extract the `toolsite` folder into `.agents/plugins/` in your workspace.
2. Restart Antigravity. Open **Plugins → Installed**, enable **Toolsite** and paste your connector URL. Authenticate when prompted.
3. In a new chat, type **/toolsite** and ask which projects you can edit.

On the web, use **Plugins → Skills → +** to upload the extracted `skills/toolsite` folder for setup. To publish with your desktop connection, use [Remote Control](https://antigravity.google/docs/remote-control/). [See all Google installation options](https://github.com/bherbruck/toolsite/tree/main/integrations/google).

## Check the connection

> List the Toolsite projects I can edit. Don't change anything.

Check that the assistant actually calls Toolsite. A new site may have an empty project list. If the tools are available, [publish a coffee calculator](getting-started.md#publish-a-coffee-calculator).

## Point at a change

On a Toolsite server built from the current source with [screenshots enabled](reference.md#looking-at-what-you-built), try this after publishing.

> Show me a screenshot of the coffee calculator so I can point out a change.

Screenshots open the page as a signed-out visitor by default. A restricted app may show the sign-in screen. Only a site admin can request a screenshot as a specific account. Use a test account with sample data for private apps.

In clients that render MCP Apps, select a spot on the screenshot and type a request such as “Put the unit selector here.” **Ask for change** sends the app name, page path, pixel coordinates and your text to the conversation. If the client doesn’t support follow-up messages, choose **Copy request** and paste it into chat.

The preview is a snapshot. **Open app** opens the actual site when the client permits links. Other clients get the regular screenshot. Images can contain private data, so check what your assistant is allowed to see before requesting one. The review panel itself has no publishing controls. Your assistant’s normal tool permissions still apply.
