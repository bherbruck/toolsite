# Toolsite privacy policy

This policy covers the Toolsite connector, the project websites at **toolsite.ai** and **docs.toolsite.ai**, and communications with the project maintainers. Each Toolsite installation has its own operator. Your organization may have additional policies for the site and its apps.

## When you connect an assistant

Your assistant connects directly to the MCP address you provide. You sign in on that Toolsite installation or with its configured identity provider. Toolsite checks your account and permissions before carrying out a request. The assistant receives OAuth credentials for the connection. Keep passwords, recovery codes and API keys out of chat.

The connector runs on your installation. The project websites do not relay the connection or receive a copy of your conversations, projects or app data as part of this flow.

| Data | How it is used and who receives it |
| --- | --- |
| Account and sign-in details | Your installation and any configured identity provider use information such as email address, account ID and sign-in state to authenticate you. Toolsite stores permissions and authorization records to control access. |
| Requests and results | Your AI provider sends tool arguments to your installation. Depending on the request, the assistant can receive project names, code, files, database results, notes or screenshots. Arguments may contain text you entered in chat. |
| Published content | The installation stores app content and changes you authorize. People with access to the app may see the result. An app set to public can be opened by anyone with its URL. |
| Operational data | The operator and its hosting providers may process IP addresses, request paths, timestamps, account identifiers and errors to deliver, troubleshoot and protect the service. |

An operator may use external storage, repositories, builders or a browser service for screenshots. An app can also contact other services. Ask your administrator which services your site uses. Review what an app displays before requesting a screenshot, especially if it contains other people’s information.

## Retention and controls

Toolsite’s default OAuth authorization codes expire after one minute. Access tokens last one day. Refresh tokens rotate on use and last up to a month. These limits govern access, not the retention of app data.

The operator controls retention of accounts, content, logs, trash and backups. Published data can persist until someone removes it. Removing an app moves files to the site’s trash, and copies can remain in backups. Your AI provider controls retention of chats and tool results according to your account and workspace settings.

Disconnect Toolsite in the assistant to stop using the connection. Disconnecting does not undo a publication or erase earlier results. Contact the site administrator for access changes, account deactivation, correction or deletion of site records. Use your AI provider’s controls for chat history.

## Websites and support

Cloudflare hosts the public websites and processes requests to deliver and protect them. Cloudflare Web Analytics measures visits, page views, referrers and page performance. The documentation search runs in your browser. See [Cloudflare’s privacy policy](https://www.cloudflare.com/privacypolicy/) for its processing and retention practices.

[GitHub Issues](https://github.com/bherbruck/toolsite/issues) are public and can remain visible until edited or removed. Email to [support@toolsite.ai](mailto:support@toolsite.ai) passes through Cloudflare Email Routing to a maintainer’s Gmail inbox. The maintainers use the sender address, message and attachments to handle the request. Correspondence may remain in the mailbox until deleted. Send only what’s necessary.

For questions about these websites or a request to correct or delete support correspondence, contact [support@toolsite.ai](mailto:support@toolsite.ai). For information on your own installation, contact its operator.
