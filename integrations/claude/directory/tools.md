# Claude connector review test sheet

This inventory came from `tools/list` on a disposable Toolsite 0.2.0 publishing server with no pinned apps. It found 33 tools, each with an annotation title. The server also returned the review resource and rendered the sample shipping report. These local checks do not count as a completed Anthropic review.

Compare this list with the actual OAuth connection in the portal. Add any extra tools exposed by pinned apps. Test in Claude or MCP Inspector against a separate review site with synthetic data and any optional services under test. Record the date, client, server version and outcome on a private copy. Never include credentials, temporary links, logs or customer records in review evidence.

## Review the annotations first

The 0.2.0 release advertised nine read-only tools and 12 destructive tools. The table below uses the updated hints on `main`. Eight more tools can replace or remove state, change access or invoke app code. A tool that supports both reading and deleting needs to declare the destructive action even when a particular call only lists data. Compare the actual review server with [Anthropic’s criteria](https://claude.com/docs/connectors/building/review-criteria#provide-tool-annotations) and sync the portal after an upgrade.

## Check the tools offered for review

Anthropic [requires separate read and write operations for catch-all tools](https://claude.com/docs/connectors/building/review-criteria#separate-read-and-write-tools). Review `call_app_tool`, `run_sql` and mixed operations such as `projects` and `app_settings` before submission. Separate or omit any unsupported operations on the reviewed server. Changing an annotation does not split a tool or restrict access.

## Run sheet

Complete the examples in dependency order. Create the sample project, apps and test account first. Run each multi-step upload in sequence. Remove fixtures after the other checks. Mark only successful checks complete.

| Tool | Advertised hint | Suggested check | Passed |
| --- | --- | --- | --- |
| `app_deploy_tokens` | Destructive | List deployment credentials on a fixture app. Check only labels and metadata are returned. | ☐ |
| `app_device_tokens` | Destructive | List the device entries for a sample app. | ☐ |
| `app_exports` | Destructive | List the authorized exports on an empty SQLite fixture. | ☐ |
| `app_jobs` | Destructive | Run a harmless fixture job and check its recorded result. | ☐ |
| `app_migrations` | Destructive | Apply a numbered migration to a scratch database. Confirm the reported version. | ☐ |
| `app_notes` | Destructive | Save a sample note, then read it back. | ☐ |
| `app_settings` | Destructive | List setting names on a sample app. Confirm no values appear. | ☐ |
| `app_tools` | Read-only | Discover the tool names and schemas of a seeded example app. | ☐ |
| `build_app` | Destructive | Queue a sample app with stored source on a configured test builder. | ☐ |
| `build_status` | Read-only | Read the result of the sample build. | ☐ |
| `call_app_tool` | Destructive | Call a read-only example action and check the expected fixture response. | ☐ |
| `create_upload` | Additive | Request an upload for a fixture page. Keep the temporary URL private. | ☐ |
| `create_user` | Additive | Create a disposable non-admin test account on the isolated review site. | ☐ |
| `download_source` | Read-only | Request a sample project archive and check its contents against the fixture. | ☐ |
| `fetch` | Read-only | Fetch the matching sample page using an ID from search. | ☐ |
| `list_pages` | Read-only | Find the published sample pages. | ☐ |
| `pin_app` | Destructive | Pin a fixture app with declared tools. Refresh the tool list, then unpin. | ☐ |
| `projects` | Destructive | List available projects and confirm the fixture role. | ☐ |
| `pull_app` | Read-only | Compare a sample multi-page app with its known source pages. | ☐ |
| `pull_page` | Read-only | Check the title and body of the sample calculator. | ☐ |
| `push_app` | Destructive | Publish a two-page fixture into the review project and open both pages. | ☐ |
| `push_page` | Destructive | Publish the calculator to the review project and confirm its audience. | ☐ |
| `remove_page` | Destructive | Take down a disposable page after confirming the exact slug. | ☐ |
| `run_sql` | Destructive | Query a known row from the sample database. | ☐ |
| `screenshot` | Read-only | Render the sample shipping page. Check the image response and review panel. | ☐ |
| `search` | Read-only | Search for a known sample app by title. | ☐ |
| `set_access` | Destructive | Grant and remove access to a test app for a disposable account. | ☐ |
| `set_icon` | Destructive | Update the sample app icon and verify the app list. | ☐ |
| `set_user_active` | Destructive | Disable and restore the disposable non-admin account. | ☐ |
| `set_visibility` | Destructive | Hide and restore a fixture page. Confirm the original gate remains. | ☐ |
| `upload_begin` | Additive | Begin an inline upload for an empty fixture page. | ☐ |
| `upload_chunk` | Additive | Send one chunk of the sample HTML and confirm receipt. | ☐ |
| `upload_finish` | Destructive | Complete the sample upload and check the displayed page. | ☐ |
