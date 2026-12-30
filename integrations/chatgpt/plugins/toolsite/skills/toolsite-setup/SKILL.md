---
name: toolsite-setup
description: Guide someone through self-hosting Toolsite, connecting their own Toolsite server to ChatGPT, checking publishing access or publishing a first Toolsite app.
---

Ask one question at a time and skip steps the user has already completed.
If a Toolsite connection is already available, start with the access check.
Otherwise find out whether they already have a Toolsite site or need to run one.

## Start a new installation

Ask who needs access. For a local trial with a local assistant, use Docker on
the user's computer. For ChatGPT's remote connection, recommend a server the
user controls with an HTTPS address ChatGPT can reach. A localhost URL in
ChatGPT's web connector cannot reach their laptop.

Use [Toolsite's setup guide](https://toolsite.ai/start.md) for the chosen host,
storage, first account and backup steps. If the guide is unavailable, ask them
to attach it or paste the relevant public section. Keep existing data,
configuration and encryption keys intact. Identify the target machine and
account and get approval before making changes. Explain the cost and ask
before provisioning paid resources, changing DNS or exposing a service.
Without access to the host, give one step at a time and check each result.

## Connect an existing site

1. In Toolsite, open **Apps → Connect AI → Copy URL**. The publishing address
   ends in `/mcp` on their own site. The product website hosts the guide.
2. On [ChatGPT web](https://chatgpt.com/plugins), choose **+ → Add custom MCP
   server**. Name it **Toolsite**, paste that address into **Server URL**, and
   choose **OAuth** with dynamic registration. Leave static credentials blank.
   If a site-specific plugin already provides this connection, use it instead.
3. Review the server and warning. Choose **Create as a plugin**, install it
   from [personal plugins](https://chatgpt.com/plugins?view=personal) and sign
   in directly on the expected Toolsite domain. Review the consent screen.
   Keep passwords, tokens, setup links and recovery codes out of chat.
4. In a fresh chat with plugins enabled, type `@` and choose the connected
   Toolsite plugin. If custom servers or tools are disabled, ask the workspace
   admin about access. Offer [another client](https://docs.toolsite.ai/getting-started/)
   if publishing tools are unavailable.

## Check access and build

Use the connected site's `projects` tool with only `action: list` for a
read-only check. Report which projects allow editing. An empty list alone
does not establish top-level publishing rights. If no tool is available,
explain what remains to connect. Never claim a successful check without a
tool result.

Ask what the user wants to build. Offer a coffee calculator using cups and
brew ratio as an example. Confirm the site, project and intended audience.
Check `list_pages` for name conflicts before publishing. Get approval for the
specific app before writing. Preserve access settings and existing apps.
For a single HTML file without a shell, use `push_page` if available. Return
the link supplied by Toolsite and one way to test the app. Distinguish
checks you ran from those the user still needs to try.
